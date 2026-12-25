//! The migration of the `.synthesis` content of a project onto the `synthesis`
//! branch.
//!
//! The migration runs when a project opens and neither the local repository nor
//! the remote holds the branch. It is mandatory, it loses nothing, and it can
//! resume after an interruption: each step reads the repository to find out
//! whether it is done, and a journal file names the step that ran last. Until
//! the last step is done, the content root stays the storage root, so every
//! draft stays readable.
//!
//! The journal records a step after the step completes. The next project open
//! reads it, and resumes the migration, while the journal does not name `done`.
//! The content root stays the storage root until the last step ends.
//!
//! The steps, in order:
//!
//! 1. `rename_refs`: the branches under `synthesis/` move under
//!    `synthesis-work/`, because the ref `synthesis` cannot coexist with refs
//!    below `synthesis/`;
//! 2. `create_branch`: the orphan branch and its root commit;
//! 3. `add_worktree`: the hidden worktree;
//! 4. `copy`: the moved set goes into the hidden worktree, each file checked
//!    by its hash;
//! 5. `commit_store`: one commit on the branch holds the copy;
//! 6. `local_ignore`: the local `.synthesis/` folder ignores itself, unless the
//!    author's branch tracks its ignore file;
//! 7. `cleanup`: the verified copies that Git does not track leave the content
//!    root.
//!
//! No step commits on a branch of the author, and no step changes the author's
//! index or a tracked file (SBM-FR-CSNE). What a branch tracks stays there until
//! the author asks for its removal ([`super::old_copies`]).

use std::path::{Path, PathBuf};

use git2::{Repository, RepositoryState};

use super::repo::{self, Readiness};
use super::status::MigrationBlocker;
use super::{MOVED, WORKTREE_NAME};
use crate::fs::{self as fsa, EntryKind, RootFs};

/// The blocker codes. Each one is shown with a sentence in words.
pub const NO_COMMITS: &str = "no_commits";
pub const DETACHED_HEAD: &str = "detached_head";
pub const MERGE_IN_PROGRESS: &str = "merge_in_progress";
pub const UNCOMMITTED_CHANGES: &str = "uncommitted_changes";
pub const RUN_ACTIVE: &str = "run_active";
pub const NO_IDENTITY: &str = "no_identity";
pub const REMOTE_UNREACHABLE: &str = "remote_unreachable";
pub const FAILED: &str = "failed";

/// The record of the step a migration reached.
const JOURNAL_STEP_KEY: &str = "step";

/// The journal value of a migration that ended.
const JOURNAL_DONE: &str = "done";

/// The steps in order. The journal names the last one that completed.
///
/// `remove_from_author_branch` is not run. A journal of another version of the
/// application can name it, and the resume needs its place (SBM-FR-DUKG).
const STEPS: [&str; 8] = [
    "rename_refs",
    "create_branch",
    "add_worktree",
    "copy",
    "commit_store",
    "remove_from_author_branch",
    "local_ignore",
    "cleanup",
];

/// Told which branches moved, as `(old, new)` shorthand names.
pub type RenamedFn<'a> = dyn Fn(&[(String, String)]) + 'a;

/// What a migration needs to know about the project.
pub struct Input<'a> {
    /// The content root of the project, with the instance that governs it.
    pub content: &'a RootFs,
    /// Where the project sits inside its repository.
    pub offset: &'a Path,
    /// The repository that owns every worktree.
    pub primary: &'a Repository,
    /// The repository handle of the worktree that holds the content root.
    pub author: &'a Repository,
    /// The directory of the hidden worktree.
    pub store_dir: &'a Path,
    /// The file that names the step the migration reached.
    pub journal: &'a Path,
    /// Whether work is live now (SBM-FR-CWBS).
    pub run_active: bool,
    /// Names each step in words as it starts.
    pub progress: &'a dyn Fn(&str),
    /// Told which branches moved, as `(old, new)` shorthand names.
    pub on_renamed: &'a RenamedFn<'a>,
}

