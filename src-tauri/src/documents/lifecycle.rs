//! The Documents collection on the application: open with the project, refresh
//! in the background, watch the selected paths, and close
//! (`DCL-documents-collection.md` DCL-FR-QGLH, DCL-FR-LRUP, DCL-FR-ZYQC,
//! DCL-FR-PTRP, DCL-FR-XHSJ).
//!
//! The pure core is in `manager.rs`. This module gives it the Tauri pieces it
//! must not hold: the user-global store that keeps the sources, the event that
//! announces a new snapshot, the watch, the background thread, and the hand-over
//! to the `documents` index of `BMI-bm25-indexing.md`.

use crate::project::OpenProject as _;
use crate::project_scope::events::EmitToProject;
use crate::project_scope::ProjectStores;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use tauri::Manager;

use crate::bm25_index::{self, PassScope};
use crate::global_settings::GlobalSettingsStore;
use crate::logging::LogLevel;

use super::log::DocLog;
use super::manager::{DocumentsCollection, Persist, RefreshOutcome};
use super::model::{
    format_of, DocumentsError, DocumentsSnapshot, PickDocumentSourcesResult, PickMode, SourceKind,
    StoredSource,
};
use super::typed::{worktree_type_sources, TypeSources};
use super::watcher::{watch_targets, DocumentsWatcher, WatchReport};

/// DCL-FR-PTRP: the event that carries the whole snapshot to the frontend.
pub const DOCUMENTS_CHANGED: &str = "documents-changed";

/// DCL-FR-QGLH: the content root of a project was mounted. This runs on a project
/// open and on every change of active worktree, because both mount a root.
///
/// An open loads the stored sources and starts the collection. A change of
/// worktree finds the collection already open for the same project key, so it
/// changes no source and only asks for one refresh (DCL-FR-XHSJ). The refresh
/// runs in the background, so the mount never waits for it.
pub fn on_content_root_mounted<R: tauri::Runtime>(app: &tauri::AppHandle<R>, project_key: &str) {
    let (Some(collection), Some(_)) = (
        app.try_project_store::<DocumentsCollection>(),
        app.try_project_store::<DocumentsWatcher>(),
    ) else {
        return;
    };
    if project_key.is_empty() {
        return;
    }
    if !collection.is_open_for(project_key) {
        let stored = match app.try_state::<GlobalSettingsStore>() {
            Some(store) => store.load_document_sources(project_key).map_err(|_| ()),
            None => Err(()),
        };
        let store_ok = stored.is_ok();
        let count = stored.as_ref().map(Vec::len).unwrap_or(0);
        collection.open(project_key, stored);
        if store_ok {
            app.log(
                LogLevel::Info,
                "documents collection opened",
                crate::log_fields! { "sources" => count },
            );
        } else {
            app.log(LogLevel::Error, "document sources could not be read", crate::log_fields! {});
        }
    }
    request_refresh(app);
}

/// DCL-FR-XHSJ: closing the project stops the watch, discards the snapshot, the
/// sources in memory, and the documents instance, and keeps the PDF cache for
/// the application session. The `documents` index goes with the other indexes
/// (BMI-FR-25).
pub fn on_project_closed<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    // The collection closes first and the watch stops after it, so a refresh that
    // is still running and arms a watch late finds the collection closed, and
    // stops that watch itself (see `rearm_watch`).
    if let Some(collection) = app.try_project_store::<DocumentsCollection>() {
        if collection.is_open() {
            collection.close();
            app.log(LogLevel::Info, "documents collection closed", crate::log_fields! {});
        }
    }
    if let Some(watcher) = app.try_project_store::<DocumentsWatcher>() {
        watcher.stop();
    }
    if let Some(fs) = crate::fs::project_fs_state(app) {
        fs.discard_documents();
    }
}

/// DCL-FR-QGLH, DCL-FR-ZYQC: ask for a refresh. It returns at once. A burst of
/// requests costs one refresh after the one that is running, so the watch and
/// the commands never queue one refresh per request.
pub fn request_refresh<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Some(watcher) = app.try_project_store::<DocumentsWatcher>() else {
        return;
    };
    watcher.pending.store(true, Ordering::SeqCst);
    if watcher.running.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    crate::project_scope::context::thread_spawn(move || {
        let Some(watcher) = app.try_project_store::<DocumentsWatcher>() else {
            return;
        };
        loop {
            while watcher.pending.swap(false, Ordering::SeqCst) {
                let outcome =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_refresh(&app)));
                if outcome.is_err() {
                    // DCL-FR-UPFP: a failed refresh is an `ERROR` record. The
                    // thread carries on, so the next change still refreshes.
                    app.log(LogLevel::Error, "documents refresh failed", crate::log_fields! {});
                }
            }
            watcher.running.store(false, Ordering::SeqCst);
            // A request that landed after the last check and before the store
            // above would otherwise wait for the next one.
            if !watcher.pending.load(Ordering::SeqCst)
                || watcher.running.swap(true, Ordering::SeqCst)
            {
                return;
            }
        }
    });
}

