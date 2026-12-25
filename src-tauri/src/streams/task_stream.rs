//! WKS-FR-QJUL, WKS-FR-DVLB, WKS-FR-ZKRD: the stream of one task of the Factory. It starts
//! from the newest head of the base branch: work that merged on GitHub is on the
//! upstream before the author pulls it.

use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use tauri::Manager;

use super::commands::{create_stream, project_root};
use super::WorkStream;
use crate::git::{self as gtc, Upstream};
use crate::log_fields;
use crate::logging::{self, Domain};
use crate::project::OpenProject;
use crate::project_scope::ProjectStores;

/// WKS-FR-DVLB: the base branch and its upstream each hold work that the other
/// does not.
pub const ERR_BASE_DIVERGED: &str = "base_diverged";

/// WKS-FR-ZKRD: how long a refresh waits for the remote. The start of a task
/// waits for it, so a remote that never answers must not hold the start.
const FETCH_BOUND: Duration = Duration::from_secs(30);

/// WKS-FR-QJUL, WKS-FR-DVLB: create the task stream `name` from the branch of
/// the active worktree.
pub fn create_task_stream<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    name: String,
) -> Result<WorkStream, String> {
    let root = project_root(app)?;
    match newest_base(&root)? {
        Some((branch, revision)) => {
            create_stream(app.clone(), name, Some(branch), Some(true), Some(revision))
        }
        None => create_stream(app.clone(), name, None, Some(true), None),
    }
}

/// WKS-FR-ZKRD: bring the remote-tracking refs up to the remote. A branch that
/// tracks no remote needs no fetch. A failure is logged and changes nothing.
pub fn refresh_task_base<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Ok(root) = project_root(app) else { return };
    if upstream(&root).is_none() {
        return;
    }
    let (report, answered) = mpsc::channel::<()>();
    let handle = app.clone();
    crate::project_scope::context::thread_spawn(move || {
        fetch(&handle, &root);
        let _ = report.send(());
    });
    let (message, reason) = match answered.recv_timeout(FETCH_BOUND) {
        Ok(()) => return,
        Err(RecvTimeoutError::Timeout) => ("task stream base not fetched in time", "timeout"),
        // The thread ended with no report. That is a fault of the application,
        // and no slow remote.
        Err(RecvTimeoutError::Disconnected) => ("task stream base fetch broke off", "broke_off"),
    };
    logging::log_warn(
        app,
        &logging::BUFFER,
        &[Domain::Backend, Domain::Remote],
        message,
        log_fields! { "reason" => reason, "bound_seconds" => FETCH_BOUND.as_secs() },
    );
}

/// The fetch, which logs its own outcome.
fn fetch<R: tauri::Runtime>(app: &tauri::AppHandle<R>, root: &Path) {
    let store = app.state::<crate::global_settings::GlobalSettingsStore>();
    let tokens = app.state::<crate::github_tokens::GithubTokens>();
    let registry = app.project_store::<crate::progress::ProgressRegistry>();
    let key = app.open_project_state_or_default().slot_key();
    let _ = crate::worktree::refresh_and_announce(app, root, || {
        gtc::fetch_remote_branches(app, &logging::BUFFER, &registry, root, &store, &tokens, &key)
    });
}

fn upstream(root: &Path) -> Option<(git2::Repository, Upstream)> {
    let repo = crate::changes::open_repo(root).ok()?;
    let up = gtc::resolve_upstream(&repo).ok()?;
    Some((repo, up))
}

/// The branch and the upstream head, where the upstream holds commits that the
/// local branch does not.
fn newest_base(root: &Path) -> Result<Option<(String, String)>, String> {
    let Some((repo, up)) = upstream(root) else { return Ok(None) };
    let (ahead, behind) =
        repo.graph_ahead_behind(up.local, up.remote).map_err(|e| e.message().to_string())?;
    match (ahead, behind) {
        (_, 0) => Ok(None),
        (0, _) => Ok(Some((up.branch, up.remote.to_string()))),
        _ => Err(ERR_BASE_DIVERGED.to_string()),
    }
}
