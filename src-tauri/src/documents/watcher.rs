//! The watch over the selected paths (DCL-FR-ZYQC, DCL-FR-ZZWW, DCL-FR-HWLW,
//! DCL-FR-UHWJ, DCL-FR-WABP, DCL-FR-NUGE).
//!
//! Every available source is watched: a folder recursively, and a file through
//! its parent folder. An unavailable source is watched through its nearest
//! parent folder that can be registered. A change that reaches a watched path
//! runs one refresh after a short debounce, so a burst of changes costs one
//! refresh. Closing the project stops the watch (DCL-FR-XHSJ).
//!
//! The watch registers interest with the operating system and reads no file, so
//! it does not go through `FsAccess`; every read the refresh then makes does
//! (DCL-FR-BAQY). The registration is also the only probe of a parent folder:
//! a path that does not exist cannot be registered.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::logging::LogLevel;

use super::log::DocLog;
use super::manager::lock;
use super::model::{normalise_path, Availability, DocumentSource, SourceKind};

/// How long a burst of changes is collected before it costs one refresh
/// (`watch_pump.rs`).
pub const DEBOUNCE: Duration = Duration::from_millis(400);

/// DCL-FR-WABP: how often a degraded watch runs a refresh.
pub const DEGRADED_INTERVAL: Duration = Duration::from_secs(60);

/// DCL-FR-UHWJ: whether a recursive watch of this platform registers a new
/// subfolder by itself, and reports a failure to do so. inotify on Linux has
/// one watch per folder, and notify adds the watch of a new folder with no
/// report when it fails, or not at all when the event that announced the folder
/// was lost.
pub const WATCH_COVERS_NEW_FOLDERS: bool = !cfg!(target_os = "linux");

/// One path to watch.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WatchTarget {
    pub path: PathBuf,
    pub recursive: bool,
    /// DCL-FR-NUGE: the parent folder of an unavailable source. When it cannot
    /// be registered, its nearest parent that can is registered in its place.
    pub fallback: bool,
}

/// What one report of the watch says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchReport {
    /// A watched path changed.
    Changed,
    /// DCL-FR-HWLW: the watch reported an error, so changes may be lost. It
    /// carries a fixed word for the cause, never a path.
    Failed(&'static str),
}

/// How an arm of the watch ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArmOutcome {
    /// A watch is installed.
    pub armed: bool,
    /// DCL-FR-WABP: every path was registered with no error.
    pub clean: bool,
}

fn parent_of(normalised: &str) -> Option<PathBuf> {
    let (parent, _) = normalised.rsplit_once('/')?;
    Some(PathBuf::from(if parent.is_empty() { "/" } else { parent }))
}

/// DCL-FR-ZYQC, DCL-FR-NUGE: the paths to watch for these sources. An available
/// folder is watched recursively, and an available file through its parent
/// folder. An unavailable source is watched through its parent folder, as a
/// fallback target. Sorted and free of repeats. A fallback target is dropped
/// when another target already reports its changes: one on the same path, or a
/// recursive one on a parent path. So a fallback never registers a path again
/// in another mode.
pub fn watch_targets(sources: &[DocumentSource]) -> Vec<WatchTarget> {
    let mut targets: Vec<WatchTarget> = Vec::new();
    for source in sources {
        let normalised = normalise_path(&source.path);
        let target = match (source.status, source.kind) {
            (Availability::Available, SourceKind::Folder) => {
                WatchTarget { path: PathBuf::from(normalised), recursive: true, fallback: false }
            }
            (Availability::Available, SourceKind::File) => {
                let Some(parent) = parent_of(&normalised) else {
                    continue;
                };
                WatchTarget { path: parent, recursive: false, fallback: false }
            }
            (Availability::Unavailable, _) => {
                let Some(parent) = parent_of(&normalised) else {
                    continue;
                };
                WatchTarget { path: parent, recursive: false, fallback: true }
            }
        };
        if !targets.contains(&target) {
            targets.push(target);
        }
    }
    // A recursive watch of a path also reports what a non-recursive one of the
    // same path would, and two registrations of one path would leave only the
    // mode of the last one.
    let recursive: BTreeSet<PathBuf> =
        targets.iter().filter(|t| t.recursive).map(|t| t.path.clone()).collect();
    targets.retain(|t| t.recursive || !recursive.contains(&t.path));
    let plain: Vec<WatchTarget> = targets.iter().filter(|t| !t.fallback).cloned().collect();
    targets.retain(|t| {
        !t.fallback
            || !plain
                .iter()
                .any(|p| p.path == t.path || (p.recursive && t.path.starts_with(&p.path)))
    });
    targets.sort();
    targets
}

