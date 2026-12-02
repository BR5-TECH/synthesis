//! How far each branch stands behind the remote default branch
//! (`WTC-worktree-context.md` WTC-FR-NXPF, WTC-FR-BURL).
//!
//! Every count reads local refs alone, as the last fetch left them. No
//! network request is made here.

use git2::{BranchType, Oid, Repository};
use serde::{Deserialize, Serialize};

use super::{BranchEntry, WorktreeEntry, BRANCH_KIND_LOCAL};

/// WTC-FR-NXPF: the commits the remote default branch holds that a branch lacks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DefaultBranchGap {
    /// The default branch, for example `main`.
    pub default_branch: String,
    /// Its remote-tracking ref, for example `origin/main`.
    pub default_ref: String,
    /// Commits `default_ref` holds that the branch lacks.
    pub behind: u32,
}

/// WTC-FR-BURL: the default branch, its remote-tracking ref, and the tip of
/// that ref.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultRef {
    pub branch: String,
    /// The short name of the remote-tracking ref, for example `origin/main`.
    pub reference: String,
    pub tip: Oid,
}

/// WTC-FR-BURL: resolve the default branch as `CHC-changes.md` CHC-FR-13
/// does, and its ref on the primary remote. `None` while that ref is absent.
pub fn resolve_default_ref(repo: &Repository) -> Option<DefaultRef> {
    let remote = crate::changes::primary_remote_name(repo)?;
    let branch = crate::changes::default_branch(repo).ok()?;
    let reference = format!("{remote}/{branch}");
    let tip = repo
        .find_branch(&reference, BranchType::Remote)
        .ok()
        .and_then(|found| found.get().peel_to_commit().ok())
        .map(|commit| commit.id())?;
    Some(DefaultRef { branch, reference, tip })
}

/// WTC-FR-NXPF: the gap of the local branch `branch` against `default`, or
/// `None` for the default branch itself and for a branch that cannot be read.
pub fn gap_for(repo: &Repository, default: &DefaultRef, branch: &str) -> Option<DefaultBranchGap> {
    if branch == default.branch {
        return None;
    }
    let local = repo
        .find_branch(branch, BranchType::Local)
        .ok()
        .and_then(|found| found.get().peel_to_commit().ok())
        .map(|commit| commit.id())?;
    let (_, behind) = repo.graph_ahead_behind(local, default.tip).ok()?;
    Some(DefaultBranchGap {
        default_branch: default.branch.clone(),
        default_ref: default.reference.clone(),
        behind: u32::try_from(behind).unwrap_or(u32::MAX),
    })
}

/// WTC-FR-NXPF / WTC-FR-BURL: fill the gap of every worktree that holds a
/// named branch and of every local branch entry. A detached worktree and a
/// remote branch entry carry none.
pub fn decorate_gaps(
    repo: &Repository,
    worktrees: &mut [WorktreeEntry],
    branches: &mut [BranchEntry],
) {
    let Some(default) = resolve_default_ref(repo) else {
        return;
    };
    for entry in worktrees.iter_mut() {
        entry.default_gap = entry.branch.as_deref().and_then(|name| gap_for(repo, &default, name));
    }
    for entry in branches.iter_mut().filter(|entry| entry.kind == BRANCH_KIND_LOCAL) {
        entry.default_gap = gap_for(repo, &default, &entry.name);
    }
}

/// WTC-FR-BURL: a work stream's working copy carries no gap.
pub fn clear_stream_gaps(worktrees: &mut [WorktreeEntry]) {
    for entry in worktrees.iter_mut().filter(|entry| entry.stream.is_some()) {
        entry.default_gap = None;
    }
}

/// WTC-FR-07 / WTC-FR-BURL: the active entry with its gap, and with no gap
/// when it is a work stream's working copy.
pub fn active_entry_decorated<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &std::path::Path,
) -> Result<WorktreeEntry, String> {
    let mut entry = super::active_entry_for(root)?;
    crate::streams::decorate_worktrees(app, std::slice::from_mut(&mut entry));
    clear_stream_gaps(std::slice::from_mut(&mut entry));
    Ok(entry)
}

/// WTC-FR-QKZD / WTC-FR-BURL: mark the work streams of a listing, and take the
/// gap from their working copies.
pub fn decorate_context<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    context: &mut super::WorktreeContext,
) {
    crate::streams::decorate_worktrees(app, &mut context.worktrees);
    clear_stream_gaps(&mut context.worktrees);
}