/// A blocker with its sentences.
fn blocker(code: &str, message: &str, action: &str) -> MigrationBlocker {
    MigrationBlocker { code: code.into(), message: message.into(), action: action.into() }
}

/// The blocker for a branch rename that a run or a stream update would meet.
pub fn run_active_blocker() -> MigrationBlocker {
    blocker(
        RUN_ACTIVE,
        "A run or a stream update is active.",
        "Wait until runs and updates end, then try again.",
    )
}

/// The blocker for a repository that has no author name or email, so the commit
/// of the copy cannot be made (SBM-FR-RHKT).
pub fn no_identity_blocker() -> MigrationBlocker {
    blocker(
        NO_IDENTITY,
        "Git has no author name or email.",
        "Set user.name and user.email in Git, then try again.",
    )
}

/// The blocker for a failure that no sentence of the author can fix.
pub fn failed(detail: &str) -> MigrationBlocker {
    // The detail names a path or a Git error, so it stays out of the sentence.
    // A test build keeps it, to name the step that failed.
    let message = if cfg!(test) {
        format!("The move of drafts to the synthesis branch stopped before it finished: {detail}")
    } else {
        "The move of drafts to the synthesis branch stopped before it finished.".to_string()
    };
    blocker(
        FAILED,
        &message,
        "Open the project again. The move continues from the step that stopped.",
    )
}

/// The path of a moved item inside the repository.
fn repo_path(offset: &Path, item: &str) -> String {
    let base = offset.join(".synthesis").join(item);
    base.to_string_lossy().replace('\\', "/")
}

/// Whether a repository-relative path belongs to the moved set of the project.
fn is_moved_path(offset: &Path, path: &str) -> bool {
    let legacy_ignore = repo_path(offset, ".gitignore");
    path == legacy_ignore
        || MOVED.iter().any(|item| {
            let moved = repo_path(offset, item);
            path == moved || path.strip_prefix(&moved).is_some_and(|rest| rest.starts_with('/'))
        })
}

/// Check that the migration can run now.
pub fn preflight(input: &Input<'_>) -> Result<(), MigrationBlocker> {
    match repo::readiness(input.author) {
        Readiness::Ready => {}
        Readiness::NoCommits => {
            return Err(blocker(
                NO_COMMITS,
                "The repository has no commit yet, so the synthesis branch cannot start.",
                "Make the first commit, then try again.",
            ))
        }
        Readiness::Bare | Readiness::NotARepository => {
            return Err(blocker(
                NO_COMMITS,
                "The project has no working tree for the synthesis branch.",
                "Open a project that has a working tree.",
            ))
        }
    }
    if input.author.head_detached().unwrap_or(false) {
        return Err(blocker(
            DETACHED_HEAD,
            "The checkout is on a commit and not on a branch.",
            "Check out a branch, then try again.",
        ));
    }
    if input.author.state() != RepositoryState::Clean {
        return Err(blocker(
            MERGE_IN_PROGRESS,
            "Git is in the middle of a merge, a rebase or a similar operation.",
            "Finish or stop it, then try again.",
        ));
    }
    // A journal that names the removal commit (SBM-FR-DUKG) leaves the moved
    // files as untracked copies that the cleanup step removes. They are not a
    // change to protect.
    if !journal_reached(input.content, input.journal, "remove_from_author_branch")
        && has_uncommitted_changes(input)
    {
        return Err(blocker(
            UNCOMMITTED_CHANGES,
            "Drafts, notes or settings under .synthesis have uncommitted changes.",
            "Commit or stash the changes under .synthesis, then try again.",
        ));
    }
    if input.run_active {
        return Err(run_active_blocker());
    }
    Ok(())
}

