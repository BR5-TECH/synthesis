//! Committing what a turn wrote onto the stream's branch (GRD-FR-ARLT).
//!
//! The agent never commits: the repository is mounted read-only inside the
//! container (`../tools/EAC-execute-agent-cli.md` EAC-FR-FNFV), so the
//! application commits on the host after the turn ends. That is what makes
//! "run N+1 starts from run N's commit" auditable.

use super::branch_update::parents;
use super::*;

/// What a commit wrote.
pub struct Committed {
    pub revision: String,
    pub paths: Vec<String>,
}

/// GRL-FR-YKRI: one run's change set, as a tree and as the paths it names.
pub struct RunTree {
    /// The base commit's tree, updated at the paths this run changed.
    pub tree: git2::Oid,
    /// Those paths, sorted and unique.
    pub paths: Vec<String>,
}

/// GRD-FR-ARLT: the tree one run's work makes of its base commit.
///
/// **This is the one derivation of a run's change set.** The review turn stands
/// in this tree and the commit of a `ready` verdict holds it, so what the
/// reviewer judged and what landed cannot be two different things.
///
/// Scoped to the diff against the base rather than to everything in the tree,
/// so a path the base commit already holds unchanged is carried through rather
/// than rewritten. `None` means the working copy holds nothing the base does
/// not.
///
/// Nothing of the working copy's own index is written: the walk runs on a
/// scratch index of this function's own, which is what makes the derivation
/// safe to perform in the middle of a run.
pub fn run_tree(worktree: &Path, base_commit: &str) -> Result<Option<RunTree>, String> {
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    let base_oid = git2::Oid::from_str(base_commit).map_err(|e| e.to_string())?;
    let base = repo.find_commit(base_oid).map_err(|e| e.to_string())?;
    let base_tree = base.tree().map_err(|e| e.to_string())?;

    // What the working copy holds against the base, ignore rules respected.
    let mut opts = git2::DiffOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_typechange(true)
        .include_ignored(false);
    let diff = repo
        .diff_tree_to_workdir_with_index(Some(&base_tree), Some(&mut opts))
        .map_err(|e| e.to_string())?;

    let mut paths: Vec<String> = Vec::new();
    for delta in diff.deltas() {
        for file in [delta.new_file(), delta.old_file()] {
            if let Some(path) = file.path() {
                paths.push(path.to_string_lossy().into_owned());
            }
        }
    }
    // GRL-FR-DCKG: the check folder is never part of the change set, also
    // where the repository's `info/exclude` does not hide it.
    // OPU-FR-WINO: and the scratch folder of a plan update likewise.
    paths.retain(|path| {
        !super::driver::checks_folder::is_check_path(path)
            && !super::plan_updates::scratch::is_scratch_path(path)
    });
    paths.sort();
    paths.dedup();
    if paths.is_empty() {
        return Ok(None);
    }

    // A scratch index the repository owns for this call alone. Git's own walk
    // is what settles a file's mode, a symbolic link and the repository's
    // ignore rules; reading those back by hand is how each of them gets lost.
    let mut scratch = git2::Index::new().map_err(|e| e.to_string())?;
    repo.set_index(&mut scratch).map_err(|e| e.to_string())?;
    scratch
        .add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None)
        .map_err(|e| e.to_string())?;

    let mut update = git2::build::TreeUpdateBuilder::new();
    for path in &paths {
        match scratch.get_path(Path::new(path), 0) {
            Some(entry) => {
                update.upsert(path.as_str(), entry.id, crate::git::tree_mode(entry.mode));
            }
            // Absent from the walk means the path is gone. Removing one the
            // base tree never held is not a no-op in libgit2, so it is skipped.
            None => {
                if base_tree.get_path(Path::new(path)).is_ok() {
                    update.remove(path.as_str());
                }
            }
        }
    }
    let tree = update.create_updated(&repo, &base_tree).map_err(|e| e.to_string())?;
    Ok(Some(RunTree { tree, paths }))
}

