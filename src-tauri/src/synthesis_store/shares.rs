//! The commit that keeps unfinished tasks on the machine.
//!
//! Notes and settings are committed after each save. The content of a task is
//! committed only when the author shared it with a decision (SBY-FR-XOMT). Until
//! then the task is **held**: it is complete on disk and it is in no commit.
//! The stored proof of delivery of a task is the exception: the host writes
//! it, so it needs no share (SBY-FR-SCLF).
//!
//! The functions here read the hidden worktree against the tip of the branch
//! and choose the paths. The background thread of [`super::sync`] chooses the
//! moment.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use git2::{IndexEntry, ObjectType, Oid, Repository, RepositoryState, Status};

use super::conflicts::arrive::Mark;
use super::sync::{CommitOutcome, REASON_MERGE, REASON_NO_IDENTITY};
use crate::tasks::is_task_event_rel;
use crate::tasks::proof::{PROOF_PAGE_FILE, PROOF_RECORD_FILE};

/// The record of a task, relative to its folder.
const RECORD: &str = "draft.toml";

/// The tasks root of a project, with the separator that follows it.
const TASKS_ROOT: &str = ".synthesis/drafts/";

/// The tasks that the next commit shares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shares {
    ids: BTreeSet<String>,
    /// The tasks roots of the projects whose every task is shared.
    roots: BTreeSet<String>,
    all: bool,
    /// The tasks that cannot be shared now.
    except: BTreeSet<String>,
}

/// What decisions wait for, until a commit has it. The join can make that commit before
/// the background thread hears of the decision, so it is no part of a message.
#[derive(Default)]
struct Pending {
    /// The files of such a task differ from the branch for a moment, and the task is not
    /// held (CFR-FR-SEBT).
    tasks: BTreeSet<String>,
    /// The lines for the message of the commit (CFR-FR-CNTL), by hidden worktree.
    marks: BTreeSet<(PathBuf, Mark)>,
}

static PENDING: Mutex<Pending> =
    Mutex::new(Pending { tasks: BTreeSet::new(), marks: BTreeSet::new() });

fn pending() -> MutexGuard<'static, Pending> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn place_of(repo: &Repository) -> PathBuf {
    repo.workdir().unwrap_or(repo.path()).to_path_buf()
}

/// A decision goes into the next commit: its task, and its mark. Answers whether the task
/// is new there.
pub fn begin_share(repo: &Repository, task: Option<&str>, mark: Option<&Mark>) -> bool {
    let mut pending = pending();
    pending.marks.extend(mark.map(|mark| (place_of(repo), mark.clone())));
    task.is_some_and(|task| pending.tasks.insert(task.to_string()))
}

/// The decision was not written, so its task is shared by nobody.
pub fn forget_share(task: &str) {
    pending().tasks.remove(task);
}

/// The decision was not written, or the author took it back before its commit.
pub fn forget_mark(repo: &Repository, mark: &Mark) {
    pending().marks.remove(&(place_of(repo), mark.clone()));
}

/// Whether a decision shares the task with the next commit.
pub fn is_sharing(id: &str) -> bool {
    pending().tasks.contains(id)
}

impl Shares {
    /// Leave these tasks out of the share.
    pub fn without(mut self, ids: BTreeSet<String>) -> Shares {
        self.except.extend(ids);
        self
    }

    /// Whether a task is shared.
    pub fn any_task(&self) -> bool {
        self.all || !self.ids.is_empty() || !self.roots.is_empty()
    }

    /// Share one task.
    pub fn add(&mut self, id: String) {
        self.ids.insert(id);
    }

    /// Share every held task.
    pub fn add_all(&mut self) {
        self.all = true;
    }

    /// Share every task of the project at `offset` in the repository.
    pub fn of_project(offset: &Path) -> Shares {
        let root = offset.join(TASKS_ROOT).to_string_lossy().replace('\\', "/");
        Shares { roots: BTreeSet::from([root]), ..Shares::default() }
    }

