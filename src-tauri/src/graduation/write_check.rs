//! The main branch write check of a graduation start (`GRD-graduation.md`
//! GRD-FR-WJLO, GRD-FR-MOWZ).
//!
//! A start, a restart, and a direct start run the check of `GTC-git.md`
//! GTC-FR-JWOL before they enqueue anything. The check covers the one branch
//! that the run commits to: the branch of its stream, or the pinned branch of a
//! direct run. The branch of the active worktree is not checked, because the
//! draft of the run is stored on the `synthesis` branch. The later commits of
//! the run, and the apply of a merge run, run no check (GRD-FR-MOWZ): the
//! author decided at the start.

use super::*;
use crate::git::write_guard::commands::{prime_branch_guard, require_branch_write};
use crate::project::OpenProject as _;

/// The checkout that the guard of a direct run is read from: the open project,
/// or the pinned worktree when no project is open.
fn direct_checkout<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    worktree_path: &str,
) -> std::path::PathBuf {
    app.open_project_state()
        .and_then(|state| state.require_root().ok())
        .map(|root| root.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from(worktree_path))
}

/// GRD-FR-WJLO: check the stream branch that a run on `stream` commits to.
pub(super) fn require_stream_write<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream: &crate::streams::WorkStream,
    operation: &str,
) -> Result<(), String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    require_branch_write(app, &stream.worktree(), Some(&stream.branch), operation)
}

/// GRD-FR-WJLO: check the branch that a direct run is pinned to.
pub(super) fn require_direct_write<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    target: &DirectTarget,
    operation: &str,
) -> Result<(), String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    let at = direct_checkout(app, &target.worktree_path);
    require_branch_write(app, &at, Some(&target.branch), operation)
}

/// GRD-FR-WJLO: read the guard that [`require_direct_write`] checks, before a
/// start takes the write lock of the graduation state. A read can reach GitHub,
/// and a slow read must hold no other graduation command. The check under the
/// lock then answers from the session memory. It refuses nothing.
pub(super) fn prime_direct_write<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    worktree_path: &str,
    branch: &str,
) where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    prime_branch_guard(app, &direct_checkout(app, worktree_path), Some(branch));
}

/// GRD-FR-WJLO: read the guard that a restart of the run `run_id` checks,
/// before the write lock. `stream_id` is the stream the restart names. The
/// restart reads the run again under the lock.
pub(super) fn prime_restart_write<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    stream_id: &str,
) where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    let Ok(run) = runs::load_run(app, run_id) else {
        return;
    };
    // OCR-FR-SAVO, GRD-FR-UPGC: these runs restart on their own stream.
    if run.is_change_run() || run.sent_back_from_run_id.is_some() {
        change_runs::prime_stream_write(app, &run.stream_id);
    } else if let Some(target) = run.direct_target.as_ref() {
        prime_direct_write(app, &target.worktree_path, &target.branch);
    } else {
        change_runs::prime_stream_write(app, stream_id);
    }
}
