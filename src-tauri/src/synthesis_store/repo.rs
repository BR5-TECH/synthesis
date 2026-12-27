//! Git operations that make and find the `synthesis` branch and its hidden
//! worktree.
//!
//! Every function here is pure over a repository handle and a path, so a test
//! runs it against a temporary repository. None of them touches the author's
//! index or working tree. A function that writes into the Git directory names
//! the reason in its comment.

use std::path::Path;

use git2::{BranchType, Oid, Repository};

use super::{BRANCH, WORKTREE_NAME};
use crate::fs as fsa;

/// The fixed identity of a commit when the repository holds none.
const FALLBACK_NAME: &str = "Synthesis";
const FALLBACK_EMAIL: &str = "synthesis@localhost";

/// The line of `info/exclude` that ignores the local `.synthesis/` folder.
pub const EXCLUDE_RULE: &str = ".synthesis/";

/// How ready a repository is for the branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    /// The repository can hold the branch.
    Ready,
    /// The path is in no Git repository.
    NotARepository,
    /// The repository has no working tree.
    Bare,
    /// The repository has no commit yet.
    NoCommits,
}

/// Whether the repository can hold the `synthesis` branch.
pub fn readiness(repo: &Repository) -> Readiness {
    if repo.is_bare() {
        return Readiness::Bare;
    }
    match repo.head() {
        Ok(_) => Readiness::Ready,
        Err(error) if error.code() == git2::ErrorCode::UnbornBranch => Readiness::NoCommits,
        Err(error) if error.code() == git2::ErrorCode::NotFound => Readiness::NoCommits,
        Err(_) => Readiness::Ready,
    }
}

/// The repository that owns every worktree of the project: the primary one.
pub fn open_primary(path: &Path) -> Result<Repository, String> {
    let repo = Repository::discover(path).map_err(|_| "not_a_git_repository".to_string())?;
    if !repo.is_worktree() {
        return Ok(repo);
    }
    let primary = crate::worktree::primary_worktree_root(&repo)
        .ok_or_else(|| "not_a_git_repository".to_string())?;
    Repository::open(primary).map_err(|_| "not_a_git_repository".to_string())
}

/// The commit the local `synthesis` branch stands at.
pub fn local_tip(repo: &Repository) -> Option<Oid> {
    repo.find_branch(BRANCH, BranchType::Local).ok()?.get().target()
}

/// The commit the remote-tracking `synthesis` branch of `remote` stands at.
pub fn remote_tip(repo: &Repository, remote: &str) -> Option<Oid> {
    repo.find_reference(&format!("refs/remotes/{remote}/{BRANCH}")).ok()?.target()
}

/// Make the branch with one root commit that holds the empty tree.
///
/// The branch is an orphan: it shares no history with the code branch.
pub fn create_orphan_branch(repo: &Repository) -> Result<Oid, String> {
    if let Some(tip) = local_tip(repo) {
        return Ok(tip);
    }
    let tree_id = repo
        .treebuilder(None)
        .and_then(|builder| builder.write())
        .map_err(|e| format!("empty tree: {e}"))?;
    let tree = repo.find_tree(tree_id).map_err(|e| format!("empty tree: {e}"))?;
    let signature = signature_of(repo)?;
    repo.commit(
        Some(&format!("refs/heads/{BRANCH}")),
        &signature,
        &signature,
        "synthesis: start the storage branch",
        &tree,
        &[],
    )
    .map_err(|e| format!("root commit: {e}"))
}

/// Make the local branch at a commit, for a remote branch that is adopted.
pub fn create_branch_at(repo: &Repository, oid: Oid) -> Result<(), String> {
    if local_tip(repo).is_some() {
        return Ok(());
    }
    let commit = repo.find_commit(oid).map_err(|e| format!("adopted commit: {e}"))?;
    repo.branch(BRANCH, &commit, false).map(|_| ()).map_err(|e| format!("adopted branch: {e}"))
}

/// The identity of a commit: the repository's own, else a fixed one.
pub fn signature_of(repo: &Repository) -> Result<git2::Signature<'static>, String> {
    match repo.signature() {
        Ok(signature) => Ok(signature.to_owned()),
        Err(_) => git2::Signature::now(FALLBACK_NAME, FALLBACK_EMAIL)
            .map_err(|e| format!("signature: {e}")),
    }
}

