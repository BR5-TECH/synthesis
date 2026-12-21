//! The merge of a Factory task branch that holds commits in a git submodule
//! (`GSM-git-submodules.md` GSM-FR-CVLN, GSM-FR-ANVO, GSM-FR-PQHS;
//! `FOR-factory-orchestrator.md` FOR-FR-CIIC).
//!
//! The task branch records a new pointer for each submodule whose commits it
//! holds. The merge writes the main branch of each such member, deepest
//! first, and the main repository last. The merge in the main repository
//! records the commit that each member merge gave.
//!
//! This module plans the writes, checks each branch before the first write,
//! and merges one member. The caller runs the writes in order and stops at the
//! first failure. A write that is done stays done, and a new merge finds it
//! merged and skips it.

use std::path::{Path, PathBuf};

use super::commands::project_root;
use super::*;

/// GSM-FR-VPAS: a member that the merge writes has no checkout in the worktree
/// of the base branch.
pub const ERR_MEMBER_NOT_CHECKED_OUT: &str = "member_not_checked_out";
/// No checkout holds the commits that the task branch records for a member.
pub const ERR_MEMBER_COMMITS_MISSING: &str = "member_commits_missing";
/// The merge in a member has a conflict. A merge run does not work inside a
/// submodule (GSM intent), so the author settles it.
pub const ERR_MEMBER_CONFLICT: &str = "member_conflict";
/// GSM-FR-MJHC: the checkout of the member is on no branch.
pub const ERR_DETACHED_HEAD: &str = "detached_head";

/// The temporary ref that carries the commits of a member from the task
/// branch's checkout to the base branch's checkout.
const CARRY_REF: &str = "refs/synthesis/factory-merge";

/// FOR-FR-CIIC: one main branch write of a merge, in merge order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberWrite {
    /// GSM-FR-SFEI: the project-relative root of the member; `""` for the main
    /// repository.
    pub repository: String,
    /// The member whose pointer records this one; `None` for the main
    /// repository.
    pub parent: Option<String>,
    /// The branch that the write lands on.
    pub branch: String,
    /// The count of files that the task changes in this repository.
    pub files: Option<u32>,
    /// The commit that the task branch holds for this repository.
    pub target: String,
    /// GSM-FR-PQHS: the commit of `branch` where it already holds `target`.
    pub merged: Option<String>,
    /// The nesting depth: 0 for the main repository.
    pub depth: usize,
}

/// GSM-FR-ANVO: the commit that the merge of a member gave, for the merge of
/// its parent to record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberPointer {
    pub repository: String,
    pub parent: String,
    pub commit: String,
}

fn git_error(e: git2::Error) -> String {
    e.to_string()
}

/// The repository whose working directory is `root`, where it has one.
fn open_member(root: &Path) -> Option<git2::Repository> {
    git2::Repository::open(root).ok().filter(|repo| repo.workdir().is_some())
}

fn join(prefix: &str, rel: &str) -> String {
    if prefix.is_empty() {
        rel.to_string()
    } else {
        format!("{prefix}/{rel}")
    }
}

/// The count of paths that differ between two trees.
fn changed_files(
    repo: &git2::Repository,
    from: Option<&git2::Tree>,
    to: &git2::Tree,
) -> Option<u32> {
    let diff = repo.diff_tree_to_tree(from, Some(to), None).ok()?;
    u32::try_from(diff.deltas().len()).ok()
}

/// The commit at the tip of `branch`.
fn tip(repo: &git2::Repository, branch: &str) -> Result<git2::Oid, String> {
    repo.find_branch(branch, git2::BranchType::Local)
        .and_then(|b| b.get().peel_to_commit())
        .map(|c| c.id())
        .map_err(git_error)
}

/// Whether `head` holds `target`.
fn holds(repo: &git2::Repository, head: git2::Oid, target: git2::Oid) -> bool {
    repo.find_commit(target).is_ok()
        && (head == target || repo.graph_descendant_of(head, target).unwrap_or(false))
}

/// The places of one level of the walk.
struct Level<'a> {
    /// The repository that holds the commits of the task branch.
    source: &'a git2::Repository,
    prefix: &'a str,
    base_checkout: Option<&'a Path>,
    stream_checkout: &'a Path,
    depth: usize,
}

