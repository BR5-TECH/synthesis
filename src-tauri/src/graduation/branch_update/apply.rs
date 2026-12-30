//! The write of one tree change into the working copy of a run
//! (`RBU-run-branch-update.md` RBU-FR-KDRL, RBU-FR-HMBQ, RBU-FR-CZWN).
//!
//! libgit2 takes `HEAD` as the expected content of a safe checkout, and the
//! working copy of a run differs from `HEAD`. So the caller proves that the
//! write destroys nothing outside the captured tree ([`check_free`]), and
//! [`write`] then forces the changed paths alone.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use git2::{ObjectType, Oid, Repository, Tree};

use crate::fs::{self as fsa, EntryKind};
use crate::graduation::commit::paths_between;

/// RBU-FR-HMBQ: whether a write of `after` over `before` would destroy a file
/// that neither holds, such as an ignored file.
pub(super) fn check_free(worktree: &Path, before: Oid, after: Oid) -> Result<bool, String> {
    let repo = Repository::open(worktree).map_err(text)?;
    let fs = worktree_fs(worktree)?;
    let before = repo.find_tree(before).map_err(text)?;
    let after_tree = repo.find_tree(after).map_err(text)?;
    let paths = paths_between(&repo, before.id(), after)?;
    // A file whose name changes only in case is one file on macOS.
    let removed: HashSet<String> = paths
        .iter()
        .filter(|path| entry_kind(&after_tree, path).is_none())
        .map(|path| path.to_lowercase())
        .collect();
    for path in &paths {
        let Some(kind) = entry_kind(&after_tree, path) else { continue };
        for (at, _) in path.match_indices('/') {
            let parent = &path[..at];
            let in_the_way =
                fs.file_info(worktree.join(parent)).is_ok_and(|info| info.kind != EntryKind::Dir);
            if in_the_way && entry_kind(&before, parent) != Some(ObjectType::Blob) {
                return Ok(false);
            }
        }
        let Ok(info) = fs.file_info(worktree.join(path)) else { continue };
        if info.kind == EntryKind::Dir {
            if kind != ObjectType::Commit && !holds_only(&fs, worktree, path, &before) {
                return Ok(false);
            }
        } else if entry_kind(&before, path).is_none() && !removed.contains(&path.to_lowercase()) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// RBU-FR-HMBQ: whether the write moves a submodule that is checked out here.
/// The write would leave that checkout behind, and the commit of the run would
/// then take the old revision back.
pub(super) fn moves_checked_out_submodule(
    worktree: &Path,
    before: Oid,
    after: Oid,
) -> Result<bool, String> {
    let repo = Repository::open(worktree).map_err(text)?;
    let fs = worktree_fs(worktree)?;
    let paths = paths_between(&repo, before, after)?;
    let before = repo.find_tree(before).map_err(text)?;
    let after = repo.find_tree(after).map_err(text)?;
    Ok(paths.iter().any(|path| {
        let submodule = [&before, &after]
            .into_iter()
            .any(|tree| entry_kind(tree, path) == Some(ObjectType::Commit));
        submodule && fs.exists(worktree.join(path).join(".git"))
    }))
}

/// Make the paths where `from` and `to` differ hold what `to` holds, in the
/// working copy and in the index. No other path is touched.
pub(super) fn write(worktree: &Path, from: Oid, to: Oid) -> Result<(), String> {
    let repo = Repository::open(worktree).map_err(text)?;
    let fs = worktree_fs(worktree)?;
    let to_tree = repo.find_tree(to).map_err(text)?;
    let (present, absent): (Vec<String>, Vec<String>) = paths_between(&repo, from, to)?
        .into_iter()
        .partition(|path| entry_kind(&to_tree, path).is_some());

    // Removals first, so a file can become a folder and a folder a file.
    let mut index = repo.index().map_err(text)?;
    index.read(false).map_err(text)?;
    for path in &absent {
        remove(&fs, worktree, path)?;
        // A path the index never held is not an error.
        let _ = index.remove_path(Path::new(path));
    }
    index.write().map_err(text)?;

    // An empty path list would check out every path.
    if present.is_empty() {
        return Ok(());
    }
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force().recreate_missing(true).remove_untracked(false);
    // Each entry is a path, not a pattern: `a[1].txt` must not reach `a1.txt`.
    checkout.disable_pathspec_match(true);
    for path in &present {
        checkout.path(path);
    }
    repo.checkout_tree(to_tree.as_object(), Some(&mut checkout)).map_err(text)
}

/// Delete the file at `path`, and each folder that this leaves empty.
fn remove(fs: &fsa::FsAccess, worktree: &Path, path: &str) -> Result<(), String> {
    let target = worktree.join(path);
    match fs.file_info(&target) {
        Ok(info) if info.kind != EntryKind::Dir => {
            fs.delete_path(&target, false).map_err(|error| error.kind_name().to_string())?;
        }
        _ => return Ok(()),
    }
    let mut parent: Option<PathBuf> = target.parent().map(Path::to_path_buf);
    while let Some(folder) = parent.filter(|folder| folder.as_path() != worktree) {
        // A folder that holds anything stays.
        if fs.delete_path(&folder, false).is_err() {
            break;
        }
        parent = folder.parent().map(Path::to_path_buf);
    }
    Ok(())
}

/// Every file under the folder `path` is a file of `tree`.
fn holds_only(fs: &fsa::FsAccess, worktree: &Path, path: &str, tree: &Tree<'_>) -> bool {
    let Ok(entries) = fs.list_dir(worktree.join(path)) else { return false };
    entries.iter().all(|entry| {
        let child = format!("{path}/{}", entry.name);
        match entry.kind {
            EntryKind::Dir => holds_only(fs, worktree, &child, tree),
            _ => entry_kind(tree, &child).is_some(),
        }
    })
}

/// The kind of the entry of `tree` at `path`, a folder excluded.
fn entry_kind(tree: &Tree<'_>, path: &str) -> Option<ObjectType> {
    tree.get_path(Path::new(path))
        .ok()
        .and_then(|entry| entry.kind())
        .filter(|kind| *kind != ObjectType::Tree)
}

fn worktree_fs(worktree: &Path) -> Result<fsa::FsAccess, String> {
    fsa::FsAccess::builder()
        .allow_root(worktree)
        .build()
        .map_err(|_| "the working copy cannot be read".to_string())
}

fn text(error: git2::Error) -> String {
    error.message().to_string()
}
