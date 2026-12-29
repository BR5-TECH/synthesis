//! The Git reads and the cleanup of the proof step (`POD-proof-of-delivery.md`
//! POD-FR-WMGJ, POD-FR-TZAV, POD-FR-JZRN).
//!
//! The step commits nothing: each change that the proof turn made is discarded,
//! because the review judged the committed work and a change after the review
//! is work that no reviewer read.

use std::collections::BTreeSet;
use std::path::Path;

/// The commit at the head of the working copy at `worktree`.
pub fn head_of(worktree: &Path) -> Result<String, String> {
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(|e| e.to_string())?;
    Ok(head.id().to_string())
}

/// POD-FR-AGCE: the work commit of `run`: its last commit, or the head where the
/// run made none or the branch no longer holds it. A restarted step can stand
/// on a head that holds the work of later runs.
pub fn work_commit_of(
    worktree: &Path,
    run: &crate::graduation::GraduationRun,
) -> Result<String, String> {
    let head = head_of(worktree)?;
    let Some(last) = run.commits.last().filter(|last| **last != head) else { return Ok(head) };
    let held = straight_change(worktree, last, &head)?.is_some();
    Ok(if held { last.clone() } else { head })
}

/// GRL-FR-DCKG / OPU-FR-WINO: the check folder and the scratch folder of a plan
/// update are the application's own, never a change of the proof turn.
fn is_app_path(path: &str) -> bool {
    crate::graduation::driver::checks_folder::is_check_path(path)
        || crate::graduation::plan_updates::scratch::is_scratch_path(path)
}

/// The paths of the working copy at `worktree` that differ from its head.
pub fn dirty_paths(worktree: &Path) -> Result<BTreeSet<String>, String> {
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    let statuses = repo.statuses(Some(&mut options)).map_err(|e| e.to_string())?;
    Ok(statuses
        .iter()
        .filter(|entry| !entry.status().is_empty())
        .filter_map(|entry| entry.path().ok().map(str::to_string))
        .collect())
}

/// POD-FR-WMGJ: whether the head of the working copy at `worktree` holds a
/// commit of `run`, or the commit that landed its work.
pub fn head_holds(worktree: &Path, run: &crate::graduation::GraduationRun) -> bool {
    let Ok(repo) = git2::Repository::open(worktree) else { return false };
    let Ok(head) = repo.head().and_then(|head| head.peel_to_commit()) else { return false };
    let commits = run.commits.iter().chain(run.landings.iter().map(|landing| &landing.commit));
    commits.filter_map(|commit| git2::Oid::from_str(commit).ok()).any(|commit| {
        commit == head.id() || repo.graph_descendant_of(head.id(), commit).unwrap_or(false)
    })
}

/// POD-FR-TZAV: the paths that differ between `base` and `work`, or `None`
/// where `base` is not an ancestor of `work` or a merge commit stands between
/// them.
pub fn straight_change(
    worktree: &Path,
    base: &str,
    work: &str,
) -> Result<Option<Vec<String>>, String> {
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    let find = |id: &str| git2::Oid::from_str(id).and_then(|oid| repo.find_commit(oid));
    // A rewrite of the branch can leave the old commit out of the repository.
    let Ok(base) = find(base) else { return Ok(None) };
    let work = find(work).map_err(|e| e.to_string())?;
    if !repo.graph_descendant_of(work.id(), base.id()).map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let mut between = repo.revwalk().map_err(|e| e.to_string())?;
    between.push(work.id()).map_err(|e| e.to_string())?;
    between.hide(base.id()).map_err(|e| e.to_string())?;
    for id in between {
        let commit = id.and_then(|id| repo.find_commit(id)).map_err(|e| e.to_string())?;
        if commit.parent_count() > 1 {
            return Ok(None);
        }
    }
    crate::graduation::commit::paths_between(&repo, base.tree_id(), work.tree_id()).map(Some)
}

/// POD-FR-JZRN: put every path that differs from the head back as the head
/// holds it, except the paths of `before`. Answers the count of paths put
/// back.
///
/// `before` holds the paths that differed before a restarted turn, such as the
/// work of the author in the stream: they are not the turn's. A tracked path is
/// checked out from the head. A new path is removed. Ignored paths and the
/// application's own folders are left as they are.
pub fn discard_except(worktree: &Path, before: &BTreeSet<String>) -> Result<usize, String> {
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)?
        .ok_or_else(|| "the repository index is held by another write".to_string())?;
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    let statuses = repo.statuses(Some(&mut options)).map_err(|e| e.to_string())?;
    let mut tracked: Vec<String> = Vec::new();
    let mut created: Vec<String> = Vec::new();
    for entry in statuses.iter() {
        let Ok(path) = entry.path().map(str::to_string) else { continue };
        if before.contains(&path) || is_app_path(&path) || entry.status().is_empty() {
            continue;
        }
        if entry.status().intersects(git2::Status::WT_NEW | git2::Status::INDEX_NEW) {
            created.push(path);
        } else {
            tracked.push(path);
        }
    }
    let count = tracked.len() + created.len();
    if count == 0 {
        return Ok(0);
    }
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(|e| e.to_string())?;
    // The index goes back to the head at these paths first, so a path that the
    // turn staged as new is untracked again and a staged edit is dropped. Each
    // entry is a path, not a pattern.
    let head_tree = head.tree().map_err(|e| e.to_string())?;
    let mut index = repo.index().map_err(|e| e.to_string())?;
    for path in tracked.iter().chain(created.iter()) {
        let at = Path::new(path);
        match head_tree.get_path(at) {
            Ok(entry) => {
                let blob = repo.find_blob(entry.id()).map_err(|e| e.to_string())?;
                let item = index_entry(path, entry.id(), entry.filemode() as u32, blob.size());
                index.add(&item).map_err(|e| e.to_string())?;
            }
            Err(_) => {
                let _ = index.remove_path(at);
            }
        }
    }
    index.write().map_err(|e| e.to_string())?;
    if !tracked.is_empty() {
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.force().remove_untracked(false).disable_pathspec_match(true);
        for path in &tracked {
            checkout.path(path);
        }
        repo.checkout_head(Some(&mut checkout)).map_err(|e| e.to_string())?;
    }
    if !created.is_empty() {
        let fs = crate::fs::FsAccess::builder()
            .owned_root(worktree)
            .build()
            .map_err(|e| e.to_string())?;
        for path in &created {
            match fs.delete_path(worktree.join(path), false) {
                Ok(()) | Err(crate::fs::FsError::NotFound { .. }) => {}
                Err(error) => return Err(error.to_string()),
            }
        }
    }
    Ok(count)
}

/// The index entry of the blob `id` at `path`. The entry names a path, not a
/// pattern.
fn index_entry(path: &str, id: git2::Oid, mode: u32, size: usize) -> git2::IndexEntry {
    git2::IndexEntry {
        ctime: git2::IndexTime::new(0, 0),
        mtime: git2::IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size: size as u32,
        id,
        flags: (path.len().min(0xfff)) as u16,
        flags_extended: 0,
        path: path.as_bytes().to_vec(),
    }
}