/// One refresh, on the calling thread: rebuild the documents instance, discover
/// and read, replace the snapshot, announce a changed snapshot, feed the index,
/// and bring the watch in line with the sources.
pub fn run_refresh<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> RefreshOutcome {
    let (Some(collection), Some(fs)) =
        (app.try_project_store::<DocumentsCollection>(), crate::fs::project_fs_state(app))
    else {
        return RefreshOutcome { changed: None, stale: true };
    };
    if collection.is_open() && collection.snapshot() == Err(DocumentsError::StoreUnavailable) {
        retry_store(app);
    }
    // DCL-FR-DKXQ: the type sources are read from the active worktree for every
    // refresh, so a worktree change (DCL-FR-OWQA) and a changed assignment
    // (DCL-FR-RMVT) both show in the next snapshot.
    let read_typed = || {
        app.open_project_state()
            .and_then(|p| p.require_root().ok())
            .map(|root| worktree_type_sources(&root))
            .unwrap_or_else(TypeSources::none)
    };
    let outcome = collection.refresh_with(&fs, app, &read_typed, &|snapshot| {
        // DCL-FR-PTRP: emitted inside the refresh gate, so the events reach the
        // frontend in the order the snapshots arose.
        if let Err(error) = app.emit_project(DOCUMENTS_CHANGED, snapshot) {
            app.log(
                LogLevel::Warn,
                "documents changed event could not be sent",
                crate::log_fields! { "reason" => error.to_string() },
            );
        }
        // BMI-FR-MWNQ: an added, changed, or removed document reaches the
        // `documents` index through one coalesced pass.
        bm25_index::request_pass(app, PassScope::DOCUMENTS);
    });
    if !outcome.stale {
        rearm_watch(app, &collection);
    }
    outcome
}

/// DCL-FR-ZYQC, DCL-FR-NUGE: watch the sources. The watch is replaced only
/// when the set of targets changed, when it is not armed, or when the degraded
/// timer asked for a new arm, so a refresh that a watched change caused does
/// not tear down the watch that reported it.
///
/// DCL-FR-ZZWW: an arm that installed a watch asks for one more refresh, which
/// sees every change that occurred while the paths were registered. That
/// refresh finds the watch in place and arms nothing, so it asks for no other.
/// It runs one debounce after the arm: an operating system watch can need a
/// moment after its registration before it reports changes (FSEvents restarts
/// its stream), and a change in that moment is also caught.
fn rearm_watch<R: tauri::Runtime>(app: &tauri::AppHandle<R>, collection: &DocumentsCollection) {
    let Some(watcher) = app.try_project_store::<DocumentsWatcher>() else {
        return;
    };
    let Ok(snapshot) = collection.snapshot() else {
        watcher.stop();
        return;
    };
    let targets = watch_targets(&snapshot.sources);
    let folders = collection.walked_folders();
    let forced = watcher.take_rearm_request();
    let handle = app.clone();
    let arm = watcher.watch_unless_in_place(targets, forced, app, move |report| {
        on_watch_report(&handle, report)
    });
    let Some(outcome) = arm else {
        // DCL-FR-UHWJ: the folders this refresh found new get a watch of their
        // own where the platform does not add one. DCL-FR-NUGE: an unavailable
        // source whose parents appeared is watched nearer to its path. In both
        // cases one refresh catches what changed before the registration
        // (DCL-FR-ZZWW); it finds nothing new to register, so it asks for no
        // other.
        let registered = watcher.register_new_folders(&folders, app).is_some();
        if watcher.move_fallbacks_nearer() || registered {
            request_catch_up_refresh(app);
        }
        ensure_degraded_timer(app);
        return;
    };
    watcher.set_covered_folders(folders);
    // DCL-FR-XHSJ: a close that landed while this refresh ran must not leave a
    // watch behind.
    if !collection.is_open() {
        watcher.stop();
        return;
    }
    if outcome.armed {
        request_catch_up_refresh(app);
    }
    ensure_degraded_timer(app);
}

/// DCL-FR-ZZWW: ask for a refresh one debounce from now, in the background.
/// A close in between makes it a refresh that commits nothing.
fn request_catch_up_refresh<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Some(watcher) = app.try_project_store::<DocumentsWatcher>() else {
        return;
    };
    watcher.delayed.fetch_add(1, Ordering::SeqCst);
    let app = app.clone();
    crate::project_scope::context::thread_spawn(move || {
        std::thread::sleep(super::watcher::DEBOUNCE);
        let open = app.try_project_store::<DocumentsCollection>().is_some_and(|c| c.is_open());
        if open {
            request_refresh(&app);
        }
        if let Some(watcher) = app.try_project_store::<DocumentsWatcher>() {
            watcher.delayed.fetch_sub(1, Ordering::SeqCst);
        }
    });
}