/// Whether a tracked change, or a not-ignored untracked path, stands under the
/// moved set. The ignore file that the project open wrote is none (SBM-FR-DHPO).
fn has_uncommitted_changes(input: &Input<'_>) -> bool {
    let mut options = git2::StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .include_unmodified(false);
    let Ok(statuses) = input.author.statuses(Some(&mut options)) else {
        return true;
    };
    let ignore_file = repo_path(input.offset, ".gitignore");
    let of_the_open = fsa::merge_gitignore("", fsa::REQUIRED_GITIGNORE_ENTRIES);
    let is_own = |entry: &git2::StatusEntry<'_>, path: &str| {
        entry.status() == git2::Status::WT_NEW
            && path == ignore_file
            && input
                .content
                .read_text(".synthesis/.gitignore")
                .is_ok_and(|text| text == of_the_open)
    };
    statuses.iter().any(|entry| {
        entry.path().is_ok_and(|path| is_moved_path(input.offset, path) && !is_own(&entry, path))
    })
}

/// Whether the content root still holds a moved item.
pub fn content_holds_moved_items(content: &RootFs) -> bool {
    MOVED.iter().any(|item| content.exists(format!(".synthesis/{item}")))
}

/// Run the migration. Each step reads the repository first, so a run that an
/// interruption cut short continues where it stopped.
pub fn migrate(input: &Input<'_>) -> Result<(), MigrationBlocker> {
    preflight(input)?;
    let access = input.content;
    let store_root = super::store_root_in(input.store_dir, input.offset);
    let store = access.rerooted(store_root);

    begin(input, "Renaming the stream branches");
    rename_refs(input).map_err(|e| failed(&e))?;
    complete(input, "rename_refs")?;

    begin(input, "Creating the synthesis branch");
    repo::create_orphan_branch(input.primary).map_err(|e| failed(&e))?;
    complete(input, "create_branch")?;

    begin(input, "Preparing the storage folder");
    let fs = access.access();
    repo::ensure_worktree(fs, input.primary, input.store_dir).map_err(|e| failed(&e))?;
    repo::ensure_dir(fs, store.path()).map_err(|e| failed(&e))?;
    complete(input, "add_worktree")?;

    begin(input, "Copying drafts, notes and settings");
    let copied = copy_moved_set(access, &store).map_err(|e| failed(&e))?;
    complete(input, "copy")?;

    begin(input, "Saving the copy on the synthesis branch");
    let store_repo = repo::open_store(input.store_dir).map_err(|e| failed(&e))?;
    crate::drafts::git_storage::ensure_git_files(&store).map_err(|e| failed(&e))?;
    // Another project of this repository can have held drafts in the same
    // worktree. The author did not share them, so this commit names the drafts of
    // this project alone.
    let shares = super::shares::Shares::of_project(input.offset);
    super::shares::commit_shared(&store_repo, &shares).map_err(|reason| {
        if reason == super::sync::REASON_NO_IDENTITY {
            no_identity_blocker()
        } else {
            failed(&reason)
        }
    })?;
    complete(input, "commit_store")?;

    begin(input, "Hiding the local storage folder");
    repo::settle_local_files(access, input.author, input.offset, repo::Settle::Replace)
        .map_err(|e| failed(&e))?;
    complete(input, "local_ignore")?;

    begin(input, "Removing the copies from your checkout");
    cleanup(input, &store, &copied).map_err(|e| failed(&e))?;
    complete(input, "cleanup")?;

    complete(input, JOURNAL_DONE)?;
    clear_journal(input.content, input.journal);
    Ok(())
}

/// Name the step that starts, in words, for the author.
fn begin(input: &Input<'_>, words: &str) {
    (input.progress)(words);
}

/// Record a step that completed. A write that fails stops the migration: the
/// next open then resumes from the step before it.
fn complete(input: &Input<'_>, key: &str) -> Result<(), MigrationBlocker> {
    // A resume runs each step again. It never moves the journal back, because the
    // place of an earlier run decides what the preflight checks (SBM-FR-DUKG).
    if key != JOURNAL_DONE && journal_reached(input.content, input.journal, key) {
        return Ok(());
    }
    write_journal(input.content, input.journal, key).map_err(|e| failed(&e))
}

