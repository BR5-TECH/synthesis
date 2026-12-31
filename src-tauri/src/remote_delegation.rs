//! Work for remote agents (`RDG-remote-delegation.md`): what is sent, the
//! approval of the author, the three ways to wait, the background jobs, and the
//! returned files. The addresses and agents belong to `crate::remote_agents`,
//! and the tool of a turn to `crate::agent_conversations`.

pub mod client;
pub mod commands;
pub mod draft;
pub mod files;
pub mod jobs;
pub mod report;
pub mod view;
mod worker;

#[cfg(test)]
mod tests;

pub use jobs::{discussion_removed, RemoteJobs, TaskRef, Timing, WaitMode};

use std::sync::Arc;

use tauri::{AppHandle, Runtime};

use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores;

/// RDG-FR-XCOV: take up the remote tasks of the project that opens. A change of
/// the worktree keeps the jobs, because the store stays the same.
pub fn on_content_root_mounted<R: Runtime>(app: &AppHandle<R>) {
    let Some(jobs) = app.try_project_store::<RemoteJobs>() else { return };
    let store = app.open_project_state().and_then(|p| p.require_store().ok());
    let Some(store) = store else { return };
    if jobs.store_path().as_deref() == Some(store.path()) {
        return;
    }
    jobs.resume(store, Arc::new(report::AppHost::new(app)));
}

/// The project closes. No task is cancelled.
pub fn on_project_closed<R: Runtime>(app: &AppHandle<R>) {
    if let Some(jobs) = app.try_project_store::<RemoteJobs>() {
        jobs.close();
    }
}
