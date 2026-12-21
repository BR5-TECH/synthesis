//! The in-memory comparison of two revisions that an update and a pull make
//! (WKS-FR-RAOM, WKS-FR-PWZC).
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
    pub(super) merged_paths: Vec<String>,
    pub(super) conflicted_paths: Vec<String>,
    pub(super) up_to_date: bool,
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
    let index = main.merge_commits(&base_commit, &stream_commit, None).map_err(|e| e.to_string())?;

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

    // The paths the merge would write: everything that differs between the base
    // tree and the merged result.
    let mut merged_paths: Vec<String> = Vec::new();
    if conflicted_paths.is_empty() {
        let base_tree = base_commit.tree().map_err(|e| e.to_string())?;
        let mut probe = index;
        let merged_tree_oid = probe.write_tree_to(main).map_err(|e| e.to_string())?;
        let merged_tree = main.find_tree(merged_tree_oid).map_err(|e| e.to_string())?;
        let diff = main
            .diff_tree_to_tree(Some(&base_tree), Some(&merged_tree), None)
            .map_err(|e| e.to_string())?;
        for delta in diff.deltas() {
            let path = delta
                .new_file()
                .path()
                .or_else(|| delta.old_file().path())
                .map(|p| p.to_string_lossy().into_owned());
            if let Some(path) = path {
                merged_paths.push(path);
            }
        }
        merged_paths.sort();
        merged_paths.dedup();
        return Ok(Prepared {
            index: probe,
            merged_paths,
            conflicted_paths,
            up_to_date: false,
            stream_oid,
            base_oid,
        });
    }

    Ok(Prepared {
        index: main.index().map_err(|e| e.to_string())?,
        merged_paths,
        conflicted_paths,
        up_to_date: false,
        stream_oid,
        base_oid,
    })
}