/// GRD-FR-ARLT: commit the paths that differ from `base_commit`.
///
/// The tree is the one [`run_tree`] derived, which is the tree the review turn
/// stood in. `merged_heads` are the target commits that branch updates of the
/// run merged, and the commit records them as parents (RBU-FR-SFLC).
pub fn commit_run_work(
    worktree: &Path,
    base_commit: &str,
    message: &str,
    merged_heads: &[String],
) -> Result<Option<Committed>, String> {
    let derived = run_tree(worktree, base_commit)?;
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(|e| e.to_string())?;
    let extra = parents::extra(&repo, head.id(), merged_heads)?;
    let derived = match derived {
        Some(derived) => derived,
        // GRD-FR-ARLT: a working copy that holds the base again, after an
        // abandoned commit moved the branch, commits the base tree back.
        None => {
            let base_oid = git2::Oid::from_str(base_commit).map_err(|e| e.to_string())?;
            let base = repo.find_commit(base_oid).map_err(|e| e.to_string())?;
            RunTree {
                tree: base.tree_id(),
                // RBU-FR-JQXU: a commit that only records the target changes
                // no path by the work of the run.
                paths: if extra.is_empty() {
                    paths_between(&repo, head.tree_id(), base.tree_id())?
                } else {
                    Vec::new()
                },
            }
        }
    };
    // GRD-FR-ARLT / GRD-FR-SWOJ: work the branch head already holds, such as a
    // resumed turn that wrote nothing after its abandoned commit, creates no
    // commit.
    if head.tree_id() == derived.tree && extra.is_empty() {
        return Ok(None);
    }
    // RBU-FR-ATKY: no commit holds an unresolved conflict of an update.
    if !parents::marked(&repo, head.tree_id(), derived.tree)?.is_empty() {
        return Err(parents::UNRESOLVED_CONFLICT.to_string());
    }
    // GTC-FR-19: the commit moves `HEAD` and resets the index, so it takes the
    // same hold. `run_tree` above needs none: it walks a scratch index of its
    // own and writes nothing of the worktree's.
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)?
        .ok_or_else(|| "the repository index is held by another write".to_string())?;
    let tree = repo.find_tree(derived.tree).map_err(|e| e.to_string())?;
    let signature = repo.signature().map_err(|e| e.to_string())?;
    let all: Vec<&git2::Commit<'_>> = std::iter::once(&head).chain(extra.iter()).collect();
    let oid = repo
        .commit(Some("HEAD"), &signature, &signature, message, &tree, &all)
        .map_err(|e| e.to_string())?;

    // The index is brought to what was just committed. Left at the revision
    // before it, every committed path would read back to the author as an
    // uncommitted change of their own.
    let committed = repo.find_object(oid, None).map_err(|e| e.to_string())?;
    repo.reset(&committed, git2::ResetType::Mixed, None).map_err(|e| e.to_string())?;
    Ok(Some(Committed { revision: oid.to_string(), paths: derived.paths }))
}

/// GRD-FR-WQTN: rewrite the message of the branch head, where the head is the
/// named revision and its message opens with one of `titles`, and answer the
/// revision the rewrite made.
///
/// The tree and the parents are kept, so the branch holds the same work under
/// the message the run completes with.
pub fn retitle_head_commit(
    worktree: &Path,
    revision: &str,
    titles: &[&str],
    message: &str,
) -> Result<Option<String>, String> {
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(|e| e.to_string())?;
    let head_message = head.message().unwrap_or_default();
    if head.id().to_string() != revision || !titles.iter().any(|t| head_message.starts_with(t)) {
        return Ok(None);
    }
    // GTC-FR-19: the rewrite moves `HEAD`, so it takes the index hold.
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)?
        .ok_or_else(|| "the repository index is held by another write".to_string())?;
    let rewritten = head
        .amend(Some("HEAD"), None, None, None, Some(message), None)
        .map_err(|e| e.to_string())?;
    Ok(Some(rewritten.to_string()))
}

/// The paths two trees of one repository differ at, sorted and unique.
pub(super) fn paths_between(
    repo: &git2::Repository,
    from: git2::Oid,
    to: git2::Oid,
) -> Result<Vec<String>, String> {
    let from = repo.find_tree(from).map_err(|e| e.to_string())?;
    let to = repo.find_tree(to).map_err(|e| e.to_string())?;
    let diff = repo.diff_tree_to_tree(Some(&from), Some(&to), None).map_err(|e| e.to_string())?;
    let mut paths: Vec<String> = Vec::new();
    for delta in diff.deltas() {
        for file in [delta.new_file(), delta.old_file()] {
            if let Some(path) = file.path() {
                paths.push(path.to_string_lossy().into_owned());
            }
        }
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

/// GRD-FR-HQPD / GRD-FR-RJFC: commit what the author left standing in the
/// stream, as the run's starting point, under the message the run carries.
///
/// The author chose this when they enqueued the run, so the commit is theirs
/// rather than the agent's.
pub fn commit_author_work(worktree: &Path, message: &str) -> Result<Option<String>, String> {
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    // GTC-FR-19: this writes the worktree's own index, so it takes the hold the
    // task-event commit and an outside `git` are excluded by.
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)?
        .ok_or_else(|| "the repository index is held by another write".to_string())?;
    let mut status = git2::StatusOptions::new();
    status.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    // GRL-FR-DCKG / OPU-FR-WINO: the check folder and the scratch folder of a
    // plan update are not standing work, also where the repository's
    // `info/exclude` does not hide them.
    let dirty = repo
        .statuses(Some(&mut status))
        .map(|s| s.iter().any(|e| !e.status().is_empty() && !e.path().is_ok_and(is_app_folder)))
        .unwrap_or(false);
    if !dirty {
        return Ok(None);
    }
    let mut index = repo.index().map_err(|e| e.to_string())?;
    let mut skip_app_folders =
        |path: &Path, _spec: &[u8]| -> i32 { i32::from(is_app_folder(&path.to_string_lossy())) };
    index
        .add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, Some(&mut skip_app_folders))
        .map_err(|e| e.to_string())?;
    index.write().map_err(|e| e.to_string())?;
    let tree_oid = index.write_tree().map_err(|e| e.to_string())?;
    let tree = repo.find_tree(tree_oid).map_err(|e| e.to_string())?;
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(|e| e.to_string())?;
    if !parents::marked(&repo, head.tree_id(), tree_oid)?.is_empty() {
        return Err(parents::UNRESOLVED_CONFLICT.to_string());
    }
    let signature = repo.signature().map_err(|e| e.to_string())?;
    let oid = repo
        .commit(Some("HEAD"), &signature, &signature, message, &tree, &[&head])
        .map_err(|e| e.to_string())?;
    Ok(Some(oid.to_string()))
}

