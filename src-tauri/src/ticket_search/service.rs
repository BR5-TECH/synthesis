//! The ticket search of one open project: its setting, its update thread, and
//! the reads of its index (TIX-FR-JXNF, TIX-FR-PLXI, TIX-FR-DZLE through
//! TIX-FR-FUGB, TIX-FR-OQNE).
//!
//! Each project scope has one [`TicketSearch`]. An epoch number changes when
//! the setting or the project changes, and every write of an older epoch is
//! refused, so a stopped update leaves nothing behind.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Runtime};

use super::github::{HttpSource, Repository, TicketSource, TicketSourceSeam};
use super::index::Corpus;
use super::store::{self, meta, Store};
use super::sync::{self, Stop, TicketWriter, Update};
use crate::embeddings::EmbeddingsService;
use crate::fs::RootFs;
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};
use crate::project::OpenProject;
use crate::project_scope::events::EmitToProject;
use crate::project_scope::ProjectStores;

/// TIX-FR-OQNE: the event of a changed index state.
pub const TICKET_SEARCH_CHANGED: &str = "ticket-search-changed";

/// TIX-FR-XZOH: the longest time with no update.
const IDLE_INTERVAL: Duration = Duration::from_secs(30 * 60);

/// The time until the next update that no event asks for: after a rate limit,
/// the time that GitHub permits (TIX-FR-GGWV), else [`IDLE_INTERVAL`] after the
/// last start (TIX-FR-XZOH). Zero means now.
pub(super) fn timed_wait(
    resume_at: Option<i64>,
    since_start: Option<Duration>,
    now: i64,
) -> Duration {
    match resume_at {
        Some(at) => Duration::from_secs(at.saturating_sub(now).max(0) as u64),
        None => since_start.map_or(Duration::ZERO, |since| IDLE_INTERVAL.saturating_sub(since)),
    }
}

/// The passages of one embedding batch.
const EMBED_BATCH: usize = 16;

/// The first changed page of each group of this many builds the corpus again,
/// so a long first sync is searchable while it runs.
const RELOAD_EVERY_PAGES: usize = 10;

/// The project that the service works for.
#[derive(Clone)]
pub struct Mounted {
    /// The key of the user-global slot of the project.
    pub key: String,
    /// The repository store.
    pub dir: RootFs,
}

#[derive(Default)]
struct Slot {
    project: Option<Mounted>,
    enabled: bool,
    sync_wanted: bool,
    embed_wanted: bool,
    updating: bool,
    last_started: Option<Instant>,
    resume_at: Option<i64>,
    /// The epoch of the update thread that runs.
    worker: Option<u64>,
    /// The model that the last embedding job started with.
    embedded_model: Option<String>,
}

struct Shared {
    spawn_worker: bool,
    epoch: AtomicU64,
    /// Held for each use of the store, so a delete waits for a write.
    db: Mutex<()>,
    slot: Mutex<Slot>,
    wake: Condvar,
    corpus: Mutex<Option<Arc<Corpus>>>,
}

/// The ticket search of one project scope.
#[derive(Clone)]
pub struct TicketSearch {
    shared: Arc<Shared>,
}

impl Default for TicketSearch {
    fn default() -> Self {
        TicketSearch::new(true)
    }
}

/// A poisoned lock holds plain values that stay valid.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Ask for the timed update when its time has come. The result is the time
/// until then.
fn take_timed(slot: &mut Slot) -> Duration {
    let since_start = slot.last_started.map(|at| at.elapsed());
    let wait = timed_wait(slot.resume_at, since_start, unix_now());
    if wait.is_zero() {
        slot.sync_wanted = true;
        slot.resume_at = None;
    }
    wait
}

struct Writer<'a> {
    shared: &'a Shared,
    dir: &'a RootFs,
    epoch: u64,
}

impl TicketWriter for Writer<'_> {
    fn with<T>(&self, work: impl FnOnce(&mut Store) -> Result<T, String>) -> Result<T, Stop> {
        let _db = lock(&self.shared.db);
        if self.shared.epoch.load(Ordering::SeqCst) != self.epoch {
            return Err(Stop::Cancelled);
        }
        let mut store = Store::open(self.dir).map_err(Stop::Failed)?;
        work(&mut store).map_err(Stop::Failed)
    }
}