/// Make the hidden worktree at `dir`, checked out on the `synthesis` branch.
///
/// A registration whose directory is gone is pruned first. A directory that is
/// already the worktree stays as it is. The call is safe to repeat.
pub fn ensure_worktree(fs: &fsa::FsAccess, repo: &Repository, dir: &Path) -> Result<(), String> {
    let mut left_behind = None;
    if let Ok(existing) = repo.find_worktree(WORKTREE_NAME) {
        // Git keeps the path with its links resolved, and a home folder can have one.
        let real = crate::changes::canonicalize_lenient;
        if fs.exists(dir) && real(existing.path()) == real(dir) {
            return Ok(());
        }
        // The old directory goes with its registration only when every file of
        // it is on the branch. Else the directory stays on disk (SBS-FR-GMXC).
        let delete_directory = fs.exists(existing.path()) && commit_leaves_clean(existing.path());
        if !delete_directory && fs.exists(existing.path()) {
            left_behind = Some(existing.path().to_path_buf());
        }
        let mut options = git2::WorktreePruneOptions::new();
        options.valid(true).working_tree(delete_directory).locked(true);
        existing.prune(Some(&mut options)).map_err(|e| format!("prune worktree: {e}"))?;
    }
    if let Some(parent) = dir.parent() {
        ensure_dir(fs, parent)?;
    }
    let reference = repo
        .find_branch(BRANCH, BranchType::Local)
        .map_err(|e| format!("storage branch: {e}"))?
        .into_reference();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&reference));
    repo.worktree(WORKTREE_NAME, dir, Some(&options)).map_err(|e| format!("add worktree: {e}"))?;
    // The worktree records the repository store as a path relative to its own
    // Git directory, so a container that mounts the store elsewhere still
    // finds it.
    crate::worktree::normalize_worktree_commondir(repo, WORKTREE_NAME)?;
    if let Some(old) = left_behind {
        // The old directory stays, so a copy that fails loses nothing.
        if let Err(reason) = carry_over(fs, &old, dir) {
            crate::logging::log_warn(
                &crate::logging::Unpublished,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend],
                "files of the old synthesis worktree were not carried over",
                crate::log_fields! { "reason" => reason },
            );
        }
    }
    Ok(())
}

/// Copy each file of the old hidden worktree that the new one does not hold
/// with the same bytes: the held drafts and the private files (SBS-FR-GMXC).
fn carry_over(fs: &fsa::FsAccess, old: &Path, new: &Path) -> Result<(), String> {
    let code = |e: fsa::FsError| e.kind_name().to_string();
    for entry in fs.list_dir(old).map_err(code)? {
        if entry.name == ".git" {
            continue;
        }
        let (from, to) = (old.join(&entry.name), new.join(&entry.name));
        match entry.kind {
            fsa::EntryKind::Dir => {
                ensure_dir(fs, &to)?;
                carry_over(fs, &from, &to)?;
            }
            fsa::EntryKind::File => {
                let bytes = fs.read_bytes(&from).map_err(code)?;
                if !fs.read_bytes(&to).is_ok_and(|present| present == bytes) {
                    fs.write_bytes_atomic(&to, &bytes).map_err(code)?;
                }
            }
            fsa::EntryKind::Symlink | fsa::EntryKind::Other => {}
        }
    }
    Ok(())
}

/// Commit what the worktree at `dir` holds and needs no share, and tell whether nothing is left
/// that the branch does not hold. A private file, which Git ignores, counts as
/// left. A worktree that cannot be opened or committed
/// (no identity, a broken link) gives `false`, and the caller keeps its files.
fn commit_leaves_clean(dir: &Path) -> bool {
    let Ok(old) = open_store(dir) else {
        return false;
    };
    if super::shares::commit_shared(&old, &super::shares::Shares::default()).is_err() {
        return false;
    }
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(true);
    old.statuses(Some(&mut options)).map(|found| found.is_empty()).unwrap_or(false)
}

/// Make a directory when it is not there.
pub fn ensure_dir(fs: &fsa::FsAccess, dir: &Path) -> Result<(), String> {
    if fs.is_dir(dir) {
        return Ok(());
    }
    fs.create_dir(dir).map_err(|e| e.kind_name().to_string())
}

/// Open the hidden worktree as a repository.
pub fn open_store(dir: &Path) -> Result<Repository, String> {
    Repository::open(dir).map_err(|e| format!("open the storage worktree: {e}"))
}

/// The content of the local `.synthesis/.gitignore` of the author's checkout.
///
/// It ignores everything the folder holds except the two folders that stay on
/// the code branch, so the folder (itself included) never shows as a change.
pub const LOCAL_IGNORE: &str = "/*\n!/proofs/\n!/skills/\n";

/// The marker file that tells the project discovery that a folder is a project
/// whose configuration lives on the `synthesis` branch.
pub const MARKER_FILE: &str = ".synthesis/store.toml";

/// The ignore file of the author's checkout.
const IGNORE_FILE: &str = ".synthesis/.gitignore";

/// What to do with an ignore file that holds other rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settle {
    /// Write the rules of the store over it.
    Replace,
    /// Leave it. A checkout writes a tracked file before the index names it, so
    /// a file with other rules can be one that Git is about to track.
    KeepOther,
}

/// The fixed code of a Git error. Its text can name a path, so no record and no
/// answer to the window holds it.
pub fn git_code(error: &git2::Error) -> String {
    format!("git_{:?}", error.code()).to_lowercase()
}