    pub fn holds(&self, id: &str, dir: &str) -> bool {
        !self.except.contains(id)
            && (self.all
                || self.ids.contains(id)
                || self.roots.iter().any(|root| dir.starts_with(root)))
    }
}

/// What one commit pass did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pass {
    pub outcome: CommitOutcome,
    /// The tasks that are still held after it.
    pub held: BTreeSet<String>,
}

/// What a repository-relative path of the hidden worktree is.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::synthesis_store) enum Place<'a> {
    /// A file inside the folder of a task: the id, the folder, and the path
    /// inside it.
    Task { id: &'a str, dir: &'a str, rel: &'a str },
    /// A file of the author under a tasks root, which no commit names.
    Stray,
    /// A note, a setting, or a Git file of a tasks root. It needs no share.
    Free,
}

/// Read a path. The project can stand in a folder of the repository, so the
/// tasks root is looked for at each segment.
pub(in crate::synthesis_store) fn place(path: &str) -> Place<'_> {
    let start = if path.starts_with(TASKS_ROOT) {
        TASKS_ROOT.len()
    } else {
        match path.find(&format!("/{TASKS_ROOT}")) {
            Some(at) => at + 1 + TASKS_ROOT.len(),
            None => return Place::Free,
        }
    };
    let mut from = start;
    while let Some(length) = path[from..].find('/') {
        let segment = &path[from..from + length];
        if is_generated_id(segment) {
            let end = from + length;
            return Place::Task { id: segment, dir: &path[..end], rel: &path[end + 1..] };
        }
        from += length + 1;
    }
    if is_task_event_rel(&path[start..], "", false) {
        Place::Free
    } else {
        Place::Stray
    }
}