impl TicketSearch {
    /// A test passes `false` and runs each update itself.
    pub fn new(spawn_worker: bool) -> TicketSearch {
        TicketSearch {
            shared: Arc::new(Shared {
                spawn_worker,
                epoch: AtomicU64::new(0),
                db: Mutex::new(()),
                slot: Mutex::new(Slot::default()),
                wake: Condvar::new(),
                corpus: Mutex::new(None),
            }),
        }
    }

    pub fn enabled(&self) -> bool {
        lock(&self.shared.slot).enabled
    }

    pub fn updating(&self) -> bool {
        lock(&self.shared.slot).updating
    }

    /// Replace the whole state, which stops the update that runs.
    fn restart(&self, slot: &mut Slot, project: Option<Mounted>, enabled: bool) {
        self.shared.epoch.fetch_add(1, Ordering::SeqCst);
        *slot = Slot { project, enabled, sync_wanted: enabled, ..Slot::default() };
    }

    /// Drop the corpus and, while the setting is off, the store
    /// (TIX-FR-PLXI, TIX-FR-FMIK).
    fn settle(&self, project: Option<&Mounted>, enabled: bool) -> Result<(), String> {
        *lock(&self.shared.corpus) = None;
        self.shared.wake.notify_all();
        match project {
            Some(project) if !enabled => {
                let _db = lock(&self.shared.db);
                store::delete(&project.dir)
            }
            _ => Ok(()),
        }
    }

    /// The project opened. `read` gives the project and its stored switch under
    /// the lock of the slot, so an older read cannot replace a newer choice.
    /// The result says if an update is now wanted (TIX-FR-DZLE).
    pub fn mount(&self, read: impl FnOnce() -> Option<(Mounted, bool)>) -> Result<bool, String> {
        let (project, enabled) = {
            let mut slot = lock(&self.shared.slot);
            let (project, enabled) = read().ok_or(super::ERR_NO_PROJECT)?;
            let same = slot.project.as_ref().is_some_and(|held| {
                held.key == project.key && held.dir.path() == project.dir.path()
            });
            if same && slot.enabled == enabled {
                return Ok(false);
            }
            self.restart(&mut slot, Some(project.clone()), enabled);
            (project, enabled)
        };
        self.settle(Some(&project), enabled)?;
        Ok(enabled)
    }

    /// The project closed.
    pub fn unmount(&self) {
        self.restart(&mut lock(&self.shared.slot), None, false);
        let _ = self.settle(None, false);
    }