/// Settle the ignore file and the marker of the checkout (SBS-FR-QEZD).
///
/// While the author's index holds the ignore file, a write to it would show as
/// a change, and nothing would ignore the marker. So the ignore file stays as
/// it is and the marker goes. A marker that the index holds too stays, or comes
/// back, because without it Git shows a deleted file. Else both files are
/// written. The error is a fixed code.
pub fn settle_local_files(
    root: &fsa::RootFs,
    author: &Repository,
    offset: &Path,
    settle: Settle,
) -> Result<(), String> {
    let _alone = fsa::ignore_file_guard();
    let mut index = author.index().map_err(|e| git_code(&e))?;
    index.read(false).map_err(|e| git_code(&e))?;
    if index_holds(&index, &offset.join(IGNORE_FILE)) {
        let tracked = index_holds(&index, &offset.join(MARKER_FILE));
        return match (tracked, root.exists(MARKER_FILE)) {
            (true, false) => write_marker(root),
            (false, true) => {
                let marker = root.path().join(MARKER_FILE);
                root.access().delete_path(&marker, false).map_err(|e| e.kind_name().to_string())
            }
            _ => Ok(()),
        };
    }
    match root.read_text(IGNORE_FILE) {
        Ok(text) if text == LOCAL_IGNORE => {}
        Ok(_) if settle == Settle::KeepOther => return Ok(()),
        Ok(_) | Err(fsa::FsError::NotFound { .. }) => {
            root.write_text_atomic(IGNORE_FILE, LOCAL_IGNORE)
                .map_err(|e| e.kind_name().to_string())?;
        }
        Err(e) => return Err(e.kind_name().to_string()),
    }
    if root.exists(MARKER_FILE) {
        return Ok(());
    }
    write_marker(root)
}

fn write_marker(root: &fsa::RootFs) -> Result<(), String> {
    root.write_text_atomic(MARKER_FILE, "branch = \"synthesis\"\n")
        .map_err(|e| e.kind_name().to_string())
}

/// Whether the index holds a repository-relative path, a side of a conflict
/// included.
pub fn index_holds(index: &git2::Index, path: &Path) -> bool {
    (0..=3).any(|stage| index.get_path(path, stage).is_some())
}

/// Whether the remote holds a `synthesis` branch, read from the remote itself.
///
/// `Err` means the remote could not be reached or refused the credential.
pub fn remote_has_branch(
    repo: &Repository,
    remote_name: &str,
    token: Option<&str>,
) -> Result<bool, String> {
    let mut remote =
        repo.find_remote(remote_name).map_err(|_| "no_remote_configured".to_string())?;
    let mut callbacks = git2::RemoteCallbacks::new();
    crate::git::install_credentials(&mut callbacks, token);
    let mut connection = remote
        .connect_auth(git2::Direction::Fetch, Some(callbacks), None)
        .map_err(|e| crate::git::classify_transfer_error(&e))?;
    let wanted = format!("refs/heads/{BRANCH}");
    let found = connection
        .remote()
        .list()
        .map_err(|e| crate::git::classify_transfer_error(&e))?
        .iter()
        .any(|head| head.name() == wanted);
    Ok(found)
}

/// Whether the remote holds a branch below `synthesis/`. Such a ref cannot
/// coexist with the ref `synthesis`, so it makes the push of the branch fail.
pub fn remote_has_legacy_refs(repo: &Repository, remote_name: &str, token: Option<&str>) -> bool {
    let Ok(mut remote) = repo.find_remote(remote_name) else {
        return false;
    };
    let mut callbacks = git2::RemoteCallbacks::new();
    crate::git::install_credentials(&mut callbacks, token);
    let Ok(mut connection) = remote.connect_auth(git2::Direction::Fetch, Some(callbacks), None)
    else {
        return false;
    };
    let prefix = format!("refs/heads/{BRANCH}/");
    connection
        .remote()
        .list()
        .map(|heads| heads.iter().any(|head| head.name().starts_with(&prefix)))
        .unwrap_or(false)
}

/// Bring `refs/remotes/<remote>/synthesis` up to date with the remote.
pub fn fetch_branch(
    repo: &Repository,
    remote_name: &str,
    token: Option<&str>,
) -> Result<Option<Oid>, String> {
    let mut remote =
        repo.find_remote(remote_name).map_err(|_| "no_remote_configured".to_string())?;
    let mut callbacks = git2::RemoteCallbacks::new();
    crate::git::install_credentials(&mut callbacks, token);
    let mut options = git2::FetchOptions::new();
    options.remote_callbacks(callbacks);
    let refspec = format!("+refs/heads/{BRANCH}:refs/remotes/{remote_name}/{BRANCH}");
    remote
        .fetch(&[refspec.as_str()], Some(&mut options), None)
        .map_err(|e| crate::git::classify_transfer_error(&e))?;
    Ok(remote_tip(repo, remote_name))
}

#[cfg(test)]
mod tests;