/// DCL-FR-ZYQC, DCL-FR-HWLW: a report of the watch costs one refresh. An error
/// report also makes the watch degraded, because changes may be lost.
pub(super) fn on_watch_report<R: tauri::Runtime>(app: &tauri::AppHandle<R>, report: WatchReport) {
    // DCL-FR-XHSJ: a report that arrives after the close changes nothing.
    if !app.try_project_store::<DocumentsCollection>().is_some_and(|c| c.is_open()) {
        return;
    }
    if let WatchReport::Failed(cause) = report {
        app.log(
            LogLevel::Warn,
            "documents watch reported an error",
            crate::log_fields! { "cause" => cause },
        );
        if let Some(watcher) = app.try_project_store::<DocumentsWatcher>() {
            watcher.note_degraded(app);
        }
        ensure_degraded_timer(app);
    }
    request_refresh(app);
}

/// DCL-FR-WABP: while the watch is degraded, run a refresh every interval, and
/// arm the watch again in it, so a watch that registers every path ends the
/// degraded state. One timer thread runs at most. It ends when the watch is no
/// longer degraded, and at once on a stop.
pub fn ensure_degraded_timer<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Some(watcher) = app.try_project_store::<DocumentsWatcher>() else {
        return;
    };
    if !watcher.is_degraded() || watcher.timer_running.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    crate::project_scope::context::thread_spawn(move || {
        let Some(watcher) = app.try_project_store::<DocumentsWatcher>() else {
            return;
        };
        loop {
            let epoch = watcher.timer_epoch();
            if watcher.is_degraded() && watcher.wait_interval(epoch) && watcher.is_degraded() {
                watcher.request_rearm();
                request_refresh(&app);
                continue;
            }
            watcher.timer_running.store(false, Ordering::SeqCst);
            // The watch became degraded again after the check above, and no
            // other timer started for it.
            if !watcher.is_degraded() || watcher.timer_running.swap(true, Ordering::SeqCst) {
                return;
            }
        }
    });
}

/// DCL-FR-LRUP: add `requested`, persist the list, run a refresh, and answer with
/// the snapshot. The documents instance is rebuilt by the refresh, so its reach
/// equals the stored sources when this returns.
pub fn add_sources<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    requested: &[StoredSource],
) -> Result<DocumentsSnapshot, DocumentsError> {
    let started = std::time::Instant::now();
    let collection =
        app.try_project_store::<DocumentsCollection>().ok_or(DocumentsError::NoProjectOpen)?;
    let persist = persister(app);
    let added = collection
        .add_sources(requested, &*persist)
        .inspect_err(|error| log_refused(app, "add document sources", *error))?;
    run_refresh(app);
    let snapshot = collection.snapshot()?;
    app.log(
        LogLevel::Info,
        "document sources added",
        crate::log_fields! {
            "files" => added.iter().filter(|s| s.kind == SourceKind::File).count(),
            "folders" => added.iter().filter(|s| s.kind == SourceKind::Folder).count(),
            "documents" => snapshot.documents.len(),
            "duration_ms" => started.elapsed().as_millis() as u64,
        },
    );
    Ok(snapshot)
}

/// DCL-FR-ATNL, DCL-FR-LRUP: remove one source and refresh before answering. The
/// file or folder the source named is not touched.
pub fn remove_source<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    path: &str,
) -> Result<DocumentsSnapshot, DocumentsError> {
    let started = std::time::Instant::now();
    let collection =
        app.try_project_store::<DocumentsCollection>().ok_or(DocumentsError::NoProjectOpen)?;
    let persist = persister(app);
    let removed = collection
        .remove_source(path, &*persist)
        .inspect_err(|error| log_refused(app, "remove document source", *error))?;
    let type_cleared = clear_type_source(app, path);
    run_refresh(app);
    let snapshot = collection.snapshot()?;
    app.log(
        LogLevel::Info,
        "document source removed",
        crate::log_fields! {
            "removed" => removed.is_some(),
            "type_cleared" => type_cleared,
            "source_kind" => removed.as_ref().map(|s| s.kind.as_str()).unwrap_or("none"),
            "documents" => snapshot.documents.len(),
            "duration_ms" => started.elapsed().as_millis() as u64,
        },
    );
    Ok(snapshot)
}