#[derive(Default)]
struct Watching {
    os_watch: Option<RecommendedWatcher>,
    targets: Vec<WatchTarget>,
    /// DCL-FR-NUGE: for each fallback target, the path that is registered for
    /// it now: the target itself, or its nearest parent that could be.
    fallbacks: BTreeMap<PathBuf, PathBuf>,
    /// DCL-FR-UHWJ: the folders below folder sources that the watch covers.
    folders: BTreeSet<String>,
    /// Bumped by every `stop`, so a watch that was being set up when the stop
    /// came is recognised and dropped instead of installed (DCL-FR-XHSJ).
    epoch: u64,
}

/// The live watch and the scheduler of background refreshes, as managed state.
pub struct DocumentsWatcher {
    inner: Mutex<Watching>,
    /// A refresh has been asked for and has not started yet.
    pub(super) pending: AtomicBool,
    /// A background thread is draining `pending`.
    pub(super) running: AtomicBool,
    /// DCL-FR-ZZWW: catch-up refreshes that wait for their delay.
    pub(super) delayed: AtomicUsize,
    /// DCL-FR-WABP: the watch reported an error or could not register a path.
    degraded: AtomicBool,
    /// DCL-FR-WABP: the next refresh arms the watch again, also when its
    /// targets did not change, so a degraded watch can become clean.
    force_rearm: AtomicBool,
    /// DCL-FR-WABP: a thread runs the refreshes of a degraded watch.
    pub(super) timer_running: AtomicBool,
    /// Wakes the timer thread at once on a stop.
    timer_wake: (Mutex<u64>, Condvar),
    /// Moved by every arm and every stop. A report of a watch that a stop or a
    /// new arm replaced is dropped, so it cannot make the watch degraded after
    /// a close (DCL-FR-XHSJ, DCL-FR-WABP).
    live: Arc<AtomicU64>,
    /// Serialises the arms, so the watch that is installed last is also the
    /// one whose reports count. A stop does not take it, so it stays bounded.
    arming: Mutex<()>,
    degraded_interval: Duration,
    /// How a path is registered with the operating system. A test substitutes
    /// one that fails, or that changes the disk while it registers.
    register: Box<SharedRegister>,
    /// DCL-FR-UHWJ: the refresh registers new folders itself.
    registers_new_folders: bool,
}

/// A registration that managed state can hold.
pub(super) type SharedRegister =
    dyn Fn(&mut RecommendedWatcher, &Path, bool) -> Result<(), &'static str> + Send + Sync;

impl Default for DocumentsWatcher {
    fn default() -> Self {
        DocumentsWatcher::with_degraded_interval(DEGRADED_INTERVAL)
    }
}

/// How a path is registered with the operating system. The real one watches
/// the path; a test substitutes one that fails or waits. A failure gives a
/// fixed word for its cause (`watch_pump::cause_of`).
pub(super) type Register<'a> =
    dyn Fn(&mut RecommendedWatcher, &Path, bool) -> Result<(), &'static str> + 'a;

pub(super) fn register_with_os(
    os_watch: &mut RecommendedWatcher,
    path: &Path,
    recursive: bool,
) -> Result<(), &'static str> {
    let mode = if recursive { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
    os_watch.watch(path, mode).map_err(|error| super::watch_pump::cause_of(&error))
}

/// DCL-FR-NUGE: register `path`, or else its nearest parent that can be
/// registered, and stop before `stop_at`. Returns the path that was
/// registered, or the cause of the last failure.
fn register_nearest(
    os_watch: &mut RecommendedWatcher,
    path: &Path,
    stop_at: Option<&Path>,
    register: &Register<'_>,
) -> Result<PathBuf, &'static str> {
    let mut cause = "not_found";
    let mut candidate = Some(path);
    while let Some(at) = candidate {
        if Some(at) == stop_at {
            return Err(cause);
        }
        match register(os_watch, at, false) {
            Ok(()) => return Ok(at.to_path_buf()),
            Err(failure) => cause = failure,
        }
        candidate = at.parent();
    }
    Err(cause)
}

