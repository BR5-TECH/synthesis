//! Restarting the merge of a merge run on the current tips
//! (`GRD-graduation.md` GRD-FR-KCZW, GRD-FR-BHHZ, GRD-FR-YQXE, GRD-FR-LXXH).
//!
//! A branch that moves while a merge run works does not end the run. The merge
//! is built again from the current tips, and the work of the run is carried to
//! it as Git carries a commit to another base: a three-way merge over the old
//! snapshot. Only the objects and the private ref of the run are written here.
//! No branch, no live worktree and no merge worktree changes.

use super::commands::project_root;
use super::*;
use crate::graduation::GraduationMergeData;

/// What a restart of the merge prepared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeRestarted {
    /// The base branch holds the stream already. There is nothing to merge.
    AlreadyMerged,
    /// The merge of the current tips, with the work of the run on it.
    Carried(Box<CarriedMerge>),
}

/// GRD-FR-KCZW, GRD-FR-BHHZ: the new snapshot and the carried tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarriedMerge {
    pub base_tip: String,
    pub stream_tip: String,
    pub merge_base: String,
    pub snapshot_commit: String,
    /// The commit of the carried tree. Its parents are the new snapshot and the
    /// old one, so one ref keeps both reachable.
    pub carried_commit: String,
    pub changed_paths: Vec<String>,
    pub unresolved_paths: Vec<String>,
    pub conflicts: Vec<StreamMergeConflict>,
    /// The paths that lost the work of the run and hold the new snapshot.
    pub redo_paths: Vec<String>,
}

/// GRD-FR-LXXH: why the merge could not start again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeRestartFailure {
    /// A branch of the merge names no commit any more.
    BranchUnreadable,
    /// The new conflict has no text to reconcile (WKS-FR-UCMR).
    UnsupportedConflict,
    /// Git could not read or write. The typed text of the failure.
    Failed(String),
}

/// Build the merge of `run_id` again from the current tips, and carry
/// `settled`, the tree its merge worktree holds, to the new snapshot.
pub fn restart_merge<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    data: &GraduationMergeData,
    settled: git2::Oid,
) -> Result<MergeRestarted, MergeRestartFailure> {
    let root = project_root(app).map_err(MergeRestartFailure::Failed)?;
    let main = git::primary_repo(&root).map_err(MergeRestartFailure::Failed)?;
    restart_in(&main, run_id, data, settled)
}

pub(super) fn restart_in(
    main: &git2::Repository,
    run_id: &str,
    data: &GraduationMergeData,
    settled: git2::Oid,
) -> Result<MergeRestarted, MergeRestartFailure> {
    let failed = MergeRestartFailure::Failed;
    let git = |error: git2::Error| MergeRestartFailure::Failed(error.to_string());
    let base = current_tip(main, &data.base_branch)?;
    // GRD-FR-KCZW: a pull run keeps the source tip it was started with.
    let stream = match data.pull {
        Some(_) => git2::Oid::from_str(&data.stream_tip).map_err(git)?,
        None => current_tip(main, &data.stream_branch)?,
    };
    // GRD-FR-YQXE.
    if base == stream || main.graph_descendant_of(base, stream).map_err(git)? {
        return Ok(MergeRestarted::AlreadyMerged);
    }

    let old = git2::Oid::from_str(&data.snapshot_commit).map_err(git)?;
    let snapshot = merge_snapshot::build(main, base, stream).map_err(|reason| {
        if reason == ERR_UNSUPPORTED_CONFLICT {
            MergeRestartFailure::UnsupportedConflict
        } else {
            failed(reason)
        }
    })?;
    let (tree, redo_paths) = carry(main, old, snapshot.commit, settled).map_err(git)?;
    let carried = commit_carried(main, tree, snapshot.commit, old).map_err(git)?;
    // Last, so a restart that failed above leaves the ref on the old snapshot.
    main.reference(
        &merge_snapshot::snapshot_ref(run_id),
        carried,
        true,
        "merge restarted on the current tips",
    )
    .map_err(git)?;
    Ok(MergeRestarted::Carried(Box::new(CarriedMerge {
        base_tip: base.to_string(),
        stream_tip: stream.to_string(),
        merge_base: snapshot.merge_base.to_string(),
        snapshot_commit: snapshot.commit.to_string(),
        carried_commit: carried.to_string(),
        changed_paths: snapshot.changed_paths,
        unresolved_paths: snapshot.unresolved_paths,
        conflicts: snapshot.conflicts,
        redo_paths,
    })))
}

