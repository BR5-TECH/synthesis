//! The Git writes and reads of the proof page (`POD-proof-of-delivery.md`
//! POD-FR-JZRN, POD-FR-IRCO, POD-FR-PVYT).
//!
//! The page is committed alone: every other change that the proof turn made is
//! discarded first, because the review judged the committed work and a change
//! after the review is work that no reviewer read.

use std::collections::BTreeSet;
use std::path::Path;

/// The commit at the head of the working copy at `worktree`.
pub fn head_of(worktree: &Path) -> Result<String, String> {
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(|e| e.to_string())?;
    Ok(head.id().to_string())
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

/// POD-FR-JZRN: put every path that differs from the head back as the head
/// holds it, except `keep` and the paths of `before`. Answers the count of
/// paths put back.
///
/// `before` holds the paths that differed before the turn, such as the work
/// of the author in the pinned worktree of a direct run: they are not the
/// turn's. A tracked path is checked out from the head. A new path is
/// removed. Ignored paths and the application's own folders are left as they
/// are.
pub fn discard_except(
    worktree: &Path,
    keep: Option<&str>,
    before: &BTreeSet<String>,
) -> Result<usize, String> {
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
        let skipped = Some(path.as_str()) == keep || before.contains(&path);
        if skipped || is_app_path(&path) || entry.status().is_empty() {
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

/// POD-FR-JZRN: commit `bytes` at `path` alone on top of the head of the
/// working copy, under `message`. Answers the commit that holds the page. A
/// head that already holds the same page makes no commit and is the answer.
pub fn commit_page(
    worktree: &Path,
    path: &str,
    bytes: &[u8],
    message: &str,
) -> Result<String, String> {
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)?
        .ok_or_else(|| "the repository index is held by another write".to_string())?;
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(|e| e.to_string())?;
    let base_tree = head.tree().map_err(|e| e.to_string())?;
    let blob = repo.blob(bytes).map_err(|e| e.to_string())?;
    let mut update = git2::build::TreeUpdateBuilder::new();
    update.upsert(path, blob, git2::FileMode::Blob);
    let tree_id = update.create_updated(&repo, &base_tree).map_err(|e| e.to_string())?;
    if tree_id == head.tree_id() {
        return Ok(head.id().to_string());
    }
    let tree = repo.find_tree(tree_id).map_err(|e| e.to_string())?;
    let signature = repo.signature().map_err(|e| e.to_string())?;
    let oid = repo
        .commit(Some("HEAD"), &signature, &signature, message, &tree, &[&head])
        .map_err(|e| e.to_string())?;
    // The index follows the commit at the page path alone, so the page does
    // not read back to the author as an uncommitted change. GRD, POD: in a
    // direct run the worktree is the author's, and each change that the
    // author staged stays staged.
    let mut index = repo.index().map_err(|e| e.to_string())?;
    index
        .add(&index_entry(path, blob, git2::FileMode::Blob.into(), bytes.len()))
        .map_err(|e| e.to_string())?;
    index.write().map_err(|e| e.to_string())?;
    Ok(oid.to_string())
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

/// POD-FR-PVYT: the bytes of `path` as `commit` holds them, from the
/// repository at `directory`.
pub fn read_page(directory: &Path, commit: &str, path: &str) -> Result<Vec<u8>, String> {
    let repo = git2::Repository::open(directory).map_err(|e| e.to_string())?;
    let oid = git2::Oid::from_str(commit).map_err(|e| e.to_string())?;
    let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;
    let tree = commit.tree().map_err(|e| e.to_string())?;
    let entry = tree.get_path(Path::new(path)).map_err(|e| e.to_string())?;
    let blob = repo.find_blob(entry.id()).map_err(|e| e.to_string())?;
    Ok(blob.content().to_vec())
}
