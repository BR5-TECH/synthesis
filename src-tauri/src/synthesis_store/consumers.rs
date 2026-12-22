//! The modules that keep a root, mounted again when the storage root moves.
//!
//! A module that took a `RootFs` while the mount ran holds the storage root
//! that the project had then. The mount sets the store root later, on its own
//! thread, so those modules must take the root again (SBM-FR-DPJE). Else the
//! indexes read the content root, which holds no draft and no note after a
//! migration. The library index, the attribution baseline, the MCP servers, and
//! the Documents collection read files that moved, so they take the root again
//! too.

use crate::project::ProjectState;
use crate::project_scope::events::EmitToProject;
use crate::project_scope::ProjectStores as _;

/// Mount again each consumer of the root, with the root that the project holds
/// now, and tell the panels to read again. Never fails: a consumer that the
/// application does not hold is skipped.
pub fn remount<R: tauri::Runtime>(app: &tauri::AppHandle<R>, project: &ProjectState) {
    let Ok(rooted) = project.require_root() else {
        return;
    };
    if let Some(watcher) = app.try_project_store::<crate::watcher::ProjectWatcher>() {
        crate::watcher::start_watching(app, &watcher, &rooted);
    }
    crate::project::remount_drafts_watcher(app, project);
    if let Some(indexer) = app.try_project_store::<crate::bm25_index::Bm25Indexer>() {
        indexer.mount(&rooted);
    }
    crate::embeddings::on_content_root_mounted(app);
    crate::bm25_index::request_pass(app, crate::bm25_index::PassScope::ALL);
    remount_library(app, &rooted);
    remount_mcp(app);
    // DCL-FR-RMVT: the type sources of the `doc` assignments moved with
    // `library.toml`, so the collection reads them again.
    crate::documents::request_refresh(app);
    let _ = app.emit_project(crate::drafts::DRAFTS_CHANGED, ());
    let _ = app.emit_project(crate::agents::AGENTS_CHANGED, ());
    crate::dashboard::note_active_drafts_changed(app);
}

/// The library index and the attribution baseline belong to the storage root:
/// `library.toml` is in it. Both are dropped and built again, and the tree
/// panels read again.
fn remount_library<R: tauri::Runtime>(app: &tauri::AppHandle<R>, rooted: &crate::fs::RootFs) {
    if let Some(candidates) = app.try_project_store::<crate::scanning::CandidateStore>() {
        candidates.clear();
    }
    if let Some(baseline) = app.try_project_store::<crate::scanning::AttributionBaseline>() {
        baseline.clear();
        baseline.record_from_disk(rooted);
    }
    crate::library::build_index_in_background(app, rooted.clone());
    let _ = app.emit_project(
        crate::watcher::PROJECT_TREE_CHANGED,
        crate::scanning::TreeChangedPayload {
            change_count: 1,
            removed_paths: Vec::new(),
            // The root stands for every folder, as for an attribution change.
            changed_folders: vec![String::new()],
        },
    );
}

/// The team records of the MCP servers are in `project.toml` of the storage
/// root, so the servers are reconciled again. A failure is logged and does not
/// stop the mount.
fn remount_mcp<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Err(error) = crate::mcp::reconcile_now(app, None) {
        crate::logging::log_warn(
            app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "mcp servers not read after the store mount",
            crate::log_fields! { "error" => crate::mcp::operations::error_code(&error) },
        );
    }
}