/// The topmost folders of `folders`: a recursive registration of one covers
/// the folders below it.
fn topmost(folders: &[String]) -> Vec<&str> {
    let all: BTreeSet<&str> = folders.iter().map(String::as_str).collect();
    all.iter()
        .copied()
        .filter(|folder| {
            parent_of(folder).is_none_or(|parent| !all.contains(parent.to_string_lossy().as_ref()))
        })
        .collect()
}

impl DocumentsWatcher {
    /// A watcher whose degraded watch refreshes every `interval`. A test gives
    /// a short one.
    pub fn with_degraded_interval(interval: Duration) -> Self {
        DocumentsWatcher {
            inner: Mutex::new(Watching::default()),
            pending: AtomicBool::new(false),
            running: AtomicBool::new(false),
            delayed: AtomicUsize::new(0),
            degraded: AtomicBool::new(false),
            force_rearm: AtomicBool::new(false),
            timer_running: AtomicBool::new(false),
            timer_wake: (Mutex::new(0), Condvar::new()),
            live: Arc::new(AtomicU64::new(0)),
            arming: Mutex::new(()),
            degraded_interval: interval,
            register: Box::new(register_with_os),
            registers_new_folders: !WATCH_COVERS_NEW_FOLDERS,
        }
    }

    /// A watcher with the registration and the platform rule of DCL-FR-UHWJ
    /// given, for a test.
    #[cfg(test)]
    pub fn with_hooks(
        interval: Duration,
        register: Box<SharedRegister>,
        registers_new_folders: bool,
    ) -> Self {
        DocumentsWatcher {
            register,
            registers_new_folders,
            ..DocumentsWatcher::with_degraded_interval(interval)
        }
    }

    /// DCL-FR-XHSJ: stop watching. Idempotent, and bounded in time: it holds the
    /// lock only to take the watch out, so it never waits for a watch that is
    /// still registering its paths, and the teardown of the old watch runs on a
    /// thread of its own. It also ends the degraded state and its timer.
    pub fn stop(&self) {
        let old = {
            let mut inner = lock(&self.inner);
            inner.epoch += 1;
            inner.targets.clear();
            inner.fallbacks.clear();
            inner.folders.clear();
            inner.os_watch.take()
        };
        self.live.fetch_add(1, Ordering::SeqCst);
        self.pending.store(false, Ordering::SeqCst);
        self.degraded.store(false, Ordering::SeqCst);
        self.force_rearm.store(false, Ordering::SeqCst);
        self.wake_timer();
        if let Some(old) = old {
            crate::project_scope::context::thread_spawn(move || drop(old));
        }
    }

    /// DCL-FR-NUGE: the path registered for each fallback target, for a test.
    #[cfg(test)]
    pub(super) fn fallback_paths(&self) -> BTreeMap<PathBuf, PathBuf> {
        lock(&self.inner).fallbacks.clone()
    }

    /// DCL-FR-UHWJ: the folders the watch covers, for a test.
    #[cfg(test)]
    pub(super) fn covered_folders(&self) -> BTreeSet<String> {
        lock(&self.inner).folders.clone()
    }

    /// The paths watched now.
    pub fn targets(&self) -> Vec<WatchTarget> {
        lock(&self.inner).targets.clone()
    }

    /// Whether a watch is armed.
    pub fn is_armed(&self) -> bool {
        lock(&self.inner).os_watch.is_some()
    }

    /// DCL-FR-WABP: whether the watch is degraded.
    pub fn is_degraded(&self) -> bool {
        self.degraded.load(Ordering::SeqCst)
    }

    /// DCL-FR-WABP: mark the watch degraded. Returns whether it was not before.
    pub fn mark_degraded(&self) -> bool {
        !self.degraded.swap(true, Ordering::SeqCst)
    }

