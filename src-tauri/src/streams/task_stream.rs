//! WKS-FR-QJUL, WKS-FR-ZKRD: the stream of one task of the Factory. It starts
//! from the newest head of the base branch: work that merged on GitHub is on the
//! upstream before the author pulls it.

use std::path::Path;

use tauri::Manager;

use super::commands::{create_stream, project_root};
use super::WorkStream;
use crate::git::{self as gtc, Upstream};
use crate::log_fields;
use crate::logging::{self, Domain};
use crate::project_scope::ProjectStores;

/// Create the task stream `name` from the branch of the active worktree.
pub fn create_task_stream<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    name: String,
) -> Result<WorkStream, String> {
    let root = project_root(app)?;
    if let Err(error) = fetch(app, &root) {
        // WKS-FR-ZKRD: the stream starts from what the repository holds.
        logging::log_warn(
            app,
            &logging::BUFFER,
            &[Domain::Backend],
            "task stream base not fetched",
            log_fields! { "error" => super::pull_reconcile::error_code(&error) },
        );
    }
    match newest_base(&root) {
        Some((branch, revision)) => {
            create_stream(app.clone(), name, Some(branch), Some(true), Some(revision))
        }
        None => create_stream(app.clone(), name, None, Some(true), None),
    }
}

/// Bring the remote-tracking refs up to the remote. A branch that tracks no
/// remote needs no fetch.
fn fetch<R: tauri::Runtime>(app: &tauri::AppHandle<R>, root: &Path) -> Result<(), String> {
    if upstream(root).is_none() {
        return Ok(());
    }
    let store = app.state::<crate::global_settings::GlobalSettingsStore>();
    let tokens = app.state::<crate::github_tokens::GithubTokens>();
    let registry = app.project_store::<crate::progress::ProgressRegistry>();
    let key = app.state::<crate::project::ProjectState>().slot_key();
    crate::worktree::refresh_and_announce(app, root, || {
        gtc::fetch_remote_branches(app, &logging::BUFFER, &registry, root, &store, &tokens, &key)
    })
    .map(|_| ())
}

fn upstream(root: &Path) -> Option<(git2::Repository, Upstream)> {
    let repo = crate::changes::open_repo(root).ok()?;
    let up = gtc::resolve_upstream(&repo).ok()?;
    Some((repo, up))
}

/// The branch and the upstream head, where the upstream holds commits that the
/// local branch does not.
fn newest_base(root: &Path) -> Option<(String, String)> {
    let (repo, up) = upstream(root)?;
    let (_, behind) = repo.graph_ahead_behind(up.local, up.remote).ok()?;
    (behind > 0).then(|| (up.branch, up.remote.to_string()))
}