/// GRD-FR-BLCR, GRD-FR-TMFL, GRD-FR-TXNE: revert the commits one run made, as
/// new commits, all or nothing.
///
/// Rewrites no history: what a run did stays in the log, and the revert stands
/// beside it. Every revert is made in memory first. The branch and the working
/// tree move only when every step succeeded, so a conflict leaves the worktree
/// as it was.
pub fn revert_run_commits(worktree: &Path, revisions: &[String]) -> Result<usize, String> {
    if revisions.is_empty() {
        return Err(ERR_RUN_NOT_REVERTABLE.to_string());
    }
    let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
    // GRD-FR-TMFL: the revert writes the worktree's own index.
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)?
        .ok_or_else(|| ERR_REVERT_INDEX_HELD.to_string())?;
    let original = repo.head().and_then(|h| h.peel_to_commit()).map_err(|e| e.to_string())?;
    let tip = revert_in_memory(&repo, &original, revisions)?;
    let changed = paths_between(&repo, original.tree_id(), tip.tree_id())?;
    if holds_work_at(&repo, &changed)? {
        return Err(ERR_REVERT_WORKTREE_DIRTY.to_string());
    }
    let mut written = Vec::new();
    if let Err(error) = move_to(&repo, &tip, &mut written) {
        // GRD-FR-TXNE: put back only the files this move wrote. A safe
        // checkout writes no file the author changed, so a file the author
        // saved during the revert is kept.
        if !written.is_empty() && restore_paths(&repo, &original, &written).is_err() {
            return Err(format!("{ERR_REVERT_RESTORE_FAILED}: {error}"));
        }
        return Err(error);
    }
    Ok(revisions.len())
}

/// GRD-FR-TXNE: the files `paths` as `original` holds them, in the working
/// tree and the index. Each of them was written by the failed move a moment
/// ago, so the force writes over nothing of the author's.
pub(super) fn restore_paths(
    repo: &git2::Repository,
    original: &git2::Commit<'_>,
    paths: &[std::path::PathBuf],
) -> Result<(), git2::Error> {
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force().remove_untracked(false).overwrite_ignored(false);
    // Each entry is a path, not a pattern: `a[1].txt` must not reach `a1.txt`.
    checkout.disable_pathspec_match(true);
    for path in paths {
        checkout.path(path);
    }
    repo.checkout_tree(original.as_object(), Some(&mut checkout))
}

/// GRL-FR-DCKG / OPU-FR-WINO: whether `path` is in the check folder or in the
/// scratch folder of a plan update. Neither is ever the author's work.
fn is_app_folder(path: &str) -> bool {
    super::driver::checks_folder::is_check_path(path)
        || super::plan_updates::scratch::is_scratch_path(path)
}

/// GRD-FR-TMFL: whether the worktree holds uncommitted work, staged or not,
/// tracked or untracked, at one of `changed`, or at a folder that holds one of
/// them, or at a file inside one of them. Work at every other path is safe:
/// the move writes no file the author changed.
fn holds_work_at(repo: &git2::Repository, changed: &[String]) -> Result<bool, String> {
    if changed.is_empty() {
        return Ok(false);
    }
    let mut status = git2::StatusOptions::new();
    // An ignored file is the author's too: the safe move does not write over
    // it, so it is named here as work at the path rather than left to fail
    // the move with Git's own words.
    status.include_untracked(true).recurse_untracked_dirs(true).include_ignored(true);
    let statuses = repo.statuses(Some(&mut status)).map_err(|e| e.to_string())?;
    Ok(statuses.iter().any(|e| {
        let Ok(path) = e.path() else {
            // A path that is not UTF-8 cannot be compared, so it counts.
            return !e.status().is_empty();
        };
        !e.status().is_empty()
            && !is_app_folder(path)
            && changed.iter().any(|changed| paths_overlap(path, changed))
    }))
}

