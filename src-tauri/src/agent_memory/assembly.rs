//! The one place that selects the adapters of the memory (MEM-FR-BHBA). A new
//! store is one more arm of [`MemoryHost::open`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use tauri::{AppHandle, Manager, Runtime};

use super::core::{Adapters, AgentMemory};
use super::in_memory::InMemoryStore;
use super::model::AgentIdentity;
use super::ports::{Evidence, MemoryStore};
use super::sources::{NoSources, ProjectSources};
use super::sqlite::{Embedder, SqliteStore, FILE};
use super::StoreChoice;
use crate::agent_conversations::OwnedRoots;
use crate::agents::default_agent::has_memory;
use crate::embeddings::EmbeddingsService;
use crate::global_settings::{GlobalSettingsStore, MemorySettings};
use crate::log_fields;
use crate::logging::{log_info, log_warn, Domain, LogSink, BUFFER};
use crate::project_scope::ProjectStores;

/// What selects the stores of this process. Managed by the application. Where it is absent, there is no memory.
#[derive(Default)]
pub struct MemoryHost {
    /// Test support: a store other than the one of the process.
    choice: Option<StoreChoice>,
    /// Test support: the folder of the author file.
    author_dir: Option<PathBuf>,
    /// One change at a time (`Adapters::writes`).
    writes: Arc<Mutex<()>>,
    /// The `in_memory` stores, which live as long as the process.
    in_memory: Mutex<HashMap<PathBuf, Arc<InMemoryStore>>>,
    /// One identity is made at a time (AGR-FR-RKST).
    naming: Mutex<()>,
    /// AGR-FR-EIQA: the identity of a process whose stores leave nothing behind.
    of_process: OnceLock<AgentIdentity>,
}

impl MemoryHost {
    #[cfg(test)]
    pub fn for_test(choice: StoreChoice, author_dir: &Path) -> MemoryHost {
        MemoryHost {
            choice: Some(choice),
            author_dir: Some(author_dir.into()),
            ..MemoryHost::default()
        }
    }

    fn choice(&self) -> StoreChoice {
        self.choice.unwrap_or_else(super::chosen_store)
    }

    fn author_folder(&self) -> Result<PathBuf, String> {
        match &self.author_dir {
            Some(dir) => Ok(dir.clone()),
            None => crate::fs::app_data_dir().map_err(|e| e.to_string()),
        }
    }

    /// AGR-FR-RKST, AGR-FR-EIQA: the identity of the default agent, made where
    /// there is none. It is an error where the author file can not be read,
    /// because a new identity would then leave the memory with no owner.
    pub(super) fn default_identity(
        &self,
        settings: &GlobalSettingsStore,
    ) -> Result<AgentIdentity, String> {
        if let Some(kept) = settings.load_default_agent_identity()? {
            return Ok(kept);
        }
        let _one = self.naming.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(kept) = settings.load_default_agent_identity()? {
            return Ok(kept);
        }
        match self.choice() {
            StoreChoice::Sqlite => {
                let file = self.author_folder()?.join(FILE);
                let identity =
                    SqliteStore::open(&file, None)?.default_or(AgentIdentity::random())?;
                // The author file has it, so a store that can not be written now
                // gets it at the next start.
                let _ = settings.save_default_agent_identity(&identity);
                Ok(identity)
            }
            StoreChoice::InMemory => Ok(self.of_process.get_or_init(AgentIdentity::random).clone()),
            StoreChoice::Off => Err("memory is off".into()),
        }
    }

    /// The store of the folder `dir`. A file is opened for each use, because a
    /// project move can put another file in its place.
    fn store(
        &self,
        dir: &Path,
        embedder: Option<Arc<dyn Embedder>>,
    ) -> Result<Arc<dyn MemoryStore>, String> {
        match self.choice() {
            StoreChoice::Sqlite => Ok(Arc::new(SqliteStore::open(&dir.join(FILE), embedder)?)),
            StoreChoice::InMemory => {
                let mut kept = self.in_memory.lock().unwrap_or_else(PoisonError::into_inner);
                Ok(Arc::clone(kept.entry(dir.to_path_buf()).or_default()) as Arc<dyn MemoryStore>)
            }
            StoreChoice::Off => Err("memory is off".into()),
        }
    }
}