/// GSM-FR-CVLN: each member whose pointer the task branch moves between
/// `from` and `to`, with the members inside it.
fn collect(
    level: &Level<'_>,
    from: Option<&git2::Tree>,
    to: &git2::Tree,
    out: &mut Vec<MemberWrite>,
) -> Result<(), String> {
    let diff = level.source.diff_tree_to_tree(from, Some(to), None).map_err(git_error)?;
    for delta in diff.deltas() {
        let new = delta.new_file();
        let moved = matches!(delta.status(), git2::Delta::Added | git2::Delta::Modified);
        if new.mode() != git2::FileMode::Commit || !moved {
            continue;
        }
        let Some(rel) = new.path().map(|p| p.to_string_lossy().replace('\\', "/")) else {
            continue;
        };
        let path = join(level.prefix, &rel);
        let target = new.id();
        let old = delta.old_file();
        let old = (old.mode() == git2::FileMode::Commit && !old.id().is_zero()).then(|| old.id());

        let base_checkout =
            level.base_checkout.ok_or_else(|| ERR_BASE_NOT_CHECKED_OUT.to_string())?;
        let base_root = base_checkout.join(&rel);
        let base_repo = open_member(&base_root)
            .ok_or_else(|| format!("{ERR_MEMBER_NOT_CHECKED_OUT}: {path}"))?;
        let branch = crate::git::write_guard::branch_at(&base_root)
            .ok_or_else(|| format!("{ERR_DETACHED_HEAD}: {path}"))?;
        let stream_root = level.stream_checkout.join(&rel);
        // The commits come from the task branch's checkout of the member, or
        // from the base checkout where it already holds them.
        let source = match open_member(&stream_root) {
            Some(repo) if repo.find_commit(target).is_ok() => repo,
            _ if base_repo.find_commit(target).is_ok() => open_member(&base_root)
                .ok_or_else(|| format!("{ERR_MEMBER_NOT_CHECKED_OUT}: {path}"))?,
            _ => return Err(format!("{ERR_MEMBER_COMMITS_MISSING}: {path}")),
        };
        let head = tip(&base_repo, &branch)?;
        let merged = holds(&base_repo, head, target).then(|| head.to_string());
        let to_tree = source.find_commit(target).and_then(|c| c.tree()).map_err(git_error)?;
        let from_tree = old.and_then(|o| source.find_commit(o).ok()).and_then(|c| c.tree().ok());
        let files = changed_files(&source, from_tree.as_ref(), &to_tree);
        let inner = Level {
            source: &source,
            prefix: &path,
            base_checkout: Some(&base_root),
            stream_checkout: &stream_root,
            depth: level.depth + 1,
        };
        collect(&inner, from_tree.as_ref(), &to_tree, out)?;
        out.push(MemberWrite {
            repository: path,
            parent: Some(level.prefix.to_string()),
            branch,
            files,
            target: target.to_string(),
            merged,
            depth: level.depth + 1,
        });
    }
    Ok(())
}

/// The checkout of the base branch, where one holds it.
fn base_checkout(main: &git2::Repository, base_branch: &str) -> Option<PathBuf> {
    git::worktree_holding(main, base_branch).and_then(|repo| repo.workdir().map(PathBuf::from))
}