fn write_journal(content: &RootFs, journal: &Path, key: &str) -> Result<(), String> {
    if let Some(parent) = journal.parent() {
        repo::ensure_dir(content.access(), parent)?;
    }
    let line = format!("{JOURNAL_STEP_KEY} = \"{key}\"\n");
    content.write_text_atomic(journal, &line).map_err(|e| format!("journal: {e}"))
}

fn clear_journal(content: &RootFs, journal: &Path) {
    let _ = content.access().delete_path(journal, false);
}

/// The step the journal names, when the journal exists.
fn journal_step(content: &RootFs, journal: &Path) -> Option<String> {
    let text = content.read_text(journal).ok()?;
    let value: toml::Value = toml::from_str(&text).ok()?;
    value.get(JOURNAL_STEP_KEY)?.as_str().map(str::to_string)
}

/// Whether the journal names `step` or a step after it.
fn journal_reached(content: &RootFs, journal: &Path, step: &str) -> bool {
    let Some(last) = journal_step(content, journal) else {
        return false;
    };
    if last == JOURNAL_DONE {
        return true;
    }
    let position = |key: &str| STEPS.iter().position(|candidate| *candidate == key);
    matches!((position(&last), position(step)), (Some(done), Some(wanted)) if done >= wanted)
}

/// Whether an interrupted migration is recorded: the journal exists and does
/// not name `done`. A journal that names `done` is a leftover and is removed.
pub fn resumable(content: &RootFs, journal: &Path) -> bool {
    match journal_step(content, journal) {
        Some(step) if step == JOURNAL_DONE => {
            clear_journal(content, journal);
            false
        }
        Some(_) => true,
        // A journal that cannot be read is still a record of a start.
        None => content.exists(journal),
    }
}

// ---------------------------------------------------------------------------
// Step 1: rename the refs
// ---------------------------------------------------------------------------

/// Move every branch under `synthesis/` to the same name under
/// `synthesis-work/`, and drop the remote-tracking refs of the old names.
fn rename_refs(input: &Input<'_>) -> Result<(), String> {
    rename_legacy_refs(input.primary, input.on_renamed)
}

/// The same rename, for a caller that has no migration input. The adoption of a
/// remote branch calls it before the fetch, because a ref under `synthesis/`
/// blocks the ref `synthesis`.
pub fn rename_legacy_refs(repo: &Repository, on_renamed: &RenamedFn<'_>) -> Result<(), String> {
    let legacy = repo.references_glob("refs/heads/synthesis/*").map_err(|e| e.to_string())?;
    let names: Vec<String> =
        legacy.filter_map(|reference| Some(reference.ok()?.name().ok()?.to_string())).collect();
    let outcome = names.iter().try_for_each(|old_ref| {
        let old = old_ref.trim_start_matches("refs/heads/");
        let new =
            format!("{}{}", super::WORK_PREFIX, old.trim_start_matches(super::LEGACY_WORK_PREFIX));
        rename_branch(repo, old, &new)
    });
    // Told also after a failure, so no record keeps the name of a branch that
    // moved before it.
    let renamed = moved_branches(repo)?;
    if !renamed.is_empty() {
        on_renamed(&renamed);
    }
    outcome?;
    drop_legacy_remote_refs(repo)
}

/// SBM-FR-OXTL: every branch under the work prefix whose old name is gone, as
/// `(old, new)`.
///
/// Read from the repository and not from the renames of this call: a call that
/// stopped between a rename and its records left no other trace of it. A record
/// that has the new name already does not change.
fn moved_branches(repo: &Repository) -> Result<Vec<(String, String)>, String> {
    let glob = format!("refs/heads/{}*", super::WORK_PREFIX);
    let found = repo.references_glob(&glob).map_err(|e| e.to_string())?;
    Ok(found
        .filter_map(|reference| {
            let name = reference.ok()?.name().ok()?.to_string();
            let new = name.strip_prefix("refs/heads/")?;
            let rest = new.strip_prefix(super::WORK_PREFIX)?;
            let old = format!("{}{rest}", super::LEGACY_WORK_PREFIX);
            let gone = repo.find_reference(&format!("refs/heads/{old}")).is_err();
            gone.then(|| (old, new.to_string()))
        })
        .collect())
}