    /// TIX-FR-PLXI, TIX-FR-JXNF: apply the setting to the mounted project.
    pub fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        let project = {
            let mut slot = lock(&self.shared.slot);
            let project = slot.project.clone().ok_or(super::ERR_NO_PROJECT)?;
            if slot.enabled != enabled {
                self.restart(&mut slot, Some(project.clone()), enabled);
            }
            project
        };
        self.settle(Some(&project), enabled)
    }

    /// TIX-FR-FUGB: ask for an update. Requests during an update make one more.
    pub fn request_update(&self) {
        let mut slot = lock(&self.shared.slot);
        if slot.enabled {
            slot.sync_wanted = true;
            self.shared.wake.notify_all();
        }
    }

    /// TIX-FR-CFFC: embeddings work with `model`; embed the passages where this
    /// model did not yet.
    pub fn request_embedding(&self, model: &str) {
        let mut slot = lock(&self.shared.slot);
        if slot.enabled && slot.embedded_model.as_deref() != Some(model) {
            slot.embed_wanted = true;
            self.shared.wake.notify_all();
        }
    }

    pub fn ensure_worker<R: Runtime>(&self, app: &AppHandle<R>) {
        if !self.shared.spawn_worker {
            return;
        }
        let epoch = {
            let mut slot = lock(&self.shared.slot);
            let epoch = self.shared.epoch.load(Ordering::SeqCst);
            if !slot.enabled || slot.worker == Some(epoch) {
                return;
            }
            slot.worker = Some(epoch);
            epoch
        };
        let (service, app) = (self.clone(), app.clone());
        let spawned = std::thread::Builder::new().name("ticket-search".to_string()).spawn(
            crate::project_scope::context::wrap_fn(move || service.worker_loop(&app, epoch)),
        );
        if spawned.is_err() {
            lock(&self.shared.slot).worker = None;
        }
    }

    /// Run each wanted update until the epoch changes.
    fn worker_loop<R: Runtime>(&self, app: &AppHandle<R>, epoch: u64) {
        loop {
            {
                let mut slot = lock(&self.shared.slot);
                loop {
                    if self.shared.epoch.load(Ordering::SeqCst) != epoch {
                        return;
                    }
                    if slot.sync_wanted || slot.embed_wanted {
                        break;
                    }
                    let wait = take_timed(&mut slot);
                    if wait.is_zero() {
                        break;
                    }
                    slot = self
                        .shared
                        .wake
                        .wait_timeout(slot, wait)
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .0;
                }
            }
            self.run_update(app, unix_now());
        }
    }

    /// Do the wanted work: the sync, then the corpus and the vectors.
    pub fn run_update<R: Runtime>(&self, app: &AppHandle<R>, now: i64) {
        let (project, epoch, sync) = {
            let mut slot = lock(&self.shared.slot);
            let Some(project) = slot.project.clone().filter(|_| slot.enabled) else {
                return;
            };
            let sync = std::mem::take(&mut slot.sync_wanted);
            if !std::mem::take(&mut slot.embed_wanted) && !sync {
                return;
            }
            if sync {
                slot.last_started = Some(Instant::now());
                slot.resume_at = None;
            }
            slot.updating = true;
            (project, self.shared.epoch.load(Ordering::SeqCst), sync)
        };
        self.emit(app);
        let writer = Writer { shared: &self.shared, dir: &project.dir, epoch };
        let mut changed = false;
        // The corpus of the stored tickets is ready before the sync, so the
        // first search after a project open does not build it.
        let _ = self.corpus(&project.dir, epoch);
        if sync {
            let ended = self.sync(app, &project, &writer, now, &mut changed);
            if let Err(Stop::RateLimited(until)) = &ended {
                let mut slot = lock(&self.shared.slot);
                if self.shared.epoch.load(Ordering::SeqCst) == epoch {
                    slot.resume_at = Some(*until);
                }
            }
            log_ended(app, &ended, &writer);
        }
        if changed || lock(&self.shared.corpus).is_none() {
            self.reload(&writer);
        }
        self.embed(app, &writer);
        {
            let mut slot = lock(&self.shared.slot);
            if self.shared.epoch.load(Ordering::SeqCst) == epoch {
                slot.updating = false;
            }
        }
        self.emit(app);
    }

    fn sync<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        project: &Mounted,
        writer: &Writer<'_>,
        now: i64,
        changed: &mut bool,
    ) -> Result<(), Stop> {
        // TIX-FR-ANBL: before GitHub is asked, so a new repository that does
        // not resolve also removes the tickets of the previous one.
        if let Some(remotes) = remote_repositories(app) {
            *changed |= sync::forget_unnamed(writer, &remotes)?;
        }
        let (secret, repository) = match crate::github_polling::repository_access(app, &project.key)
        {
            Ok(access) => access,
            Err(code) => {
                return sync::record(writer, now, Err(sync::lookup_stop(code, now)));
            }
        };
        let source: Arc<dyn TicketSource> = match app.try_state::<TicketSourceSeam>() {
            Some(seam) => seam.0.clone(),
            None => Arc::new(HttpSource::for_host(&repository.host)),
        };
        let mut pages = 0usize;
        let mut page_stored = |changed: &mut bool| {
            // A page that changed no ticket needs no new corpus.
            if *changed {
                if pages.is_multiple_of(RELOAD_EVERY_PAGES) {
                    self.reload(writer);
                    *changed = false;
                }
                pages += 1;
            }
            self.emit(app);
        };
        Update {
            writer,
            source: source.as_ref(),
            secret: &secret,
            repository: &repository,
            now,
            page_stored: &mut page_stored,
            changed,
        }
        .run()
    }

    /// Build the corpus from the stored tickets. A stopped update builds none.
    fn reload(&self, writer: &Writer<'_>) {
        let Ok(tickets) = writer.with(|s| s.tickets()) else {
            return;
        };
        let corpus = Arc::new(Corpus::build(tickets));
        let mut held = lock(&self.shared.corpus);
        if self.shared.epoch.load(Ordering::SeqCst) == writer.epoch {
            *held = Some(corpus);
        }
    }

    /// The corpus that a search reads, built from the store where none is held.
    fn corpus(&self, dir: &RootFs, epoch: u64) -> Result<Arc<Corpus>, String> {
        let mut held = lock(&self.shared.corpus);
        if let Some(corpus) = held.as_ref() {
            return Ok(corpus.clone());
        }
        // A read of a passed epoch gives nothing, which must not stay as the
        // corpus of the next epoch.
        let Some(tickets) = self.read(dir, epoch, |s| s.tickets())? else {
            return Ok(Arc::new(Corpus::build(Vec::new())));
        };
        let corpus = Arc::new(Corpus::build(tickets));
        *held = Some(corpus.clone());
        Ok(corpus)
    }

    /// Read the store. `None` where there is no store file or the epoch passed.
    fn read<T>(
        &self,
        dir: &RootFs,
        epoch: u64,
        work: impl FnOnce(&Store) -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        let _db = lock(&self.shared.db);
        if self.shared.epoch.load(Ordering::SeqCst) != epoch {
            return Ok(None);
        }
        Store::open_existing(dir)?.map(|store| work(&store)).transpose()
    }

    /// The mounted project of an enabled search, with its epoch.
    fn current(&self) -> Option<(Mounted, u64)> {
        let slot = lock(&self.shared.slot);
        let project = slot.project.clone().filter(|_| slot.enabled)?;
        Some((project, self.shared.epoch.load(Ordering::SeqCst)))
    }

    /// Read the store of the enabled project.
    pub fn read_current<T>(
        &self,
        work: impl FnOnce(&Store) -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        match self.current() {
            Some((project, epoch)) => self.read(&project.dir, epoch, work),
            None => Ok(None),
        }
    }

    /// TIX-FR-OZTH: the best `limit` tickets for `query`, or `None` while the
    /// setting is off.
    pub fn rank<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        query: &str,
        limit: usize,
    ) -> Result<Option<Vec<super::TicketHit>>, String> {
        let Some((project, epoch)) = self.current() else {
            return Ok(None);
        };
        let corpus = self.corpus(&project.dir, epoch)?;
        let nearest = self.nearest(app, &project.dir, epoch, query, Corpus::pool(limit));
        Ok(Some(corpus.search(query, &nearest, limit)))
    }

    /// The hashes of the passages nearest to the query, or none where the
    /// vector part does not work (TIX-FR-OZTH).
    fn nearest<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        dir: &RootFs,
        epoch: u64,
        query: &str,
        limit: usize,
    ) -> Vec<String> {
        let Some(service) = app.try_project_store::<EmbeddingsService>() else {
            return Vec::new();
        };
        let Some(model) = service.working_model() else {
            return Vec::new();
        };
        let held = self.read(dir, epoch, |s| s.meta(meta::VECTOR_MODEL)).ok().flatten().flatten();
        if held.as_deref() != Some(model.as_str()) {
            return Vec::new();
        }
        let ranked = service.embed_query(query).and_then(|vector| {
            self.read(dir, epoch, |s| s.nearest(&vector, limit)).map(Option::unwrap_or_default)
        });
        ranked.unwrap_or_else(|_| {
            warn(app, "ticket vector search failed", log_fields! { "model" => model.as_str() });
            Vec::new()
        })
    }

    /// TIX-FR-CFFC: give each passage without a vector one, while embeddings
    /// work for the project.
    fn embed<R: Runtime>(&self, app: &AppHandle<R>, writer: &Writer<'_>) {
        let Some(service) = app.try_project_store::<EmbeddingsService>() else {
            return;
        };
        let Some(model) = service.working_model() else {
            return;
        };
        let Some(corpus) = lock(&self.shared.corpus).clone() else {
            return;
        };
        lock(&self.shared.slot).embedded_model = Some(model.clone());
        let hashes = corpus.passage_hashes();
        let missing = writer.with(|s| {
            if s.meta(meta::VECTOR_MODEL)?.as_deref() != Some(model.as_str()) {
                s.clear_vectors()?;
                s.set_meta(meta::VECTOR_MODEL, &model)?;
            }
            s.retain_vectors(&hashes.iter().cloned().collect())?;
            s.without_vector(&hashes)
        });
        let Ok(missing) = missing else {
            return;
        };
        for (index, batch) in missing.chunks(EMBED_BATCH).enumerate() {
            // One batch at least, so the vectors move on also under many
            // requests.
            if index > 0 && self.gives_way(writer.epoch) {
                return;
            }
            let texts: Vec<String> =
                batch.iter().filter_map(|hash| corpus.indexed_text(hash)).collect();
            let Ok(vectors) = service.embed_batch(&texts) else {
                warn(app, "ticket embedding failed", log_fields! { "model" => model.as_str() });
                return;
            };
            if service.working_model().as_deref() != Some(model.as_str()) {
                return;
            }
            let rows: Vec<(String, Vec<f32>)> = batch.iter().cloned().zip(vectors).collect();
            if writer.with(|s| s.put_vectors(&rows)).is_err() {
                return;
            }
        }
    }

    /// TIX-FR-FUGB: whether a sync is due, which runs on the thread of this
    /// job. The vectors that are still missing then stay wanted.
    fn gives_way(&self, epoch: u64) -> bool {
        let mut slot = lock(&self.shared.slot);
        if self.shared.epoch.load(Ordering::SeqCst) != epoch {
            return true;
        }
        if !slot.sync_wanted && !take_timed(&mut slot).is_zero() {
            return false;
        }
        slot.embed_wanted = true;
        true
    }

    /// Store tickets and ask for their vectors with no sync, for a test of the
    /// vectors.
    #[cfg(test)]
    pub(crate) fn seed(&self, tickets: &[(u64, &str, &str)]) {
        let (project, _) = self.current().expect("ticket search is on");
        let store = Store::open(&project.dir).unwrap();
        for (number, title, body) in tickets {
            let ticket = store::StoredTicket {
                number: *number,
                title: title.to_string(),
                body: body.to_string(),
                state: "open".to_string(),
                ..store::StoredTicket::default()
            };
            store.upsert(&ticket, 0).unwrap();
        }
        *lock(&self.shared.corpus) = None;
        let mut slot = lock(&self.shared.slot);
        slot.sync_wanted = false;
        slot.embed_wanted = true;
    }

    /// TIX-FR-OQNE: tell the windows of the project that the state changed.
    pub fn emit<R: Runtime>(&self, app: &AppHandle<R>) {
        let _ = app.emit_project(TICKET_SEARCH_CHANGED, ());
    }
}

