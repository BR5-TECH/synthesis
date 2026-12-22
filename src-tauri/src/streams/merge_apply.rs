//! What stands in the way of the apply of a pull run, and the checks that
//! apply shares (`GRB-graduation-rebase.md`, `GRD-graduation.md` GRD-FR-AQNW).
//!
//! A pull run reconciles in a worktree of its own. Nothing of that work reaches
//! the local branch until a review has let it through, and then only through
//! `pull_apply.rs`, after the pinned tip is verified again. Every refusal writes
//! nothing to either branch and nothing to either working copy.

use super::commands::project_root;
use super::*;
use crate::graduation::GraduationMergeData;

/// What stood in the way of an apply, each one leaving every tree as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeApplyFailure {
    /// Either pinned tip is not the tip of its branch any more.
    BranchMoved,
    /// A conflict marker still stands in these unresolved paths.
    MarkersRemaining(Vec<String>),
    /// An update or another merge check holds the repository update guard.
    GuardHeld(String),
    /// A side holds uncommitted work. The typed refusal, with its paths, is the
    /// text.
    DirtySide(String),
    /// Git could not write the result. The typed text of the failure.
    Failed(String),
    /// GRD-FR-PRBZ: the replay of a pull run's rebase does not hold the result
    /// tree at these paths.
    Unsettled(Vec<String>),
    /// GRD-FR-PAPX: the worktree of a pull run no longer holds its branch.
    TargetChanged,
}

/// What an apply wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeApplied {
    /// Project-relative paths the result changes against the base tip.
    pub merged_paths: Vec<String>,
    /// The new tip of the local branch.
    pub commit: Option<String>,
}

/// Whether either pinned tip of a pull run has left its branch.
///
/// A branch that cannot be read is a branch that moved: nothing can be applied
/// to it. Read-only and writes nothing.
pub fn merge_tips_moved<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    data: &GraduationMergeData,
) -> bool {
    let Ok(root) = project_root(app) else {
        return true;
    };
    let Ok(main) = git::primary_repo(&root) else {
        return true;
    };
    tips_moved(&main, data)
}

pub(super) fn tips_moved(main: &git2::Repository, data: &GraduationMergeData) -> bool {
    let pinned = |revision: &str| git2::Oid::from_str(revision).ok();
    let (Some(base), Some(stream)) = (pinned(&data.base_tip), pinned(&data.stream_tip)) else {
        return true;
    };
    let now_base = merge::branch_tip(main, &data.base_branch);
    // GRD-FR-XHSE: a pull run pins its local branch alone. A later fetch moves
    // the upstream, and the snapshot keeps the pinned upstream tip reachable.
    if data.pull.is_some() {
        return now_base != Ok(base);
    }
    let now_stream = merge::branch_tip(main, &data.stream_branch);
    !(now_base == Ok(base) && now_stream == Ok(stream))
}

/// The paths of `paths` that hold a conflict marker in `tree`.
pub(super) fn markers_in(
    main: &git2::Repository,
    tree: git2::Oid,
    paths: &[String],
) -> Vec<String> {
    let Ok(tree) = main.find_tree(tree) else {
        return Vec::new();
    };
    let mut left: Vec<String> = Vec::new();
    for path in paths {
        let Ok(entry) = tree.get_path(std::path::Path::new(path)) else {
            continue;
        };
        let Ok(blob) = main.find_blob(entry.id()) else {
            continue;
        };
        if semantic::holds_marker(blob.content()) {
            left.push(path.clone());
        }
    }
    left.sort();
    left.dedup();
    left
}