/// Whether a local branch stands under `synthesis/`.
pub fn has_legacy_refs(repo: &Repository) -> bool {
    repo.references_glob("refs/heads/synthesis/*")
        .map(|mut found| found.next().is_some())
        .unwrap_or(false)
}

/// Remove the remote-tracking refs under `synthesis/`. They are a cache of the
/// remote, and they would block the remote-tracking ref `synthesis`.
fn drop_legacy_remote_refs(repo: &Repository) -> Result<(), String> {
    let found = repo.references_glob("refs/remotes/*/synthesis/*").map_err(|e| e.to_string())?;
    let names: Vec<String> =
        found.filter_map(|reference| Some(reference.ok()?.name().ok()?.to_string())).collect();
    for name in names {
        if let Ok(mut reference) = repo.find_reference(&name) {
            let _ = reference.delete();
        }
    }
    Ok(())
}

/// Rename a local branch, also where a worktree holds it checked out.
///
/// The new ref is made first and the old one is deleted last, so an
/// interruption leaves the branch under one name or both and never under none.
pub fn rename_branch(repo: &Repository, old: &str, new: &str) -> Result<(), String> {
    let old_ref = format!("refs/heads/{old}");
    let new_ref = format!("refs/heads/{new}");
    let Ok(existing) = repo.find_reference(&old_ref) else {
        return Ok(());
    };
    let oid = existing.target().ok_or_else(|| format!("{old} is not a direct branch"))?;
    match repo.find_reference(&new_ref) {
        Ok(found) if found.target() == Some(oid) => {}
        Ok(_) => return Err(format!("{new} exists and differs")),
        Err(_) => {
            repo.reference(&new_ref, oid, false, "synthesis: rename the branch")
                .map_err(|e| e.to_string())?;
        }
    }
    move_branch_config(repo, old, new);
    repoint_heads(repo, &old_ref, &new_ref)?;
    repo.find_reference(&old_ref)
        .and_then(|mut reference| reference.delete())
        .map_err(|e| e.to_string())
}

/// Copy the upstream settings of a branch to its new name.
fn move_branch_config(repo: &Repository, old: &str, new: &str) {
    let Ok(mut config) = repo.config() else {
        return;
    };
    for key in ["remote", "merge"] {
        let from = format!("branch.{old}.{key}");
        if let Ok(value) = config.get_string(&from) {
            let _ = config.set_str(&format!("branch.{new}.{key}"), &value);
            let _ = config.remove(&from);
        }
    }
}