    /// DCL-FR-WABP: end the degraded state. Returns whether it was degraded.
    fn mark_clean(&self) -> bool {
        self.degraded.swap(false, Ordering::SeqCst)
    }

    /// DCL-FR-WABP: ask the next refresh to arm the watch again.
    pub fn request_rearm(&self) {
        self.force_rearm.store(true, Ordering::SeqCst);
    }

    /// Whether the next arm is asked for, and clear the request.
    pub fn take_rearm_request(&self) -> bool {
        self.force_rearm.swap(false, Ordering::SeqCst)
    }

    /// How long the degraded timer waits between refreshes.
    pub fn degraded_interval(&self) -> Duration {
        self.degraded_interval
    }

    /// The count of stops and wakes, which the timer thread compares to see
    /// that it must end.
    pub fn timer_epoch(&self) -> u64 {
        *lock(&self.timer_wake.0)
    }

    fn wake_timer(&self) {
        let (count, condvar) = &self.timer_wake;
        *lock(count) += 1;
        condvar.notify_all();
    }

    /// DCL-FR-WABP: wait one interval of the degraded timer, or less when a stop
    /// wakes it. Returns whether the full interval passed with no stop.
    pub fn wait_interval(&self, epoch: u64) -> bool {
        let (count, condvar) = &self.timer_wake;
        let guard = lock(count);
        if *guard != epoch {
            return false;
        }
        let (guard, timeout) = condvar
            .wait_timeout_while(guard, self.degraded_interval, |c| *c == epoch)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        timeout.timed_out() && *guard == epoch
    }

    /// Replace the watch with one over `targets`. Best effort: a path the
    /// operating system cannot watch is logged and skipped, and the refresh that
    /// follows an add or a remove still runs.
    pub fn watch(
        &self,
        targets: Vec<WatchTarget>,
        log: &dyn DocLog,
        on_report: impl Fn(WatchReport) + Send + 'static,
    ) -> ArmOutcome {
        self.watch_with(targets, log, on_report, &*self.register)
    }

    /// `watch` with the registration of each path given. The registration of a
    /// large folder can take long, so it runs outside the lock; a `stop` that
    /// came meanwhile discards the watch when it is done.
    ///
    /// DCL-FR-WABP: an arm that registers every path ends the degraded state,
    /// and an arm that fails to register one makes the watch degraded.
    pub(super) fn watch_with(
        &self,
        targets: Vec<WatchTarget>,
        log: &dyn DocLog,
        on_report: impl Fn(WatchReport) + Send + 'static,
        register: &Register<'_>,
    ) -> ArmOutcome {
        let _arming = lock(&self.arming);
        self.arm_locked(targets, log, on_report, register)
    }

    /// Arm the watch over `targets`, unless a watch over the same targets is
    /// armed already and no new arm is `forced`. Returns `None` when the watch
    /// stays as it is. The check and the arm are one step, so two refreshes
    /// that run together arm once.
    pub fn watch_unless_in_place(
        &self,
        targets: Vec<WatchTarget>,
        forced: bool,
        log: &dyn DocLog,
        on_report: impl Fn(WatchReport) + Send + 'static,
    ) -> Option<ArmOutcome> {
        let _arming = lock(&self.arming);
        let in_place = {
            let inner = lock(&self.inner);
            inner.targets == targets && (inner.os_watch.is_some() || targets.is_empty())
        };
        if in_place && !forced {
            return None;
        }
        Some(self.arm_locked(targets, log, on_report, &*self.register))
    }

