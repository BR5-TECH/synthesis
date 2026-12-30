//! What the updates of a run do to its commits (`RBU-run-branch-update.md`
//! RBU-FR-SFLC, RBU-FR-ATKY).

use std::path::Path;

use git2::{Commit, Oid, Repository};

use super::merge::{holds, MARKER_RUN, MARKER_TARGET};
use crate::graduation::GraduationRun;

/// RBU-FR-ATKY: the reason of a refused commit.
pub(crate) const UNRESOLVED_CONFLICT: &str = "unresolved_conflict";

/// The target commits of `heads` that a commit after `head` records as parents:
/// those that neither `head` nor another of them already holds.
pub(crate) fn extra<'r>(
    repo: &'r Repository,
    head: Oid,
    heads: &[String],
) -> Result<Vec<Commit<'r>>, String> {
    let mut ids: Vec<Oid> = Vec::new();
    for id in heads.iter().filter_map(|id| Oid::from_str(id).ok()) {
        if !holds(repo, head, id) && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids.iter()
        .filter(|id| !ids.iter().any(|other| other != *id && holds(repo, *other, **id)))
        .map(|id| repo.find_commit(*id).map_err(|e| e.message().to_string()))
        .collect()
}

/// The files that `to` changes against `from` and that hold a conflict marker
/// of an update.
pub(crate) fn marked(repo: &Repository, from: Oid, to: Oid) -> Result<Vec<String>, String> {
    let open = format!("<<<<<<< {MARKER_RUN}").into_bytes();
    let close = format!(">>>>>>> {MARKER_TARGET}").into_bytes();
    let holds_marker = |content: &[u8]| {
        content
            .split(|byte| *byte == b'\n')
            .any(|line| line.starts_with(&open) || line.starts_with(&close))
    };
    Ok(crate::graduation::commit::paths_between(repo, from, to)?
        .into_iter()
        .filter(|path| {
            repo.find_tree(to)
                .and_then(|tree| tree.get_path(Path::new(path)))
                .and_then(|entry| repo.find_blob(entry.id()))
                .is_ok_and(|blob| holds_marker(blob.content()))
        })
        .collect())
}

/// The marked files that a commit of the work of `run` would hold. A run whose
/// updates had no conflict holds none.
pub(crate) fn unresolved(run: &GraduationRun, worktree: &Path) -> Vec<String> {
    if run.branch_updates.iter().all(|update| update.conflicting_paths.is_empty()) {
        return Vec::new();
    }
    let found = (|| {
        let repo = Repository::open(worktree).ok()?;
        let head = repo.head().and_then(|head| head.peel_to_commit()).ok()?;
        let work = crate::graduation::commit::run_tree(worktree, &head.id().to_string()).ok()??;
        marked(&repo, head.tree_id(), work.tree).ok()
    })();
    found.unwrap_or_default()
}
