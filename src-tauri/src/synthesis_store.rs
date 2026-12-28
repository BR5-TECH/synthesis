//! The `synthesis` branch store.
//!
//! Drafts, draft history, notes and the committed project configuration live on
//! an orphan Git branch named `synthesis`, used like `gh-pages`. The application
//! reads and writes that branch through one hidden linked worktree that it owns.
//! The author never sees or enters that worktree: it is absent from the
//! worktree selector and from every list of branches that can be checked out.
//!
//! The modules here hold one concern each:
//!
//! - [`repo`] makes and finds the branch and the hidden worktree;
//! - [`status`] holds what the author is told about migration and the push;
//! - [`shares`] chooses what a commit holds, so that an unfinished draft stays
//!   on the machine;
//! - [`sync`] commits and pushes the branch in the background;
//! - [`migration`] moves the existing `.synthesis` content onto the branch;
//! - [`old_copies`] counts what the code branch still tracks of the moved
//!   content, and makes a branch that removes it;
//! - [`mount`] decides, at each project open, which of the above runs.
//!
//! A project that cannot have the branch (outside Git, a bare repository, a
//! repository with no commit) keeps its storage in the content root, exactly as
//! before. [`crate::project::ProjectState::require_synthesis_root`] answers with
//! the content root there, so every module that stores drafts or notes works in
//! both cases.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub mod commands;
pub mod conflicts;
pub mod consumers;
pub mod live_work;
pub mod migration;
pub mod mount;
pub mod old_copies;
pub(crate) mod plan_merge;
pub mod repo;
pub mod shares;
pub mod state;
pub mod status;
pub mod sync;
pub mod watch;

pub use status::{MigrationBlocker, MigrationState, SyncState, SynthesisStatus};

/// The name of the orphan branch that holds the moved storage.
pub const BRANCH: &str = "synthesis";

/// The prefix of every branch the application makes for a stream or a run.
/// The ref `synthesis` cannot coexist with a ref under `synthesis/`, so these
/// names stand under a prefix that does not collide with it.
pub const WORK_PREFIX: &str = "synthesis-work/";

/// The prefix the stream and run branches had before the storage branch existed.
pub const LEGACY_WORK_PREFIX: &str = "synthesis/";

/// The name Git registers the hidden worktree under.
pub const WORKTREE_NAME: &str = "synthesis-store";

/// The folder, under the short data root, that holds the hidden worktrees.
pub const STORE_DIRNAME: &str = "sy";

/// The paths, relative to a project's `.synthesis/` folder, that live on the
/// `synthesis` branch.
pub const MOVED: [&str; 6] =
    ["drafts", "notes", "agents", "project.toml", "library.toml", "plan.flow"];

/// The event the status travels on.
pub const STATUS_CHANGED: &str = "synthesis-status-changed";

/// Whether a branch name is the storage branch, local or remote-tracking.
///
/// `name` is a shorthand such as `synthesis` or `origin/synthesis`. A branch of
/// a stream (`synthesis-work/stream/x`) is not the storage branch.
pub fn is_store_branch_name(name: &str) -> bool {
    name == BRANCH || name.strip_suffix("/synthesis").is_some_and(|remote| !remote.contains('/'))
}

/// Whether a registered worktree is the hidden one, by registration name.
pub fn is_store_worktree_name(name: &str) -> bool {
    name == WORKTREE_NAME
}

/// Whether a worktree directory is the hidden one.
pub fn is_store_worktree_path(path: &Path) -> bool {
    let parent = path.parent();
    parent.and_then(Path::file_name).is_some_and(|name| name == STORE_DIRNAME)
        && parent
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .is_some_and(|name| name == ".synthesis")
}

/// The directory of the hidden worktree for the repository whose primary
/// worktree is `anchor`, under `base` (the short data root).
pub fn store_dir_in(base: &Path, anchor: &Path) -> PathBuf {
    base.join(STORE_DIRNAME).join(anchor_digest(anchor))
}

/// The directory of the hidden worktree, under the short data root.
pub fn store_dir(anchor: &Path) -> Result<PathBuf, String> {
    let base = crate::fs::short_data_dir().map_err(|e| e.to_string())?;
    Ok(store_dir_in(&base, anchor))
}

/// The record that journals a migration of the repository at `anchor`.
pub fn journal_path_in(base: &Path, anchor: &Path) -> PathBuf {
    base.join(STORE_DIRNAME).join(format!("{}.migration.toml", anchor_digest(anchor)))
}

/// Twelve hex digits that name a repository by its primary worktree.
fn anchor_digest(anchor: &Path) -> String {
    let normalized = crate::repository_store::normalize_identity(anchor);
    let digest = Sha256::digest(normalized.as_bytes());
    digest.iter().take(6).map(|byte| format!("{byte:02x}")).collect()
}

/// The folder of a project inside the hidden worktree: the worktree itself for
/// a project at the repository root, a sub-folder for a co-located one.
pub fn store_root_in(store_dir: &Path, offset: &Path) -> PathBuf {
    crate::worktree::content_root_in(store_dir, offset)
}

/// Whether the move of the drafts to the branch is not done (PMV-FR-CQNT).
pub(crate) fn migrates(app: &crate::runtime::AppHandle) -> bool {
    use crate::project_scope::ProjectStores as _;
    let state = app.try_project_store::<state::SynthesisState>();
    state.is_some_and(|state| {
        let phase = state.status().migration.state;
        matches!(phase, status::MigrationPhase::Running | status::MigrationPhase::Blocked)
    })
}

/// PMV-FR-VPTL: commit what waits in the drafts of the open project.
pub(crate) fn flush(app: &crate::runtime::AppHandle) {
    use crate::project_scope::ProjectStores as _;
    if let Some(worker) = app.try_project_store::<state::SynthesisState>().and_then(|s| s.worker())
    {
        worker.flush();
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod routing_tests;
