//! The in-memory comparison of two revisions that an update and a pull make
//! (WKS-FR-PWZC).
//!
//! **Git settles what Git can settle.** The merge is computed in memory first,
//! so a conflict is known before any byte of either working copy is written and
//! a merge that conflicts leaves both trees exactly as they were. A conflict
//! Git cannot settle is reported rather than resolved here, and this module
//! dispatches no turn. No operation merges a stream into its target branch
//! (RPR-FR-SHYE).

use super::*;

/// What a merge found, before anything is written.
pub(super) struct Prepared {
    pub(super) index: git2::Index,
    pub(super) conflicted_paths: Vec<String>,
    pub(super) stream_oid: git2::Oid,
    pub(super) base_oid: git2::Oid,
}

/// The commit a local branch names, or the typed refusal where it names none.
pub(super) fn branch_tip(main: &git2::Repository, name: &str) -> Result<git2::Oid, String> {
    main.find_branch(name, git2::BranchType::Local)
        .map_err(|_| ERR_UNKNOWN_STREAM.to_string())?
        .get()
        .peel_to_commit()
        .map(|commit| commit.id())
        .map_err(|_| ERR_UNKNOWN_STREAM.to_string())
}

/// The same comparison, between two revisions the caller already holds.
///
/// An update stands on a **pinned** revision of the base branch rather than on
/// whatever that branch names now (per `WKS-work-streams.md` WKS-FR-PWZC), so it
/// reaches the comparison through this rather than through [`prepare`].
pub(super) fn prepare_between(
    main: &git2::Repository,
    base_oid: git2::Oid,
    stream_oid: git2::Oid,
) -> Result<Prepared, String> {
    let stream_commit = main.find_commit(stream_oid).map_err(|e| e.to_string())?;
    let base_commit = main.find_commit(base_oid).map_err(|e| e.to_string())?;
    let index =
        main.merge_commits(&base_commit, &stream_commit, None).map_err(|e| e.to_string())?;

    let mut conflicted_paths: Vec<String> = Vec::new();
    if index.has_conflicts() {
        if let Ok(conflicts) = index.conflicts() {
            for conflict in conflicts.flatten() {
                let entry = conflict
                    .our
                    .as_ref()
                    .or(conflict.their.as_ref())
                    .or(conflict.ancestor.as_ref());
                if let Some(entry) = entry {
                    conflicted_paths.push(String::from_utf8_lossy(&entry.path).into_owned());
                }
            }
        }
        conflicted_paths.sort();
        conflicted_paths.dedup();
    }

    if conflicted_paths.is_empty() {
        // A clean merge is written to a tree once, so the index a caller reads
        // holds the tree of the merge.
        let mut probe = index;
        probe.write_tree_to(main).map_err(|e| e.to_string())?;
        return Ok(Prepared { index: probe, conflicted_paths, stream_oid, base_oid });
    }

    Ok(Prepared {
        index: main.index().map_err(|e| e.to_string())?,
        conflicted_paths,
        stream_oid,
        base_oid,
    })
}