/// Whether two repository-relative paths are one path, or one is a folder that
/// holds the other.
fn paths_overlap(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim_end_matches('/'), b.trim_end_matches('/'));
    let holds = |outer: &str, inner: &str| {
        inner.strip_prefix(outer).is_some_and(|rest| rest.starts_with('/'))
    };
    a == b || holds(a, b) || holds(b, a)
}

/// GRD-FR-TXNE: the chain of revert commits, newest run commit first, made
/// without a move of any reference. Returns the last of them.
pub(super) fn revert_in_memory<'r>(
    repo: &'r git2::Repository,
    original: &git2::Commit<'r>,
    revisions: &[String],
) -> Result<git2::Commit<'r>, String> {
    let signature = repo.signature().map_err(|e| e.to_string())?;
    let mut tip = original.clone();
    // Newest first, so each revert applies against the tree the one before it
    // left behind.
    for revision in revisions.iter().rev() {
        let oid = git2::Oid::from_str(revision).map_err(|e| e.to_string())?;
        let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;
        let short = &revision[..revision.len().min(12)];
        let mut index = if commit.parent_count() > 1 {
            revert_merge(repo, &commit, &tip)?
        } else {
            repo.revert_commit(&commit, &tip, 0, None).map_err(|e| e.to_string())?
        };
        if index.has_conflicts() {
            return Err(format!("{ERR_REVERT_CONFLICT}: {short}"));
        }
        let tree_oid = index.write_tree_to(repo).map_err(|e| e.to_string())?;
        let tree = repo.find_tree(tree_oid).map_err(|e| e.to_string())?;
        let next = repo
            .commit(None, &signature, &signature, &format!("Revert {short}"), &tree, &[&tip])
            .map_err(|e| e.to_string())?;
        tip = repo.find_commit(next).map_err(|e| e.to_string())?;
    }
    Ok(tip)
}

/// RBU-FR-IXGU: the revert of a commit that records target commits as parents.
/// It removes what the commit added to the merge of its parents, and so it
/// keeps what came from the target. Parents that do not merge give an index
/// with conflicts.
fn revert_merge(
    repo: &git2::Repository,
    commit: &git2::Commit<'_>,
    tip: &git2::Commit<'_>,
) -> Result<git2::Index, String> {
    let text = |e: git2::Error| e.message().to_string();
    let mut parents = commit.parents();
    let mut base = parents.next().ok_or_else(|| ERR_RUN_NOT_REVERTABLE.to_string())?;
    let signature = repo.signature().map_err(text)?;
    for parent in parents {
        let mut merged = repo.merge_commits(&base, &parent, None).map_err(text)?;
        if merged.has_conflicts() {
            return Ok(merged);
        }
        let tree = merged.write_tree_to(repo).and_then(|id| repo.find_tree(id)).map_err(text)?;
        let id = repo
            .commit(None, &signature, &signature, "Parents", &tree, &[&base, &parent])
            .map_err(text)?;
        base = repo.find_commit(id).map_err(text)?;
    }
    let ancestor = commit.tree().map_err(text)?;
    let ours = tip.tree().map_err(text)?;
    let theirs = base.tree().map_err(text)?;
    repo.merge_trees(&ancestor, &ours, &theirs, None).map_err(text)
}

/// GRD-FR-TXNE: the one move of the working tree, the index, and the branch,
/// to `tip`. Each file the checkout writes is added to `written`, so a move
/// that fails can be put back file by file.
pub(super) fn move_to(
    repo: &git2::Repository,
    tip: &git2::Commit<'_>,
    written: &mut Vec<std::path::PathBuf>,
) -> Result<(), String> {
    {
        let mut checkout = git2::build::CheckoutBuilder::new();
        // A file ignored by the author is the author's too.
        checkout.safe().overwrite_ignored(false);
        checkout.notify_on(git2::CheckoutNotificationType::UPDATED);
        checkout.notify(|_, path, _, _, _| {
            if let Some(path) = path {
                written.push(path.to_path_buf());
            }
            true
        });
        repo.checkout_tree(tip.as_object(), Some(&mut checkout)).map_err(|e| e.to_string())?;
    }
    let mut head = repo.head().map_err(|e| e.to_string())?;
    head.set_target(tip.id(), "revert of a graduation run").map_err(|e| e.to_string())?;
    Ok(())
}