/// MEM-FR-YZAK: the embeddings of the open project, as the vectors of a store.
struct ProjectEmbedder<R: Runtime>(AppHandle<R>);

impl<R: Runtime> Embedder for ProjectEmbedder<R> {
    fn model(&self) -> Option<String> {
        self.0.try_project_store::<EmbeddingsService>()?.working_model()
    }

    fn query(&self, text: &str) -> Option<Vec<f32>> {
        self.0.try_project_store::<EmbeddingsService>()?.embed_query(text).ok()
    }

    fn passages(&self, texts: &[String]) -> Option<Vec<Vec<f32>>> {
        self.0.try_project_store::<EmbeddingsService>()?.embed_batch(texts).ok()
    }
}

fn settings_of<R: Runtime>(app: &AppHandle<R>) -> MemorySettings {
    let store = app.try_state::<GlobalSettingsStore>();
    store.and_then(|store| store.load_memory_settings().ok()).unwrap_or_default()
}

/// MEM-FR-YAMG: whether memory is on. It opens no store.
pub fn is_on<R: Runtime>(app: &AppHandle<R>) -> bool {
    let host = app.try_state::<MemoryHost>();
    host.is_some_and(|host| host.choice() != StoreChoice::Off) && settings_of(app).enabled
}

/// AGR-FR-RKST: the identity of the default agent of this installation.
pub fn default_identity<R: Runtime>(app: &AppHandle<R>) -> Result<AgentIdentity, String> {
    let host = app.try_state::<MemoryHost>().ok_or("there is no memory")?;
    let settings = app.try_state::<GlobalSettingsStore>().ok_or("there are no settings")?;
    host.default_identity(&settings)
}

/// MEM-FR-YXGU: the owner of the memory of the agent `agent_id`, or `None` for an
/// agent with no memory. `None` also where the identity can not be read now.
pub fn memory_identity<R: Runtime>(app: &AppHandle<R>, agent_id: &str) -> Option<AgentIdentity> {
    let settings = app.try_state::<GlobalSettingsStore>()?;
    has_memory(&settings, agent_id).then(|| default_identity(app).ok())?
}

/// MEM-FR-LWOS: each identity that has records in the project with these roots.
pub fn owners_in_project<R: Runtime>(
    app: &AppHandle<R>,
    roots: &OwnedRoots,
) -> Result<Vec<AgentIdentity>, String> {
    let host = app.try_state::<MemoryHost>().ok_or("there is no memory")?;
    if host.choice() == StoreChoice::Off {
        return Ok(Vec::new());
    }
    let default = default_identity(app)?;
    open_claimed(app, &host, roots.store.path(), None, &default)?.owners()
}

/// MEM-FR-XPRJ: the store of `dir`. What belongs to the default agent of another
/// installation goes to `default`, the one of this installation.
fn open_claimed<R: Runtime>(
    app: &AppHandle<R>,
    host: &MemoryHost,
    dir: &Path,
    embedder: Option<Arc<dyn Embedder>>,
    default: &AgentIdentity,
) -> Result<Arc<dyn MemoryStore>, String>
where
    AppHandle<R>: LogSink,
{
    let store = host.store(dir, embedder)?;
    if store.claim_default(default)? {
        log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "an agent memory store was given to the default agent of this installation",
            log_fields! { "owner" => default.as_str() },
        );
    }
    Ok(store)
}