/// The commit a local branch names now. A branch that is gone, or that names no
/// commit, is unreadable; another error of Git can pass, so it is a failure.
fn current_tip(main: &git2::Repository, name: &str) -> Result<git2::Oid, MergeRestartFailure> {
    main.find_branch(name, git2::BranchType::Local)
        .and_then(|branch| branch.get().peel_to_commit())
        .map(|commit| commit.id())
        .map_err(|error| match error.code() {
            git2::ErrorCode::NotFound | git2::ErrorCode::UnbornBranch => {
                MergeRestartFailure::BranchUnreadable
            }
            _ => MergeRestartFailure::Failed(error.to_string()),
        })
}

/// GRD-FR-BHHZ: the work between the old snapshot and `settled`, on the new
/// snapshot. Answers the tree and the redo paths.
fn carry(
    main: &git2::Repository,
    old: git2::Oid,
    new: git2::Oid,
    settled: git2::Oid,
) -> Result<(git2::Oid, Vec<String>), git2::Error> {
    let old_tree = main.find_commit(old)?.tree()?;
    let new_tree = main.find_commit(new)?.tree()?;
    let settled_tree = main.find_tree(settled)?;
    let mut index = main.merge_trees(&old_tree, &new_tree, &settled_tree, None)?;

    let mut redo: Vec<Vec<u8>> = Vec::new();
    if index.has_conflicts() {
        for conflict in index.conflicts()? {
            let conflict = conflict?;
            let sides = [conflict.ancestor, conflict.our, conflict.their];
            redo.extend(sides.into_iter().flatten().map(|entry| entry.path));
        }
    }
    redo.sort();
    redo.dedup();
    let mut redo: Vec<String> =
        redo.into_iter().map(|path| String::from_utf8_lossy(&path).into_owned()).collect();
    // A conflicted index cannot be written as a tree. The new snapshot holds
    // each of these paths as Git left it, with markers where Git stopped.
    for path in &redo {
        index.remove_path(std::path::Path::new(path))?;
    }
    let mut replaced: Vec<String> = Vec::new();
    for path in &redo {
        let Ok(entry) = new_tree.get_path(std::path::Path::new(path)) else {
            continue;
        };
        // A branch that made the path a directory has its files in the index.
        if entry.kind() == Some(git2::ObjectType::Tree) {
            continue;
        }
        // A branch can hold a file where the run has a directory. A tree holds one
        // of the two, so the files of the directory go, and their work with them.
        let under = format!("{path}/");
        let inside: Vec<String> = index
            .iter()
            .map(|held| String::from_utf8_lossy(&held.path).into_owned())
            .filter(|held| held.starts_with(&under))
            .collect();
        for held in &inside {
            index.remove_path(std::path::Path::new(held))?;
        }
        replaced.extend(inside);
        index.add(&git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: entry.filemode() as u32,
            uid: 0,
            gid: 0,
            file_size: 0,
            id: entry.id(),
            flags: 0,
            flags_extended: 0,
            path: path.clone().into_bytes(),
        })?;
    }
    redo.extend(replaced);
    redo.sort();
    redo.dedup();
    Ok((index.write_tree_to(main)?, redo))
}

/// GRD-FR-PZPW: the carried tree as a commit the private ref can keep.
fn commit_carried(
    main: &git2::Repository,
    tree: git2::Oid,
    new: git2::Oid,
    old: git2::Oid,
) -> Result<git2::Oid, git2::Error> {
    let signature =
        main.signature().or_else(|_| git2::Signature::now("Synthesis", "synthesis@localhost"))?;
    main.commit(
        None,
        &signature,
        &signature,
        "Merge restart: the work of the run on the merge of the current tips",
        &main.find_tree(tree)?,
        &[&main.find_commit(new)?, &main.find_commit(old)?],
    )
}
