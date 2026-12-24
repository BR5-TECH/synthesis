//! The update of a worktree's branch from the remote default branch
//! (`GTC-git.md` GTC-FR-QXHP .. GTC-FR-ZRIS).
//!
//! The read and the update both resolve the remote-tracking ref of the default
//! branch from local refs alone. Neither makes a network request.

use crate::project_scope::context::JoinLogged;
use git2::{Oid, Repository};
use serde::{Deserialize, Serialize};

use super::{PullReconcileOutcome, PullStrategy, Upstream, ERR_NO_BRANCH_CHECKED_OUT};
use crate::streams::StreamUpdateCommit;

/// GTC-FR-AKAP: the path names no worktree of the repository.
pub const ERR_UNKNOWN_WORKTREE: &str = "unknown_worktree";
/// GTC-FR-AKAP: the worktree's directory is gone.
pub const ERR_WORKTREE_MISSING: &str = "worktree_missing";
/// GTC-FR-AKAP: the worktree holds the default branch itself.
pub const ERR_BRANCH_IS_DEFAULT: &str = "branch_is_default";
/// GTC-FR-AKAP: the remote-tracking ref of the default branch is absent.
pub const ERR_DEFAULT_REF_MISSING: &str = "default_ref_missing";
/// GTC-FR-OEXU: a rebase would rewrite a commit the upstream holds.
pub const ERR_REBASE_REWRITES_PUBLISHED: &str = "rebase_rewrites_published";
/// GTC-FR-ZRIS: the progress label of an update.
pub(crate) const UPDATE_LABEL: &str = "Updating";

/// GTC-FR-QXHP: what an update from the default branch brings into one branch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultBranchUpdate {
    pub worktree_path: String,
    pub branch: String,
    pub default_branch: String,
    pub default_ref: String,
    pub local_tip: String,
    pub default_tip: String,
    pub ahead: u32,
    pub behind: u32,
    /// GTC-FR-SOWR: the first fifty commits the branch lacks, newest first.
    pub missing_commits: Vec<StreamUpdateCommit>,
    pub has_upstream: bool,
    /// GTC-FR-LLEC.
    pub rebase_allowed: bool,
}

/// GTC-FR-AKAP: the branch `repo` has out against the remote-tracking ref of
/// the default branch, in the shape a reconcile takes. The ref takes the
/// place of the upstream.
pub fn resolve_default_upstream(repo: &Repository) -> Result<Upstream, String> {
    let branch =
        super::push::current_branch(repo).ok_or_else(|| ERR_NO_BRANCH_CHECKED_OUT.to_string())?;
    let default = crate::worktree::resolve_default_ref(repo)
        .ok_or_else(|| ERR_DEFAULT_REF_MISSING.to_string())?;
    if branch == default.branch {
        return Err(ERR_BRANCH_IS_DEFAULT.to_string());
    }
    let local = repo
        .find_branch(&branch, git2::BranchType::Local)
        .ok()
        .and_then(|found| found.get().peel_to_commit().ok())
        .map(|commit| commit.id())
        .ok_or_else(|| ERR_NO_BRANCH_CHECKED_OUT.to_string())?;
    Ok(Upstream { branch, upstream: default.reference, local, remote: default.tip })
}

/// GTC-FR-LLEC: false when the branch's upstream holds a commit that the
/// branch holds and the default ref lacks. True for a branch with no upstream.
pub fn rebase_allowed(repo: &Repository, up: &Upstream) -> bool {
    let Ok(tracked) = super::pull::resolve_upstream(repo) else {
        return true;
    };
    let published = tracked.remote;
    match own_commits(repo, up.local, up.remote) {
        Ok(commits) => !commits.iter().any(|&commit| is_reachable(repo, published, commit)),
        // A walk that fails cannot prove the rebase safe.
        Err(_) => false,
    }
}

/// GTC-FR-QXHP: whether the branch tracks a branch on the primary remote.
pub fn has_upstream(repo: &Repository) -> bool {
    super::pull::resolve_upstream(repo).is_ok()
}

/// The commits reachable from `local` and not from `base`.
fn own_commits(repo: &Repository, local: Oid, base: Oid) -> Result<Vec<Oid>, git2::Error> {
    let mut walk = repo.revwalk()?;
    walk.push(local)?;
    walk.hide(base)?;
    walk.collect()
}

fn is_reachable(repo: &Repository, from: Oid, commit: Oid) -> bool {
    from == commit || repo.graph_descendant_of(from, commit).unwrap_or(false)
}

/// GTC-FR-QXHP: read what an update from the default branch would bring into
/// the branch of the worktree at `worktree_path`.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn get_default_branch_update(
    app: crate::runtime::AppHandle,
    worktree_path: String,
) -> Result<DefaultBranchUpdate, String> {
    crate::project_scope::context::spawn_blocking(move || {
        crate::streams::read_default_branch_update(&app, &worktree_path)
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::default_update::get_default_branch_update")
    .map_err(|e| format!("update read failed: {e}"))?
}

/// GTC-FR-USMQ: integrate the remote default branch into the branch of the
/// worktree at `worktree_path`, at the tips the author was shown.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn update_from_default_branch(
    app: crate::runtime::AppHandle,
    worktree_path: String,
    strategy: PullStrategy,
    local_tip: String,
    default_tip: String,
) -> Result<PullReconcileOutcome, String> {
    crate::project_scope::context::spawn_blocking(move || {
        // GTC-FR-EMLM: an update runs no main branch write check.
        let (outcome, is_active) = crate::streams::update_from_default_branch_blocking(
            &app,
            &worktree_path,
            strategy,
            &local_tip,
            &default_tip,
        );
        let landed = outcome.state == super::pull::RECONCILE_MERGED
            || outcome.state == super::pull::RECONCILE_REBASED;
        if landed && is_active {
            super::pull::announce_changes(&app, outcome.updated_paths.len());
        }
        Ok(outcome)
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::default_update::update_from_default_branch")
    .map_err(|e| format!("update failed: {e}"))?
}