/// PMV-FR-RDDA: give the memory of a project that arrived in `dir` to the default
/// agent of this installation. A failure is no reason to stop a move: each later
/// open does the same.
pub fn claim_moved<R: Runtime>(app: &AppHandle<R>, dir: &Path) {
    let Some(host) = app.try_state::<MemoryHost>() else { return };
    if host.choice() != StoreChoice::Sqlite {
        return;
    }
    let claimed =
        default_identity(app).and_then(|own| open_claimed(app, &host, dir, None, &own).map(|_| ()));
    if let Err(reason) = claimed {
        log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "the agent memory of a moved project has no owner yet",
            log_fields! { "reason" => reason },
        );
    }
}

/// The memory of `owner` as the running code uses it: of the project with these
/// roots, or of the author alone where no project is open.
pub fn memory_of<R: Runtime>(
    app: &AppHandle<R>,
    owner: &AgentIdentity,
    roots: Option<&OwnedRoots>,
) -> AgentMemory
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    match is_on(app) {
        true => authors_memory(app, owner, roots),
        false => AgentMemory::off(owner.clone()),
    }
}

/// [`memory_of`] for what the author does with the entries. The author can read
/// and erase them also while Gerald does not use them (MEM-FR-YAMG).
pub fn authors_memory<R: Runtime>(
    app: &AppHandle<R>,
    owner: &AgentIdentity,
    roots: Option<&OwnedRoots>,
) -> AgentMemory
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    assembled(app, owner, roots, None)
}

/// [`memory_of`] for the tools of a turn, which can look up the words that a new entry
/// rests on (MEM-FR-WSUU).
pub fn memory_for_turn<R: Runtime>(
    app: &AppHandle<R>,
    owner: &AgentIdentity,
    roots: &OwnedRoots,
    evidence: Arc<dyn Evidence>,
) -> AgentMemory
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    match is_on(app) {
        true => assembled(app, owner, Some(roots), Some(evidence)),
        false => AgentMemory::off(owner.clone()),
    }
}

/// [`memory_of`] for a dream, which needs evidence for each change (DRM-FR-RHLV).
/// Off where the author turned the dreams off (MEM-FR-HXJH).
pub fn memory_for_dream<R: Runtime>(
    app: &AppHandle<R>,
    owner: &AgentIdentity,
    roots: &OwnedRoots,
    evidence: Arc<dyn Evidence>,
) -> AgentMemory
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    match dreams_are_on(app) {
        true => assembled(app, owner, Some(roots), Some(evidence)),
        false => AgentMemory::off(owner.clone()),
    }
}

/// MEM-FR-HXJH.
pub fn dreams_are_on<R: Runtime>(app: &AppHandle<R>) -> bool {
    is_on(app) && settings_of(app).review
}

fn assembled<R: Runtime>(
    app: &AppHandle<R>,
    owner: &AgentIdentity,
    roots: Option<&OwnedRoots>,
    evidence: Option<Arc<dyn Evidence>>,
) -> AgentMemory
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    let Some(host) = app.try_state::<MemoryHost>() else {
        return AgentMemory::off(owner.clone());
    };
    if host.choice() == StoreChoice::Off {
        return AgentMemory::off(owner.clone());
    }
    let embedder = || Some(Arc::new(ProjectEmbedder(app.clone())) as Arc<dyn Embedder>);
    let default = default_identity(app);
    let open = |dir: Result<PathBuf, String>| {
        open_claimed(app, &host, &dir?, embedder(), default.as_ref().map_err(Clone::clone)?)
    };
    let author = open(host.author_folder());
    let project =
        open(roots.map(|roots| roots.store.path().into()).ok_or("no project is open".into()));
    AgentMemory::new(
        owner.clone(),
        Adapters {
            author,
            project,
            sources: match roots {
                Some(roots) => Arc::new(ProjectSources { app: app.clone(), roots: roots.clone() }),
                None => Arc::new(NoSources),
            },
            evidence,
            present: crate::actors::present_person(app),
            clock: Arc::new(now_seconds),
            writes: Arc::clone(&host.writes),
        },
    )
}

fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}
