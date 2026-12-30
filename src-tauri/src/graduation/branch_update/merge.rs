//! The merge of the target into the work of a run, made in the object database
//! (`RBU-run-branch-update.md` RBU-FR-VNTA to RBU-FR-EBOR). It writes no file,
//! no index, and no reference of a branch.

use std::path::Path;

use git2::{Commit, Oid, Repository};

use crate::graduation::commit::{paths_between, run_tree};
use crate::streams::{merge_with_markers, ConflictLabels};

/// RBU-FR-YIZS: the side of a marker that holds the work of the run.
pub(crate) const MARKER_RUN: &str = "the work of this run";
/// RBU-FR-YIZS: the side of a marker that holds the target branch.
pub(crate) const MARKER_TARGET: &str = "the target branch";

const LABELS: ConflictLabels =
    ConflictLabels { ours: MARKER_RUN, theirs: MARKER_TARGET, ancestor: "the common ancestor" };

/// What an update does to the working copy and to the base of the run.
pub(crate) enum MergePlan {
    /// RBU-FR-VNTA: the run already holds the target.
    UpToDate,
    Merge(Merge),
}

pub(crate) struct Merge {
    /// The working copy as it is.
    pub before_tree: Oid,
    /// The working copy that holds the target too.
    pub merged_tree: Oid,
    /// RBU-FR-JQXU: the revision the run is measured from after the merge.
    pub new_base: Oid,
    pub conflicting_paths: Vec<String>,
    /// The paths the merge changes in the working copy.
    pub updated_paths: Vec<String>,
}

/// The merge of `target` into the working copy of a run. `merged_heads` are
/// the target commits that earlier updates merged and no commit records yet.
pub(crate) fn plan(
    worktree: &Path,
    base_commit: &str,
    merged_heads: &[String],
    target: Oid,
) -> Result<MergePlan, String> {
    let repo = Repository::open(worktree).map_err(text)?;
    let head = repo.head().and_then(|head| head.peel_to_commit()).map_err(text)?;
    let merged: Vec<Oid> = merged_heads.iter().filter_map(|id| Oid::from_str(id).ok()).collect();
    if holds(&repo, head.id(), target) || merged.iter().any(|m| holds(&repo, *m, target)) {
        return Ok(MergePlan::UpToDate);
    }
    let before_tree = match run_tree(worktree, &head.id().to_string())? {
        Some(work) => work.tree,
        None => head.tree_id(),
    };

    // RBU-FR-EBOR: the recorded parents give Git the point that an earlier
    // update merged from, so its resolutions stay.
    let mut parents = vec![head.clone()];
    for id in merged.iter().filter(|id| !holds(&repo, head.id(), **id)) {
        parents.push(repo.find_commit(*id).map_err(text)?);
    }
    let ours = scratch_commit(&repo, before_tree, &parents, "work of a run")?;
    let theirs = repo.find_commit(target).map_err(text)?;
    let (merged_tree, conflicting_paths) = merge_with_markers(&repo, &ours, &theirs, LABELS)?;

    let base = repo.find_commit(Oid::from_str(base_commit).map_err(text)?).map_err(text)?;
    let (base_tree, _) = merge_with_markers(&repo, &base, &theirs, LABELS)?;
    let new_base = scratch_commit(&repo, base_tree, &[base, theirs], "base of an updated run")?;

    let mut updated_paths = paths_between(&repo, before_tree, merged_tree)?;
    updated_paths.retain(|path| {
        !crate::graduation::driver::checks_folder::is_check_path(path)
            && !crate::graduation::plan_updates::scratch::is_scratch_path(path)
    });
    Ok(MergePlan::Merge(Merge {
        before_tree,
        merged_tree,
        new_base: new_base.id(),
        conflicting_paths,
        updated_paths,
    }))
}

/// `tip` is `commit` or has it in its history.
pub(crate) fn holds(repo: &Repository, tip: Oid, commit: Oid) -> bool {
    tip == commit || repo.graph_descendant_of(tip, commit).unwrap_or(false)
}

/// A commit that no reference names.
fn scratch_commit<'r>(
    repo: &'r Repository,
    tree: Oid,
    parents: &[Commit<'r>],
    message: &str,
) -> Result<Commit<'r>, String> {
    let signature = repo
        .signature()
        .or_else(|_| git2::Signature::now("Synthesis", "synthesis@localhost"))
        .map_err(text)?;
    let tree = repo.find_tree(tree).map_err(text)?;
    let parents: Vec<&Commit<'r>> = parents.iter().collect();
    let id = repo.commit(None, &signature, &signature, message, &tree, &parents).map_err(text)?;
    repo.find_commit(id).map_err(text)
}

fn text(error: git2::Error) -> String {
    error.message().to_string()
}