/// The repositories that the configured remotes of the open project name, or
/// `None` where the remotes cannot be read.
fn remote_repositories<R: Runtime>(app: &AppHandle<R>) -> Option<Vec<String>> {
    use crate::github_publication::{configured_remotes, remotes::parse_remote_repository};
    let root = app.open_project_state()?.require_root().ok()?;
    crate::changes::open_repo(&root).ok()?;
    let keys = configured_remotes(&root)
        .iter()
        .filter_map(|remote| parse_remote_repository(&remote.url))
        .map(|named| Repository { host: named.host, owner: named.owner, name: named.repo }.key())
        .collect();
    Some(keys)
}

fn warn<R: Runtime>(app: &AppHandle<R>, message: &str, fields: logging::Fields) {
    logging::log_warn(app, &BUFFER, &[Domain::Backend, Domain::Remote], message, fields);
}

/// TIX-FR-VWIE: one record for each update, with a code and a count alone.
fn log_ended<R: Runtime>(app: &AppHandle<R>, ended: &Result<(), Stop>, writer: &Writer<'_>) {
    match ended {
        Ok(()) => {
            let tickets = writer.with(|s| s.count()).unwrap_or_default();
            logging::log_info(
                app,
                &BUFFER,
                &[Domain::Backend, Domain::Remote],
                "ticket index updated",
                log_fields! { "tickets" => tickets },
            );
        }
        Err(Stop::RateLimited(until)) => warn(
            app,
            "ticket index update waits for the rate limit",
            log_fields! { "until" => *until },
        ),
        Err(Stop::Failed(code)) => {
            warn(app, "ticket index update failed", log_fields! { "code" => code.as_str() })
        }
        Err(Stop::Cancelled) => {}
    }
}