/// DCL-FR-ATNL: clear the `doc` assignment at `path`, when `path` is below the
/// active worktree and carries one. Returns whether an assignment was cleared.
///
/// The write is the attribution write of ASC-FR-24 and touches only
/// `.synthesis/library.toml`. The project watcher sees that write as a change of
/// the attribution file, so the tree, the indexes, and this collection follow it
/// as they follow any other change of that file (DCL-FR-RMVT).
fn clear_type_source<R: tauri::Runtime>(app: &tauri::AppHandle<R>, path: &str) -> bool {
    let Some(root) = app.open_project_state().and_then(|p| p.require_root().ok()) else {
        return false;
    };
    match super::typed::clear_type_assignment(&root, path) {
        Ok(cleared) => cleared,
        Err(_) => {
            // DCL-FR-TAGV: the error can name the path, so the record says only
            // that the write failed.
            app.log(LogLevel::Error, "document type could not be cleared", crate::log_fields! {});
            false
        }
    }
}

/// DCL-FR-VXXI: turn what the picker returned into sources and add them.
///
/// `picked` is `None` when the user cancelled. A cancel adds nothing and is not
/// an error. With the `files` mode a selected file of an unsupported type is
/// ignored and counted (DCL-FR-FGGU); with `folder` the one folder is a source.
pub fn add_picked_sources<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    mode: PickMode,
    picked: Option<Vec<PathBuf>>,
) -> Result<PickDocumentSourcesResult, DocumentsError> {
    let collection =
        app.try_project_store::<DocumentsCollection>().ok_or(DocumentsError::NoProjectOpen)?;
    let Some(paths) = picked else {
        app.log(
            LogLevel::Info,
            "document source selection cancelled",
            crate::log_fields! { "mode" => mode_name(mode) },
        );
        return Ok(PickDocumentSourcesResult {
            cancelled: true,
            ignored_count: 0,
            snapshot: collection.snapshot()?,
        });
    };
    let (sources, ignored_count) = sources_from_picked(mode, &paths);
    if ignored_count > 0 {
        app.log(
            LogLevel::Info,
            "unsupported files were ignored",
            crate::log_fields! { "ignored" => ignored_count },
        );
    }
    let snapshot = add_sources(app, &sources)?;
    Ok(PickDocumentSourcesResult { cancelled: false, ignored_count, snapshot })
}

/// DCL-FR-VXXI, DCL-FR-FGGU: the sources a picker result stands for, and how
/// many selected files were ignored for their type. A path is taken as the
/// picker gave it and is not touched on disk here.
pub fn sources_from_picked(mode: PickMode, paths: &[PathBuf]) -> (Vec<StoredSource>, usize) {
    let mut sources = Vec::new();
    let mut ignored = 0usize;
    for path in paths {
        let text = path.to_string_lossy().into_owned();
        match mode {
            PickMode::Folder => sources.push(StoredSource { kind: SourceKind::Folder, path: text }),
            PickMode::Files => {
                let name =
                    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if format_of(&name).is_some() {
                    sources.push(StoredSource { kind: SourceKind::File, path: text });
                } else {
                    ignored += 1;
                }
            }
        }
    }
    (sources, ignored)
}

fn mode_name(mode: PickMode) -> &'static str {
    match mode {
        PickMode::Files => "files",
        PickMode::Folder => "folder",
    }
}

/// The write of the source list into the per-project slot of the user-global
/// store (GSS-FR-CDYK). It stores paths and nothing else (DCL-FR-VEVZ).
///
/// DCL-FR-VWSG: the key is the one the change began for, which the collection
/// passes in, so a project switch during the write cannot move the list into
/// another project's slot.
fn persister<'a, R: tauri::Runtime>(app: &'a tauri::AppHandle<R>) -> Box<Persist<'a>> {
    Box::new(move |key: &str, list: &[StoredSource]| {
        let store =
            app.try_state::<GlobalSettingsStore>().ok_or("the settings store is not available")?;
        store.save_document_sources(key, list.to_vec())
    })
}

/// DCL-FR-MSHW: try the read of the stored sources again when the collection
/// opened without them. Returns whether the store is readable now. It is the
/// first step of every refresh, and a command that met `store_unavailable` calls
/// it before it answers.
pub fn retry_store<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    let Some(collection) = app.try_project_store::<DocumentsCollection>() else {
        return false;
    };
    let Some(store) = app.try_state::<GlobalSettingsStore>() else {
        return false;
    };
    let recovered = collection.retry_store(&|key| store.load_document_sources(key).map_err(|_| ()));
    if recovered {
        app.log(LogLevel::Info, "document sources are readable again", crate::log_fields! {});
    }
    recovered
}

/// DCL-FR-UPFP: a refused command is a `WARN` record that names the command and
/// the typed error and nothing the user selected.
pub fn log_refused<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    command: &str,
    error: DocumentsError,
) {
    app.log(
        LogLevel::Warn,
        "documents command refused",
        crate::log_fields! { "command" => command, "error" => error.code() },
    );
}