/// Whether a folder name has the shape of a generated task id, 11, 4, and 8
/// hexadecimal digits. The ignore rules of the tasks root use the same shape,
/// so a tasks folder with a name of the author is not taken for a task.
fn is_generated_id(name: &str) -> bool {
    let parts: Vec<&str> = name.split('-').collect();
    parts.iter().map(|part| part.len()).eq([11, 4, 8])
        && parts.iter().all(|part| part.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Whether a path is a file that an atomic write is about to rename.
fn is_temporary(path: &str) -> bool {
    crate::scanning::is_atomic_tmp_name(path.rsplit('/').next().unwrap_or(path))
}

/// Stage a file, unless it went away since the status was read. The next pass
/// then sees the deletion.
fn add_present(index: &mut git2::Index, path: &str) -> Result<(), git2::Error> {
    match index.add_path(Path::new(path)) {
        Err(e) if e.code() == git2::ErrorCode::NotFound => Ok(()),
        other => other,
    }
}

/// Whether a file inside a task's folder is committed task storage.
pub(in crate::synthesis_store) fn is_public(id: &str, rel: &str) -> bool {
    is_task_event_rel(&format!("{id}/{rel}"), id, false)
}

/// SBY-FR-SCLF: whether a file inside a task's folder is the stored proof,
/// which holds no text of the author.
fn is_stored_proof(rel: &str) -> bool {
    rel == PROOF_PAGE_FILE || rel == PROOF_RECORD_FILE
}

/// A task as the tip of the branch holds it.
#[derive(Default)]
struct Tip {
    dir: String,
    files: BTreeMap<String, IndexEntry>,
}

/// The changes of one task on disk against the tip, by folder.
type Changes = BTreeMap<String, Vec<(String, bool)>>;

/// Commit what needs no share, and the tasks of `shares`.
///
/// The index is that of the hidden worktree, which no checkout of the author
/// shares. It starts from the tip each time, so a pass that stopped leaves
/// nothing staged for the next one.
pub fn commit_shared(repo: &Repository, shares: &Shares) -> Result<Pass, String> {
    if repo.state() != RepositoryState::Clean {
        return Err(REASON_MERGE.to_string());
    }
    let text = |step: &'static str| move |e: git2::Error| format!("{step}: {:?}", e.code());
    let signature = repo.signature().map_err(|_| REASON_NO_IDENTITY.to_string())?;
    let parent = repo.head().and_then(|head| head.peel_to_commit()).map_err(text("tip"))?;
    let parent_tree = parent.tree().map_err(text("tip"))?;
    let mut index = repo.index().map_err(text("index"))?;
    index.read(false).map_err(text("index"))?;
    // The index usually equals the tip. Then its file times stay, and the
    // status below reads only the files that changed.
    if index.write_tree().ok() != Some(parent_tree.id()) {
        index.read_tree(&parent_tree).map_err(text("index"))?;
        index.write().map_err(text("index"))?;
    }

    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    options.update_index(true);
    let statuses = repo.statuses(Some(&mut options)).map_err(text("status"))?;
    let changed: Vec<(String, bool)> = statuses
        .iter()
        .filter_map(|entry| {
            let deleted = entry.status().contains(Status::WT_DELETED);
            Some((entry.path().ok()?.to_string(), deleted))
        })
        .collect();
    drop(statuses);

    let mut tips: BTreeMap<String, Tip> = BTreeMap::new();
    let mut private = Vec::new();
    for entry in index.iter() {
        let Ok(path) = String::from_utf8(entry.path.clone()) else {
            continue;
        };
        if let Place::Task { id, dir, rel } = place(&path) {
            if is_public(id, rel) {
                let tip = tips.entry(id.to_string()).or_default();
                tip.dir = dir.to_string();
                tip.files.insert(rel.to_string(), entry);
            } else {
                private.push(path);
            }
        }
    }
    // SBY-FR-VCTH: a private file that an earlier commit tracked leaves the
    // branch and stays on disk.
    for path in &private {
        index.remove_path(Path::new(path)).map_err(text("untrack"))?;
    }

    let mut tasks: BTreeMap<String, Changes> = BTreeMap::new();
    for (path, deleted) in &changed {
        match place(path) {
            Place::Free if is_temporary(path) => {}
            Place::Free if *deleted => {
                index.remove_path(Path::new(path)).map_err(text("stage"))?;
            }
            Place::Free => {
                add_present(&mut index, path).map_err(text("stage"))?;
            }
            Place::Task { id, dir, rel } if is_public(id, rel) => {
                let changes = tasks.entry(id.to_string()).or_default();
                changes.entry(dir.to_string()).or_default().push((rel.to_string(), *deleted));
            }
            Place::Task { .. } | Place::Stray => {}
        }
    }

    let mut held = BTreeSet::new();
    for (id, changes) in &tasks {
        let shared = changes.keys().any(|dir| shares.holds(id, dir));
        let step = step_of(repo, tips.get(id), changes, shared);
        if apply(&mut index, tips.get(id), &step).map_err(text("stage"))? {
            held.insert(id.clone());
        }
        if tips.contains_key(id) {
            stage_proof(&mut index, changes).map_err(text("stage"))?;
        }
    }

    index.write().map_err(text("index"))?;
    let tree_id = index.write_tree().map_err(text("tree"))?;
    let is_done = |id: &String| shares.all || shares.ids.contains(id);
    // The author put a file back before its commit, so no decision about it is left.
    let settle_marks = |done: &[Mark]| {
        let here = place_of(repo);
        let waits = |mark: &Mark| {
            matches!(place(&format!("{}/", mark.path)), Place::Task { .. }) && !done.contains(mark)
        };
        pending().marks.retain(|(place, mark)| *place != here || waits(mark));
    };
    if tree_id == parent_tree.id() {
        pending().tasks.retain(|id| !is_done(id));
        settle_marks(&[]);
        return Ok(Pass { outcome: CommitOutcome::Nothing, held });
    }
    let tree = repo.find_tree(tree_id).map_err(text("tree"))?;
    let paths: Vec<PathBuf> = repo
        .diff_tree_to_tree(Some(&parent_tree), Some(&tree), None)
        .map(|diff| {
            let of = |delta: git2::DiffDelta<'_>| {
                delta.new_file().path().or(delta.old_file().path()).map(Path::to_path_buf)
            };
            diff.deltas().filter_map(of).collect()
        })
        .unwrap_or_default();
    let count = paths.len();
    let here = place_of(repo);
    let is_in = |mark: &Mark| paths.iter().any(|path| path.starts_with(&mark.path));
    let marks: Vec<Mark> = pending()
        .marks
        .iter()
        .filter(|(place, mark)| *place == here && is_in(mark))
        .map(|(_, mark)| mark.clone())
        .collect();
    let mut message = format!("synthesis: update {count} files");
    if !marks.is_empty() {
        let lines: Vec<String> = marks.iter().map(Mark::line).collect();
        message = format!("{message}\n\n{}", lines.join("\n"));
    }
    repo.commit(Some("HEAD"), &signature, &signature, &message, &tree, &[&parent])
        .map_err(text("commit"))?;
    pending().tasks.retain(|id| !is_done(id));
    settle_marks(&marks);
    Ok(Pass { outcome: CommitOutcome::Committed, held })
}

/// What the commit does with one changed task.
#[derive(Default)]
struct Step {
    /// The task leaves the place that the tip has for it.
    drop_tip: bool,
    /// The files that go in from disk, with their folder.
    from_disk: Option<(String, Vec<String>)>,
    /// Whether the author shared the task, so that new content may go in.
    shared: bool,
    /// The folder that takes the content of the tip.
    tip_to: Option<String>,
    /// The task differs from the branch after the commit.
    holds: bool,
}

fn step_of(repo: &Repository, tip: Option<&Tip>, changes: &Changes, shared: bool) -> Step {
    let empty = Tip::default();
    let tip = tip.unwrap_or(&empty);
    // The files on disk, by folder: those of the tip that are not deleted, and
    // the new ones.
    let mut disk: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    if !tip.dir.is_empty() {
        disk.insert(&tip.dir, tip.files.keys().map(String::as_str).collect());
    }
    for (dir, files) in changes {
        let present = disk.entry(dir).or_default();
        for (rel, deleted) in files {
            if *deleted {
                present.remove(rel.as_str());
            } else {
                present.insert(rel);
            }
        }
    }
    disk.retain(|_, files| !files.is_empty());
    if disk.is_empty() {
        // SBY-FR-PJNA: the task is deleted.
        return Step { drop_tip: true, ..Step::default() };
    }
    let at_tip = disk.get_key_value(tip.dir.as_str()).filter(|(_, files)| files.contains(RECORD));
    let place = at_tip.or_else(|| disk.iter().find(|(_, files)| files.contains(RECORD)));
    let Some((dir, files)) = place else {
        // No record: the task is not whole, so nothing of it moves.
        return Step { holds: true, ..Step::default() };
    };
    let take_disk = Step {
        drop_tip: true,
        from_disk: Some((dir.to_string(), files.iter().map(|rel| rel.to_string()).collect())),
        shared,
        ..Step::default()
    };
    if shared {
        return take_disk;
    }
    if tip.files.is_empty() {
        return Step { holds: true, ..Step::default() };
    }
    let known: BTreeSet<Oid> = tip.files.values().map(|entry| entry.id).collect();
    let is_changed = |rel: &str| {
        *dir != tip.dir
            || changes.get(*dir).is_some_and(|files| files.iter().any(|(name, _)| name == rel))
    };
    let brings_content = files.iter().any(|rel| {
        *rel != RECORD
            && !is_stored_proof(rel)
            && is_changed(rel)
            && !holds_content(repo, &format!("{dir}/{rel}"), &known)
    });
    if !brings_content {
        return take_disk;
    }
    if *dir != tip.dir {
        // SBY-FR-PJNA: the move is shared and the new text is not.
        return Step {
            drop_tip: true,
            tip_to: Some(dir.to_string()),
            holds: true,
            ..Step::default()
        };
    }
    Step { holds: true, ..Step::default() }
}

/// Whether the content of a file is one that the tip has for the task. A file
/// that cannot be read counts as new content, so it is held.
fn holds_content(repo: &Repository, path: &str, known: &BTreeSet<Oid>) -> bool {
    let Some(workdir) = repo.workdir() else {
        return false;
    };
    Oid::hash_file(ObjectType::Blob, workdir.join(path)).is_ok_and(|id| known.contains(&id))
}

/// Bring the entries of one task to what the step says. Returns whether the
/// task is held after it.
///
/// The author can type between the status and this moment. So for a task that
/// is not shared, each staged file is compared with the tip once more, and new
/// content puts the entries of the tip back.
fn apply(index: &mut git2::Index, tip: Option<&Tip>, step: &Step) -> Result<bool, git2::Error> {
    let none = Tip::default();
    let tip = tip.unwrap_or(&none);
    if step.drop_tip {
        for rel in tip.files.keys() {
            index.remove_path(Path::new(&format!("{}/{rel}", tip.dir)))?;
        }
    }
    if let Some(dir) = &step.tip_to {
        put_tip(index, tip, dir)?;
    }
    let Some((dir, files)) = &step.from_disk else {
        return Ok(step.holds);
    };
    for rel in files {
        add_present(index, &format!("{dir}/{rel}"))?;
    }
    if step.shared {
        return Ok(false);
    }
    let known: BTreeSet<Oid> = tip.files.values().map(|entry| entry.id).collect();
    let is_new = |rel: &String| {
        let entry = index.get_path(Path::new(&format!("{dir}/{rel}")), 0);
        rel != RECORD
            && !is_stored_proof(rel)
            && entry.is_some_and(|entry| !known.contains(&entry.id))
    };
    if !files.iter().any(is_new) {
        return Ok(false);
    }
    for rel in files {
        index.remove_path(Path::new(&format!("{dir}/{rel}")))?;
    }
    put_tip(index, tip, dir)?;
    Ok(true)
}

/// SBY-FR-SCLF: stage the changes of the stored proof of a task that the tip
/// holds, also while the task is held. Nothing else of the task goes with
/// them.
fn stage_proof(index: &mut git2::Index, changes: &Changes) -> Result<(), git2::Error> {
    for (dir, files) in changes {
        // The folder that the task has in this commit.
        if index.get_path(Path::new(&format!("{dir}/{RECORD}")), 0).is_none() {
            continue;
        }
        for (rel, deleted) in files.iter().filter(|(rel, _)| is_stored_proof(rel)) {
            let path = format!("{dir}/{rel}");
            if *deleted {
                index.remove_path(Path::new(&path))?;
            } else {
                add_present(index, &path)?;
            }
        }
    }
    Ok(())
}

/// Put the content of the tip in `dir`.
fn put_tip(index: &mut git2::Index, tip: &Tip, dir: &str) -> Result<(), git2::Error> {
    for (rel, entry) in &tip.files {
        let mut moved = copy_of(entry);
        moved.path = format!("{dir}/{rel}").into_bytes();
        index.add(&moved)?;
    }
    Ok(())
}

/// The content and the mode of an entry, without the file times of its place.
fn copy_of(entry: &IndexEntry) -> IndexEntry {
    IndexEntry {
        ctime: git2::IndexTime::new(0, 0),
        mtime: git2::IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode: entry.mode,
        uid: 0,
        gid: 0,
        file_size: 0,
        id: entry.id,
        flags: 0,
        flags_extended: 0,
        path: Vec::new(),
    }
}

/// Whether a file of the hidden worktree belongs to a task of `held`.
pub fn is_held(path: &Path, held: &BTreeSet<String>) -> bool {
    let id = |path: &str| match place(path) {
        Place::Task { id, .. } => Some(id.to_string()),
        _ => None,
    };
    path.to_str().and_then(|path| id(&path.replace('\\', "/"))).is_some_and(|id| held.contains(&id))
}

/// The tasks of `held` that a join changes (SBY-FR-LEGR).
pub fn touched(changed: &git2::Diff<'_>, held: &BTreeSet<String>) -> BTreeSet<String> {
    let of = |file: git2::DiffFile<'_>| match place(file.path()?.to_str()?) {
        Place::Task { id, .. } => held.get(id).cloned(),
        _ => None,
    };
    changed.deltas().flat_map(|d| [of(d.old_file()), of(d.new_file())]).flatten().collect()
}

#[cfg(test)]
mod tests;