/// FOR-FR-CIIC, GSM-FR-ANVO: the writes of a merge of `stream`, in merge
/// order: the deepest member first, and the main repository last. It writes
/// nothing.
pub(super) fn plan_in(
    main: &git2::Repository,
    base_branch: &str,
    stream_branch: &str,
    stream_worktree: &Path,
) -> Result<Vec<MemberWrite>, String> {
    let base_oid = merge::branch_tip(main, base_branch)?;
    let stream_oid = merge::branch_tip(main, stream_branch)?;
    let ahead = main.graph_ahead_behind(stream_oid, base_oid).map(|(a, _)| a).unwrap_or(0);
    let from = main
        .merge_base(base_oid, stream_oid)
        .ok()
        .and_then(|oid| main.find_commit(oid).ok())
        .and_then(|c| c.tree().ok());
    let to = main.find_commit(stream_oid).and_then(|c| c.tree()).map_err(git_error)?;
    let mut writes = Vec::new();
    if ahead > 0 {
        let checkout = base_checkout(main, base_branch);
        let level = Level {
            source: main,
            prefix: "",
            base_checkout: checkout.as_deref(),
            stream_checkout: stream_worktree,
            depth: 0,
        };
        collect(&level, from.as_ref(), &to, &mut writes)?;
        // GSM-FR-ANVO, GSM-FR-REIT: deepest first. The sort is stable, so one
        // depth keeps the path order of the diff.
        writes.sort_by_key(|w| std::cmp::Reverse(w.depth));
    }
    writes.push(MemberWrite {
        repository: String::new(),
        parent: None,
        branch: base_branch.to_string(),
        files: changed_files(main, from.as_ref(), &to),
        target: stream_oid.to_string(),
        merged: (ahead == 0).then(|| base_oid.to_string()),
        depth: 0,
    });
    Ok(writes)
}

/// Bring `target` into `repo` from the checkout at `source`.
fn carry(
    repo: &git2::Repository,
    source: &Path,
    target: git2::Oid,
    path: &str,
) -> Result<(), String> {
    let missing = || format!("{ERR_MEMBER_COMMITS_MISSING}: {path}");
    let from = open_member(source).ok_or_else(missing)?;
    from.find_commit(target).map_err(|_| missing())?;
    from.reference(CARRY_REF, target, true, "factory merge").map_err(git_error)?;
    let fetched = source
        .to_str()
        .ok_or_else(missing)
        .and_then(|url| repo.remote_anonymous(url).map_err(git_error))
        .and_then(|mut remote| {
            remote.fetch(&[format!("+{CARRY_REF}:{CARRY_REF}")], None, None).map_err(git_error)
        });
    // The carry refs are temporary: they go on each outcome.
    if let Ok(mut r) = from.find_reference(CARRY_REF) {
        let _ = r.delete();
    }
    if let Ok(mut r) = repo.find_reference(CARRY_REF) {
        let _ = r.delete();
    }
    fetched?;
    repo.find_commit(target).map(|_| ()).map_err(|_| missing())
}

/// GSM-FR-ANVO: merge the commits of the task branch into the branch of one
/// member, in the base checkout at `base_checkout`. `pointers` are the
/// commits of the members inside it that merged first. Answers the commit
/// that the branch of the member holds after the merge.
pub(super) fn merge_member_in(
    base_checkout: &Path,
    stream_checkout: &Path,
    stream_branch: &str,
    write: &MemberWrite,
    pointers: &[MemberPointer],
) -> Result<String, String> {
    let path = write.repository.as_str();
    let root = base_checkout.join(path);
    let repo = open_member(&root).ok_or_else(|| format!("{ERR_MEMBER_NOT_CHECKED_OUT}: {path}"))?;
    let branch = crate::git::write_guard::branch_at(&root)
        .ok_or_else(|| format!("{ERR_DETACHED_HEAD}: {path}"))?;
    let target = git2::Oid::from_str(&write.target).map_err(git_error)?;
    if repo.find_commit(target).is_err() {
        carry(&repo, &stream_checkout.join(path), target, path)?;
    }
    let head = tip(&repo, &branch)?;
    let here: Vec<(String, git2::Oid)> = pointers
        .iter()
        .filter(|p| p.parent == write.repository)
        .filter_map(|p| {
            let rel = p.repository.strip_prefix(&format!("{path}/"))?.to_string();
            git2::Oid::from_str(&p.commit).ok().map(|c| (rel, c))
        })
        .collect();
    if here.is_empty() && holds(&repo, head, target) {
        return Ok(head.to_string());
    }
    let head_commit = repo.find_commit(head).map_err(git_error)?;
    let target_commit = repo.find_commit(target).map_err(git_error)?;
    let mut index = repo.merge_commits(&head_commit, &target_commit, None).map_err(git_error)?;
    for (rel, commit) in &here {
        merge::set_pointer(&mut index, rel, *commit)?;
    }
    if index.has_conflicts() {
        return Err(format!("{ERR_MEMBER_CONFLICT}: {path}"));
    }
    let tree_oid = index.write_tree_to(&repo).map_err(git_error)?;
    if tree_oid == head_commit.tree_id() && holds(&repo, head, target) {
        return Ok(head.to_string());
    }
    // WKS-FR-UZHT: the checkout of the member must be clean. A member inside
    // it that merged first shows as moved, and that is expected.
    let mut dirty = git::uncommitted_paths(&root, true);
    dirty.retain(|p| !here.iter().any(|(rel, _)| rel == p));
    if !dirty.is_empty() {
        return Err(format!("{ERR_BASE_DIRTY}: {path}"));
    }
    let tree = repo.find_tree(tree_oid).map_err(git_error)?;
    // The working copy first, then the ref, as `merge::apply_tree` does.
    let mut opts = git2::build::CheckoutBuilder::new();
    opts.force().update_index(true);
    repo.checkout_tree(tree.as_object(), Some(&mut opts)).map_err(git_error)?;
    let reference = format!("refs/heads/{branch}");
    let fast_forward = tree_oid == target_commit.tree_id()
        && repo.graph_descendant_of(target, head).unwrap_or(false);
    let commit = if fast_forward {
        repo.reference(&reference, target, true, "factory merge: fast-forward")
            .map_err(git_error)?;
        target
    } else {
        let signature = repo.signature().map_err(git_error)?;
        repo.commit(
            Some(&reference),
            &signature,
            &signature,
            &format!("Merge {stream_branch}"),
            &tree,
            &[&head_commit, &target_commit],
        )
        .map_err(git_error)?
    };
    Ok(commit.to_string())
}