/// Point every worktree that stands on `old_ref` at `new_ref`.
fn repoint_heads(repo: &Repository, old_ref: &str, new_ref: &str) -> Result<(), String> {
    let primary_on_old = repo
        .find_reference("HEAD")
        .ok()
        .and_then(|head| head.symbolic_target().ok().flatten().map(str::to_string))
        .is_some_and(|target| target == old_ref);
    if primary_on_old && !repo.is_worktree() {
        repo.set_head(new_ref).map_err(|e| e.to_string())?;
    }
    let linked = repo.worktrees().map_err(|e| e.to_string())?;
    for name in linked.iter().filter_map(|name| name.ok().flatten()) {
        let admin = repo.commondir().join("worktrees").join(name);
        let access =
            fsa::FsAccess::builder().allow_root(&admin).build().map_err(|e| e.to_string())?;
        let head = admin.join("HEAD");
        let Ok(text) = access.read_text(&head) else {
            continue;
        };
        if text.trim() == format!("ref: {old_ref}") {
            access
                .write_text_atomic(&head, &format!("ref: {new_ref}\n"))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Step 4: copy
// ---------------------------------------------------------------------------

/// One file copied, with the path of its source and of its copy.
#[derive(Clone, Debug)]
pub struct Copied {
    pub source: PathBuf,
    pub copy: PathBuf,
}

/// Copy every moved item from the content root into the store, and check each
/// file by its hash.
pub fn copy_moved_set(content: &RootFs, store: &RootFs) -> Result<Vec<Copied>, String> {
    let mut copied = Vec::new();
    for item in MOVED {
        let rel = format!(".synthesis/{item}");
        let source = content.path().join(&rel);
        if !content.exists(&source) {
            continue;
        }
        copy_entry(content, store, &source, &store.path().join(&rel), &mut copied)?;
    }
    for entry in &copied {
        let from = content.sha256_file(&entry.source).map_err(|e| e.to_string())?;
        let to = store.sha256_file(&entry.copy).map_err(|e| e.to_string())?;
        if from != to {
            return Err("a copied file differs from its source".to_string());
        }
    }
    Ok(copied)
}

fn copy_entry(
    content: &RootFs,
    store: &RootFs,
    source: &Path,
    dest: &Path,
    copied: &mut Vec<Copied>,
) -> Result<(), String> {
    let info = content.file_info(source).map_err(|e| e.to_string())?;
    match info.kind {
        EntryKind::Dir => {
            repo::ensure_dir(store.access(), dest)?;
            for child in content.list_dir(source).map_err(|e| e.to_string())? {
                copy_entry(
                    content,
                    store,
                    &source.join(&child.name),
                    &dest.join(&child.name),
                    copied,
                )?;
            }
            Ok(())
        }
        EntryKind::File => {
            let bytes = content.read_bytes(source).map_err(|e| e.to_string())?;
            store.write_bytes_atomic(dest, &bytes).map_err(|e| e.to_string())?;
            copied.push(Copied { source: source.to_path_buf(), copy: dest.to_path_buf() });
            Ok(())
        }
        // A link or a device holds no draft data the application wrote.
        EntryKind::Symlink | EntryKind::Other => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// Step 7: clean up
// ---------------------------------------------------------------------------

/// Delete each verified copy from the content root. A file that the author's
/// index holds stays, so the checkout shows no change. A file that changed after
/// the copy stays too.
fn cleanup(input: &Input<'_>, store: &RootFs, copied: &[Copied]) -> Result<(), String> {
    let content = input.content;
    let mut index = input.author.index().map_err(|e| format!("index: {e}"))?;
    index.read(false).map_err(|e| format!("index: {e}"))?;
    for entry in copied {
        let relative = entry.source.strip_prefix(content.path()).unwrap_or(&entry.source);
        if repo::index_holds(&index, &input.offset.join(relative)) {
            continue;
        }
        // The two Git files of the drafts root are written again on the branch
        // by the application, so their bytes may differ from the source.
        let regenerated = entry
            .source
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == "drafts")
            && entry.source.file_name().is_some_and(|n| n == ".gitignore" || n == ".gitattributes");
        let same = regenerated
            || match (content.sha256_file(&entry.source), store.sha256_file(&entry.copy)) {
                (Ok(from), Ok(to)) => from == to,
                _ => false,
            };
        if same {
            let _ = content.access().delete_path(&entry.source, false);
        }
    }
    for item in MOVED {
        let dir = content.path().join(format!(".synthesis/{item}"));
        remove_empty_dirs(content, &dir);
    }
    Ok(())
}

/// Remove a directory tree that holds no file.
fn remove_empty_dirs(content: &RootFs, dir: &Path) -> bool {
    let Ok(children) = content.list_dir(dir) else {
        return false;
    };
    let mut empty = true;
    for child in children {
        let path = dir.join(&child.name);
        if child.kind == EntryKind::Dir && remove_empty_dirs(content, &path) {
            continue;
        }
        empty = false;
    }
    if empty {
        let _ = content.access().delete_path(dir, true);
    }
    empty
}

/// The name Git registers the hidden worktree under, for a caller that lists
/// worktrees.
pub fn registration_name() -> &'static str {
    WORKTREE_NAME
}

#[cfg(test)]
pub(crate) mod tests;