    fn arm_locked(
        &self,
        targets: Vec<WatchTarget>,
        log: &dyn DocLog,
        on_report: impl Fn(WatchReport) + Send + 'static,
        register: &Register<'_>,
    ) -> ArmOutcome {
        let (epoch, old) = {
            let mut inner = lock(&self.inner);
            inner.targets = targets.clone();
            inner.fallbacks.clear();
            inner.folders.clear();
            (inner.epoch, inner.os_watch.take())
        };
        let arm = self.live.fetch_add(1, Ordering::SeqCst) + 1;
        drop(old);
        if targets.is_empty() {
            self.note_clean(log);
            return ArmOutcome { armed: false, clean: true };
        }
        let live = Arc::clone(&self.live);
        let mut os_watch = match super::watch_pump::start(DEBOUNCE, move |report| {
            // A report of a watch that was replaced or stopped is dropped.
            if live.load(Ordering::SeqCst) == arm {
                on_report(report);
            }
        }) {
            Ok(os_watch) => os_watch,
            Err(error) => {
                log.log(
                    LogLevel::Warn,
                    "documents watch could not start",
                    crate::log_fields! {
                        "targets" => targets.len(),
                        "cause" => super::watch_pump::cause_of(&error),
                    },
                );
                self.note_degraded_unless_stopped(epoch, log);
                return ArmOutcome::default();
            }
        };
        let mut watched = 0usize;
        let mut clean = true;
        let mut fallbacks = BTreeMap::new();
        for target in &targets {
            let registered = if target.fallback {
                register_nearest(&mut os_watch, &target.path, None, register)
                    .map(|at| drop(fallbacks.insert(target.path.clone(), at)))
            } else {
                register(&mut os_watch, &target.path, target.recursive)
            };
            match registered {
                Ok(()) => watched += 1,
                Err(cause) => {
                    clean = false;
                    log.log(
                        LogLevel::Warn,
                        "documents path could not be watched",
                        crate::log_fields! {
                            "recursive" => target.recursive,
                            "fallback" => target.fallback,
                            "cause" => cause,
                        },
                    );
                }
            }
        }
        if watched == 0 {
            self.note_degraded_unless_stopped(epoch, log);
            return ArmOutcome::default();
        }
        let mut inner = lock(&self.inner);
        if inner.epoch != epoch {
            // A stop came while the paths were registered.
            drop(inner);
            crate::project_scope::context::thread_spawn(move || drop(os_watch));
            return ArmOutcome::default();
        }
        inner.os_watch = Some(os_watch);
        inner.fallbacks = fallbacks;
        drop(inner);
        if clean {
            self.note_clean(log);
        } else {
            self.note_degraded(log);
        }
        ArmOutcome { armed: true, clean }
    }

    /// DCL-FR-NUGE: register a fallback target at a path nearer to it than the
    /// one registered now, when such a path can be registered now. Returns
    /// whether a registration moved, so the caller runs one refresh to catch
    /// the changes that occurred before it (DCL-FR-ZZWW).
    ///
    /// Where a deleted folder loses its watch (DCL-FR-UHWJ), a fallback whose
    /// registered folder is gone moves up to the nearest parent that is there.
    pub fn move_fallbacks_nearer(&self) -> bool {
        self.move_fallbacks_nearer_with(
            self.registers_new_folders,
            &*self.register,
            &unregister_with_os,
        )
    }

    pub(super) fn move_fallbacks_nearer_with(
        &self,
        revalidate: bool,
        register: &Register<'_>,
        unregister: &dyn Fn(&mut RecommendedWatcher, &Path),
    ) -> bool {
        let _arming = lock(&self.arming);
        let (epoch, mut os_watch, mut fallbacks, plain) = {
            let mut inner = lock(&self.inner);
            if inner.fallbacks.is_empty() {
                return false;
            }
            let plain: BTreeSet<PathBuf> =
                inner.targets.iter().filter(|t| !t.fallback).map(|t| t.path.clone()).collect();
            let Some(os_watch) = inner.os_watch.take() else {
                return false;
            };
            (inner.epoch, os_watch, inner.fallbacks.clone(), plain)
        };
        let mut moved = false;
        let keys: Vec<PathBuf> = fallbacks.keys().cloned().collect();
        for target in keys {
            let current = fallbacks[&target].clone();
            let nearer = if current == target {
                None
            } else {
                register_nearest(&mut os_watch, &target, Some(&current), register).ok()
            };
            // On a platform where a deleted folder loses its watch, the path
            // registered now is checked again. When it is gone, the fallback
            // moves up to the nearest parent that is still there.
            let nearer = match nearer {
                Some(nearer) => nearer,
                None if revalidate && register(&mut os_watch, &current, false).is_err() => {
                    match current
                        .parent()
                        .and_then(|p| register_nearest(&mut os_watch, p, None, register).ok())
                    {
                        Some(parent) => parent,
                        None => continue,
                    }
                }
                None => continue,
            };
            fallbacks.insert(target, nearer);
            // The old path stays registered while another target needs it.
            let shared = plain.contains(&current) || fallbacks.values().any(|at| *at == current);
            if !shared {
                unregister(&mut os_watch, &current);
            }
            moved = true;
        }
        self.put_back(epoch, os_watch, |inner| inner.fallbacks = fallbacks) && moved
    }