/// The stream, the project root, and the primary repository of a request.
fn open_stream<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
) -> Result<(WorkStream, PathBuf, git2::Repository), String> {
    let root = project_root(app)?;
    let main = git::primary_repo(&root)?;
    let stream =
        lookup::stream_by_id(app, stream_id).ok_or_else(|| ERR_UNKNOWN_STREAM.to_string())?;
    Ok((stream, root, main))
}

/// FOR-FR-CIIC: the writes of a merge of the stream. It writes nothing.
pub fn plan_stream_merge<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
) -> Result<Vec<MemberWrite>, String> {
    let (stream, _, main) = open_stream(app, stream_id)?;
    plan_in(&main, &stream.base_branch, &stream.branch, &stream.worktree())
}

/// GSM-FR-CVLN: the main branch write check of each write that is not
/// merged, in merge order, before the first write. The refusal of a member
/// names it (GTC-FR-OVSD).
pub fn check_stream_merge_writes<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    writes: &[MemberWrite],
) -> Result<(), String> {
    let (stream, root, main) = open_stream(app, stream_id)?;
    let checkout = base_checkout(&main, &stream.base_branch);
    for write in writes.iter().filter(|w| w.merged.is_none()) {
        if write.repository.is_empty() {
            crate::git::write_guard::commands::require_branch_write(
                app,
                &root,
                Some(&write.branch),
                "merge_factory_task",
            )?;
            continue;
        }
        let checkout = checkout.as_ref().ok_or_else(|| ERR_BASE_NOT_CHECKED_OUT.to_string())?;
        crate::git::write_guard::commands::require_repositories_write(
            app,
            &[(write.repository.clone(), checkout.join(&write.repository))],
            "merge_factory_task",
        )?;
    }
    Ok(())
}

/// GSM-FR-ANVO: merge one member write of the stream.
pub fn merge_stream_member<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    write: &MemberWrite,
    pointers: &[MemberPointer],
) -> Result<String, String> {
    let (stream, _, main) = open_stream(app, stream_id)?;
    let checkout = base_checkout(&main, &stream.base_branch)
        .ok_or_else(|| ERR_BASE_NOT_CHECKED_OUT.to_string())?;
    let commit = merge_member_in(&checkout, &stream.worktree(), &stream.branch, write, pointers)?;
    crate::logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        "work stream member merged",
        crate::log_fields! { "stream_id" => stream_id, "repository" => write.repository.clone() },
    );
    Ok(commit)
}

#[cfg(test)]
#[path = "tests/member_merge.rs"]
mod tests;