    /// Install `os_watch` again after a registration that ran with `inner`
    /// unlocked, so a stop never waited for it (DCL-FR-XHSJ). A stop that came
    /// meanwhile discards it instead. Returns whether it was installed.
    fn put_back(
        &self,
        epoch: u64,
        os_watch: RecommendedWatcher,
        update: impl FnOnce(&mut Watching),
    ) -> bool {
        let mut inner = lock(&self.inner);
        if inner.epoch != epoch {
            drop(inner);
            crate::project_scope::context::thread_spawn(move || drop(os_watch));
            return false;
        }
        inner.os_watch = Some(os_watch);
        update(&mut inner);
        true
    }

    /// DCL-FR-UHWJ: register the folders in `folders` that the watch does not
    /// cover yet, on a platform where the recursive watch does not do so by
    /// itself, and remember `folders` as covered. Returns `None` when there was
    /// nothing to do, or whether every registration succeeded. A failure makes
    /// the watch degraded.
    pub fn register_new_folders(
        &self,
        folders: &BTreeSet<String>,
        log: &dyn DocLog,
    ) -> Option<bool> {
        self.register_new_folders_with(folders, log, self.registers_new_folders, &*self.register)
    }

    pub(super) fn register_new_folders_with(
        &self,
        folders: &BTreeSet<String>,
        log: &dyn DocLog,
        needed: bool,
        register: &Register<'_>,
    ) -> Option<bool> {
        let _arming = lock(&self.arming);
        let (epoch, mut os_watch, fresh) = {
            let mut inner = lock(&self.inner);
            inner.os_watch.as_ref()?;
            let fresh: Vec<String> = folders.difference(&inner.folders).cloned().collect();
            inner.folders = folders.clone();
            if !needed || fresh.is_empty() {
                return None;
            }
            (inner.epoch, inner.os_watch.take()?, fresh)
        };
        let mut failed = 0usize;
        let mut cause = "";
        for folder in topmost(&fresh) {
            if let Err(failure) = register(&mut os_watch, Path::new(folder), true) {
                failed += 1;
                cause = failure;
            }
        }
        if !self.put_back(epoch, os_watch, |_| {}) {
            return None;
        }
        if failed > 0 {
            log.log(
                LogLevel::Warn,
                "documents folders could not be watched",
                crate::log_fields! { "folders" => failed, "cause" => cause },
            );
            self.note_degraded(log);
        }
        Some(failed == 0)
    }

    /// DCL-FR-UHWJ: remember `folders` as covered by the arm that just ran, so
    /// they are not registered a second time.
    pub fn set_covered_folders(&self, folders: BTreeSet<String>) {
        lock(&self.inner).folders = folders;
    }

    /// DCL-FR-WABP, DCL-FR-XHSJ: enter the degraded state for an arm that began
    /// at `epoch`, unless a stop came after it.
    fn note_degraded_unless_stopped(&self, epoch: u64, log: &dyn DocLog) {
        if lock(&self.inner).epoch == epoch {
            self.note_degraded(log);
        }
    }

    /// DCL-FR-WABP: enter the degraded state, with a `WARN` record on entry.
    pub fn note_degraded(&self, log: &dyn DocLog) {
        if self.mark_degraded() {
            log.log(LogLevel::Warn, "documents watch is degraded", crate::log_fields! {});
        }
    }

    /// DCL-FR-WABP: leave the degraded state, with an `INFO` record on exit.
    fn note_clean(&self, log: &dyn DocLog) {
        if self.mark_clean() {
            self.wake_timer();
            log.log(LogLevel::Info, "documents watch is healthy again", crate::log_fields! {});
        }
    }
}

fn unregister_with_os(os_watch: &mut RecommendedWatcher, path: &Path) {
    let _ = os_watch.unwatch(path);
}
