//! The command surface of task storage, and the readers it answers from
//! (`DRS-task-storage.md`).

use super::*;
use crate::git::write_guard::off_main::{in_sequence, project_store, run_write, synthesis_root};
use crate::project_scope::events::EmitToProject;
use crate::project_scope::ProjectStores;

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_tasks(
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<TaskHierarchy, String> {
    let root = project.require_synthesis_root()?;
    let (mut hierarchy, repaired) = list_tasks_reporting(&root);
    attach_graduation(&app, &mut hierarchy.tasks);
    // DRS-FR-PXHW: the publication stores are in the repository machine store
    // (DRS-FR-EJBM). A store that cannot be resolved costs every row its
    // marker and fails nothing else in the listing.
    if !attach_publication_from(&root, project.require_store(), &mut hierarchy.tasks) {
        crate::logging::log_warn(
            &app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "task publication stores unavailable",
            crate::log_fields! { "tasks" => hierarchy.tasks.len() },
        );
    }
    // DRS-FR-PXHW: a publication store that does not parse costs its row the
    // publication marker and nothing else. Ids alone, for the reason below.
    let unreadable: Vec<&str> = hierarchy
        .tasks
        .iter()
        .filter(|d| d.publication_unreadable)
        .map(|d| d.id.as_str())
        .collect();
    if !unreadable.is_empty() {
        crate::logging::log_warn(
            &app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "task publication store unreadable",
            crate::log_fields! { "tasks" => unreadable.len(), "ids" => unreadable.join(",") },
        );
    }
    // DRS-FR-37: a repair changes what the author sees — a folder they never
    // made stops being in their tree — so it is worth an explanation in the one
    // place they would look for one. Silent on the ordinary path, where nothing
    // was misplaced. Ids alone: a task's id is opaque and a comment log's
    // contents are the author's, so neither the storage nor a line of it is
    // named here.
    if !repaired.is_empty() {
        crate::logging::log_info(
            &app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "misplaced task storage reunited with its task",
            crate::log_fields! { "tasks" => repaired.len(), "ids" => repaired.join(",") },
        );
    }
    Ok(hierarchy)
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn create_task<R: tauri::Runtime>(
    name: Option<String>,
    folder: Option<String>,
    follows_run_id: Option<String>,
    app: tauri::AppHandle<R>,
) -> Result<TaskCreated, String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    run_write(app, "create_task", move |app| {
        let root = synthesis_root(&app)?;
        let _sequence = in_sequence();
        let created = create_task_following(
            &root,
            name.as_deref(),
            folder.as_deref(),
            follows_run_id.as_deref(),
        )?;
        if let Some(run_id) = &created.task.follows_run_id {
            crate::logging::log_info(
                &app,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend],
                "task created to follow a run",
                crate::log_fields! { "task_id" => created.task.id.clone(), "run_id" => run_id.clone() },
            );
        }
        announce(&app, TaskChange::to(&created.task.id, vec![created.file.clone()]));
        // DHS-FR-22 is deliberately silent here: creating a task settles no version
        // (DHS-FR-07), so there is no entry for a surface to hear about and an event
        // saying otherwise would have every open rail re-read for nothing.
        Ok(created)
    })
    .await
}

// ---------------------------------------------------------------------------
// The organisation of the tasks root (DRP-FR-22 … DRP-FR-28)
//
// None of these five reaches inside a task: they address the author's
// organising directories under `.synthesis/drafts/` and are invoked by the
// Tasks panel. No operation anywhere reaches inside one either (DRS-FR-13).
// ---------------------------------------------------------------------------

/// Announce a change to the organisation of the tasks root (DRS-FR-22).
///
/// Deliberately not [`announce`]: no task's file set and no task file's
/// contents changed, so there is nothing for the BM25 indexer to reconcile
/// (DRS-FR-32) — a task carries its whole directory with it, and every path
/// inside it is task-relative and therefore unmoved.
pub(super) fn announce_organisation<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let _ = app.emit_project(TASKS_CHANGED, ());
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn create_tasks_folder<R: tauri::Runtime>(
    parent: String,
    name: String,
    app: tauri::AppHandle<R>,
) -> Result<TaskFolder, String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    run_write(app, "create_tasks_folder", move |app| {
        let root = synthesis_root(&app)?;
        let _sequence = in_sequence();
        let folder = create_tasks_folder_impl(&root, &parent, &name)?;
        crate::logging::log_info(
            &app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "tasks folder created",
            crate::log_fields! { "path" => folder.path.clone() },
        );
        announce_organisation(&app);
        Ok(folder)
    })
    .await
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn rename_tasks_folder<R: tauri::Runtime>(
    path: String,
    name: String,
    app: tauri::AppHandle<R>,
) -> Result<TaskFolder, String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    run_write(app, "rename_tasks_folder", move |app| {
        let root = synthesis_root(&app)?;
        let _sequence = in_sequence();
        let folder = rename_tasks_folder_impl(&root, &path, &name)?;
        crate::logging::log_info(
            &app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "tasks folder renamed",
            crate::log_fields! { "from" => path, "to" => folder.path.clone() },
        );
        announce_organisation(&app);
        Ok(folder)
    })
    .await
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn delete_tasks_folder<R: tauri::Runtime>(
    path: String,
    app: tauri::AppHandle<R>,
) -> Result<(), String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    run_write(app, "delete_tasks_folder", move |app| {
        let root = synthesis_root(&app)?;
        let _sequence = in_sequence();
        // DRS-FR-22: a command that fails emits nothing, so the event never
        // announces a change that did not land. The partial result DRS-FR-31 leaves
        // possible on an I/O failure is not lost by that: the Tasks panel re-lists
        // after a failed operation as surely as after a successful one
        // (`../../specifications/ui/DRP-tasks-panel.md` DRP-FR-32), so the tree it
        // shows is what is on disk rather than what was attempted.
        match delete_tasks_folder_impl(&root, &path) {
            Ok(()) => {
                crate::logging::log_info(
                    &app,
                    &crate::logging::BUFFER,
                    &[crate::logging::Domain::Backend],
                    "tasks folder deleted, children reparented",
                    crate::log_fields! { "path" => path },
                );
                announce_organisation(&app);
                Ok(())
            }
            Err(e) => {
                crate::logging::log_warn(
                    &app,
                    &crate::logging::BUFFER,
                    &[crate::logging::Domain::Backend],
                    "tasks folder could not be deleted",
                    crate::log_fields! { "path" => path, "reason" => e.clone() },
                );
                Err(e)
            }
        }
    })
    .await
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn move_task_to_folder<R: tauri::Runtime>(
    task_id: String,
    folder: String,
    app: tauri::AppHandle<R>,
) -> Result<TaskSummary, String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    run_write(app, "move_task_to_folder", move |app| {
        let root = synthesis_root(&app)?;
        let _sequence = in_sequence();
        // DRS-FR-QPSC: a GitHub-shadow task refuses every write with its own
        // reason, whatever its status — so this guard runs before the lock.
        require_not_github_shadow(&root, &task_id)?;
        // DRS-FR-19 / DRS-FR-20: a task a graduation holds, or has already
        // graduated, changes in no way — not the record, not the prompt, not a byte
        // under its folder — and nothing is emitted for a call that landed nowhere.
        crate::graduation::require_unlocked_task(&app, &task_id)?;
        let summary = move_task_to_folder_impl(&root, &task_id, &folder)?;
        crate::logging::log_info(
            &app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "task filed in another folder",
            crate::log_fields! { "task_id" => task_id, "folder" => folder },
        );
        announce_organisation(&app);
        Ok(summary)
    })
    .await
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn move_tasks_folder<R: tauri::Runtime>(
    path: String,
    destination: String,
    app: tauri::AppHandle<R>,
) -> Result<TaskFolder, String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    run_write(app, "move_tasks_folder", move |app| {
        let root = synthesis_root(&app)?;
        let _sequence = in_sequence();
        let folder = move_tasks_folder_impl(&root, &path, &destination)?;
        crate::logging::log_info(
            &app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "tasks folder moved",
            crate::log_fields! { "from" => path, "to" => folder.path.clone() },
        );
        announce_organisation(&app);
        Ok(folder)
    })
    .await
}

/// DRS-FR-17: the panel's text filter, which is the one operation it makes that
/// reads a task's files.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn search_tasks(
    text: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<TaskMatch>, String> {
    let root = project.require_synthesis_root()?;
    Ok(search_tasks_impl(&root, &text))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn open_task(
    id: String,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<TaskRecord, String> {
    let root = project.require_synthesis_root()?;
    let mut record = open_task_impl(&root, &id)?;
    resolve_graduated_status(&app, &mut record);
    Ok(record)
}

/// DRS-FR-18 / DRS-FR-KQTW: give every row the run the queue holds for it, and
/// resolve the status it reports, from **one** queue read for the whole list.
///
/// The relationship is reported rather than owned — nothing about the run is
/// written into the task, so what a surface shows cannot fall out of step with
/// what the queue holds. The two answers are taken together here so that every
/// reader of a task's status reaches it by one route: a surface that read the
/// stored status instead would go on filing a released task as `graduated`
/// long after the panel and the task's own tab had stopped.
///
/// A project with no queue to read leaves every row exactly as the walk found
/// it, which is the same answer a project with an empty queue gives.
pub(crate) fn attach_graduation<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    tasks: &mut [TaskSummary],
) {
    let Some(queue) = crate::graduation::project_queue(app) else {
        return;
    };
    for summary in tasks.iter_mut() {
        summary.graduation = crate::graduation::task_graduation(&queue, &summary.id);
        summary.status =
            resolved_status(&queue, &summary.id, summary.status, summary.github_issue.is_some());
    }
}

/// DRS-FR-KQTW: the status a task **reports**, resolved against the queue.
///
/// The resolution runs in **both** directions, because the stored record and the
/// runs can disagree either way. It reads `active` in place of a stored
/// `graduated` no run holds any more; and it reads `graduated` in place of a
/// stored `active` or `archived` where a run does hold it, which is the state an
/// implementation-only restart leaves behind — such a run is enqueued past the
/// specification publication boundary without a transition, so nothing calls
/// `set_task_graduated` for it and the record it was restarted over may have
/// been normalised to `active` in the meantime (DRS-FR-SLFN,
/// per `GSU-graduation-start.md` GSU-FR-IRAC).
///
/// A one-way resolution would leave that task reporting `active` while every
/// write against it is refused, which is the disagreement DRS-FR-19 exists to
/// prevent.
/// DRS-FR-KQTW: the resolution of [`resolved_status`], reachable from a test
/// that holds a queue rather than a running application.
#[cfg(test)]
pub fn resolved_status_for_test(
    queue: &crate::graduation::GraduationQueue,
    task_id: &str,
    stored: TaskStatus,
) -> TaskStatus {
    resolved_status(queue, task_id, stored, false)
}

/// DRS-FR-EZDB: [`resolved_status`] for a GitHub-shadow task, reachable from
/// a test that holds a queue rather than a running application.
#[cfg(test)]
pub fn resolved_shadow_status_for_test(
    queue: &crate::graduation::GraduationQueue,
    task_id: &str,
    stored: TaskStatus,
) -> TaskStatus {
    resolved_status(queue, task_id, stored, true)
}

/// `shadow` says the task carries a GitHub issue link (DRS-FR-XDWS). Such a
/// task reports `graduated` while a committed run stands and `github_shadow`
/// otherwise — never `active` (DRS-FR-EZDB).
pub(super) fn resolved_status(
    queue: &crate::graduation::GraduationQueue,
    task_id: &str,
    stored: TaskStatus,
    shadow: bool,
) -> TaskStatus {
    match crate::graduation::task_graduation_stands(queue, task_id) {
        true => TaskStatus::Graduated,
        false if shadow => TaskStatus::GithubShadow,
        false if stored == TaskStatus::Graduated => TaskStatus::Active,
        false => stored,
    }
}

/// DRS-FR-KQTW: report the status the task's runs make it, not the file's.
///
/// The record on disk is **not** rewritten here: a read is not activity on a
/// task (DRS-FR-38), and the stored value is normalised by the next
/// `set_task_status` the released task accepts. See [`resolved_status`] for
/// why the resolution runs in both directions.
pub(crate) fn resolve_graduated_status<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    record: &mut TaskRecord,
) {
    let Some(queue) = crate::graduation::project_queue(app) else {
        return;
    };
    let shadow = record.github_issue.is_some();
    record.status = resolved_status(&queue, &record.id, record.status, shadow);
}

/// DRS-FR-15: the record, or the typed refusal for a task that is not the
/// single prompt DRS-FR-11 requires.
///
/// Nothing is deleted, nothing is moved, and no file is chosen as the prompt on
/// the author's behalf — the tab renders the inconsistency instead (NAW-FR-41).
pub fn open_task_impl(root: &fs::RootFs, id: &str) -> Result<TaskRecord, String> {
    let dir = task_dir(root, id)?;
    let record = read_record_at(root, &dir, id)?;
    if prompt_of(root, &dir, &record).is_none() {
        return Err(ERR_NOT_SINGLE_FILE.to_string());
    }
    Ok(record)
}

// ---------------------------------------------------------------------------
// Resolution for the agent tools (DRS-FR-38)
// ---------------------------------------------------------------------------

/// DRS-FR-41: the prompt activity of the task whose directory the caller
/// already holds.
///
/// The walk-free half of [`task_prompt_activity`], for the tasks-root watch
/// (DRS-FR-42): a filesystem event names the path it happened at, so the task's
/// directory is already known and re-deriving it by walking the whole tasks root
/// would make a burst of writes to one prompt cost a walk per batch. It reads
/// `draft.toml` and lists `files/` — the same two reads [`prompt_of`] performs —
/// and stats the one prompt it finds.
///
/// `None` where the directory holds no readable record, where `files/` is not the
/// single prompt of DRS-FR-11, or where the filesystem reports no modification
/// time. All three are the same answer to the caller: there is no prompt activity
/// to report for this path.
pub fn prompt_activity_in(root: &fs::RootFs, dir: &Path, id: &str) -> Option<String> {
    let record = read_record_at(root, dir, id).ok()?;
    let prompt = prompt_of(root, dir, &record)?;
    prompt_activity_at(root, dir, &prompt)
}

/// DRS-FR-41: the task's `prompt_activity_at` alone, for a caller holding an id
/// that needs the activity time without the whole hierarchy.
///
/// Returns the same typed "not found" and [`ERR_NOT_SINGLE_FILE`]
/// [`task_record`] returns, and refreshes nothing: reading a prompt's
/// modification time is not activity on the task, so no record is rewritten,
/// no `updated_at` moves, and no `"tasks changed"` follows.
///
/// A task that resolves and holds its one prompt whose modification time the
/// filesystem does not report answers `None` rather than an error — the
/// filesystem's silence is not the task's fault, and a caller ordering a list
/// by activity wants to skip it rather than to fail.
pub fn task_prompt_activity(root: &fs::RootFs, id: &str) -> Result<Option<String>, String> {
    let dir = task_dir(root, id)?;
    let record = read_record_at(root, &dir, id)?;
    let Some(prompt) = prompt_of(root, &dir, &record) else {
        return Err(ERR_NOT_SINGLE_FILE.to_string());
    };
    Ok(prompt_activity_at(root, &dir, &prompt))
}

/// DRS-FR-38: a task's record together with the whole text of its live prompt.
///
/// `prompt_path` is carried beside the record rather than read back off it
/// because it is the *held* file — what [`prompt_of`] found in `files/` and
/// checked against the record — so a caller cannot end up reporting a pointer
/// that no file answers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskPrompt {
    pub task: TaskRecord,
    /// The task-relative path of the one prompt (DRS-FR-11).
    pub prompt_path: String,
    /// The complete live prompt. Never a history snapshot, a proposal
    /// candidate, or any other version.
    pub content: String,
}

/// DRS-FR-38: a task's current record, for a caller holding an id and nothing
/// else.
///
/// Read from `draft.toml` on every call rather than from a cache, so a task
/// renamed or archived since some earlier walk is reported as it now stands —
/// which is the whole reason `../tools/DST-task-search-tool.md` resolves
/// through here (DST-FR-12) instead of carrying name and status on an indexed
/// hit that may predate both.
///
/// Read-only in the strict sense the tools need: no record is rewritten, no
/// `updated_at` is refreshed, no `"tasks changed"` is emitted, and nothing is
/// surfaced on the indexing channel of DRS-FR-28. Reading a task is not
/// activity on it.
pub fn task_record(root: &fs::RootFs, id: &str) -> Result<TaskRecord, String> {
    // The single-prompt invariant is checked here rather than left to the
    // caller (DRS-FR-38): an inconsistent task has no prompt to report a path
    // for, and a caller handed a record it cannot then read is a caller that
    // will offer a model something it cannot load.
    open_task_impl(root, id)
}

/// DRS-FR-38: the record and the complete live prompt, together.
///
/// Reads the one file at the record's `prompt_path` inside `files/`, on exactly
/// the terms [`load_task_file_impl`] reads it, and **never** from `history/`,
/// `proposals/`, `comments/`, or `conversation.jsonl` — none of which this call
/// opens or reports. That is what makes `RDT-read-task-tool.md`'s promise
/// (RDT-FR-04) a property of the resolution rather than of the tool's restraint.
///
/// The directory comes from the walk of DRS-FR-36 rather than from the id, for
/// the reason [`task_dir`] gives at length.
pub fn read_task_prompt(root: &fs::RootFs, id: &str) -> Result<TaskPrompt, String> {
    let dir = task_dir(root, id)?;
    let record = read_record_at(root, &dir, id)?;
    // DRS-FR-15: the typed refusal for a task that is not the single prompt
    // DRS-FR-11 requires. No file is chosen as the prompt on the author's
    // behalf, and nothing is repaired.
    let prompt_path = prompt_of(root, &dir, &record).ok_or(ERR_NOT_SINGLE_FILE)?;
    let abs = task_file_path_in(root, &dir, &prompt_path)?;
    // DRS-FR-38: a prompt that is present and structurally sound but cannot be
    // decoded as text — or that a transient I/O failure keeps shut — is its own
    // outcome. Folding it into the "not found" of a missing task would have a
    // caller tell its user the task does not exist, which is false and sends
    // them looking for an id they already had right.
    let content = root.read_text(&abs).map_err(|_| ERR_PROMPT_UNREADABLE.to_string())?;
    Ok(TaskPrompt { task: record, prompt_path, content })
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn rename_task<R: tauri::Runtime>(
    id: String,
    name: String,
    app: tauri::AppHandle<R>,
) -> Result<TaskRecord, String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    run_write(app, "rename_task", move |app| {
        let root = synthesis_root(&app)?;
        let _sequence = in_sequence();
        // DRS-FR-QPSC: a GitHub-shadow task refuses every write with its own
        // reason, whatever its status — so this guard runs before the lock.
        require_not_github_shadow(&root, &id)?;
        // DRS-FR-19 / DRS-FR-20: a task a graduation holds, or has already
        // graduated, changes in no way — not the record, not the prompt, not a byte
        // under its folder — and nothing is emitted for a call that landed nowhere.
        crate::graduation::require_unlocked_task(&app, &id)?;
        let record = rename_task_impl(&root, &id, &name)?;
        // DRS-FR-09: a rename moves the primary file, so the file the task is now
        // bound to is what changed on disk.
        announce(&app, TaskChange::to(&id, record.prompt_path.clone().into_iter().collect()));
        Ok(record)
    })
    .await
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn set_task_status<R: tauri::Runtime>(
    id: String,
    status: TaskStatus,
    app: tauri::AppHandle<R>,
) -> Result<TaskRecord, String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    run_write(app, "set_task_status", move |app| set_status_in_process(&app, &id, status)).await
}

/// DRS-FR-10, DIB-FR-AHJO: the body of `set_task_status`.
pub(crate) fn set_status_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    id: &str,
    status: TaskStatus,
) -> Result<TaskRecord, String> {
    let root = synthesis_root(app)?;
    let _sequence = in_sequence();
    // DRS-FR-QPSC: a GitHub-shadow task refuses every write with its own
    // reason, whatever its status — so this guard runs before the lock.
    require_not_github_shadow(&root, id)?;
    // DRS-FR-19 / DRS-FR-20: a task a graduation holds, or has already
    // graduated, changes in no way — not the record, not the prompt, not a byte
    // under its folder — and nothing is emitted for a call that landed nowhere.
    crate::graduation::require_unlocked_task(app, id)?;
    let record = set_task_status_impl(&root, id, status)?;
    // DRS-FR-10: archiving moves not one file, so the change is to the record
    // alone and names no path.
    announce(app, TaskChange::record_of(id));
    crate::synthesis_store::state::share_task(app, id);
    Ok(record)
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn delete_task<R: tauri::Runtime>(
    id: String,
    app: tauri::AppHandle<R>,
) -> Result<(), String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    run_write(app, "delete_task", move |app| {
        let root = synthesis_root(&app)?;
        let _sequence = in_sequence();
        // DRS-FR-QPSC: a GitHub-shadow task refuses every write with its own
        // reason, whatever its status — so this guard runs before the lock.
        require_not_github_shadow(&root, &id)?;
        // DRS-FR-19 / DRS-FR-20: a task a graduation holds, or has already
        // graduated, changes in no way — not the record, not the prompt, not a byte
        // under its folder — and nothing is emitted for a call that landed nowhere.
        crate::graduation::require_unlocked_task(&app, &id)?;
        let store = project_store(&app)?;
        // MEM-FR-LWOS: the memory keeps nothing of a deleted discussion.
        let owner = crate::comments::DiscussionTarget::Task { task_id: id.clone() };
        let episodes = crate::agent_memory::EpisodesOf::read(&app, &root, &store, &owner);
        delete_task_impl(&root, &store, &id)?;
        episodes.erase();
        // The whole task went, files and all, so there is no surviving path to
        // name.
        announce(&app, TaskChange::record_of(&id));
        Ok(())
    })
    .await
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_task_file_contents(
    id: String,
    path: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<TaskContents, String> {
    let root = project.require_synthesis_root()?;
    load_task_file_impl(&root, &id, &path)
}

/// DRS-FR-VWNK: the text of the caller with what something else wrote into the file since
/// the caller read `base`. `None` where nothing did.
fn join_others<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    id: &str,
    path: &str,
    base: &str,
    body: &str,
) -> Option<crate::synthesis_store::conflicts::saved::Saved>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    use crate::synthesis_store::conflicts::{desk::Desk, saved};
    let there = load_task_file_impl(root, id, path).ok()?.body;
    let endings = crate::project_settings::line_endings_for(root);
    let (base, body) = (endings.normalize(base), endings.normalize(body));
    let there = endings.normalize(&there);
    // A project with no branch has one writer: this computer.
    let desk = Desk::open(app).ok().filter(|_| there != base && there != body)?;
    let joined = saved::join_task(&desk, id, &base, &body, &there);
    crate::logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        "a task was saved over a change of its file",
        crate::log_fields! { "conflicts" => joined.conflicts },
    );
    Some(joined)
}

#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn save_task_file_contents<R: tauri::Runtime>(
    id: String,
    path: String,
    body: String,
    base: Option<String>,
    app: tauri::AppHandle<R>,
) -> Result<TaskSaveResult, String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    run_write(app, "save_task_file_contents", move |app| {
        let root = synthesis_root(&app)?;
        let _sequence = in_sequence();
        // DRS-FR-QPSC: a GitHub-shadow task refuses every write with its own
        // reason, whatever its status — so this guard runs before the lock.
        require_not_github_shadow(&root, &id)?;
        // DRS-FR-19 / DRS-FR-20: a task a graduation holds, or has already
        // graduated, changes in no way — not the record, not the prompt, not a byte
        // under its folder — and nothing is emitted for a call that landed nowhere.
        crate::graduation::require_unlocked_task(&app, &id)?;
        let joined = base.and_then(|base| join_others(&app, &root, &id, &path, &base, &body));
        let text = joined.as_ref().map_or(&body, |joined| &joined.text);
        let saved = save_task_file_impl(&root, &id, &path, text)?;
        let saved = TaskSaveResult { joined: joined.is_some(), ..saved };
        if let Some(joined) = &joined {
            crate::synthesis_store::conflicts::desk::on_saved(&app, joined.conflicts);
        }
        // PST-FR-DQZT: a save is no task event, so it commits nothing.
        // `DAS-task-assets.md` DAS-FR-14: an asset this session stored is held
        // until the insertion that asked for it settles, and a write of the prompt
        // is what settles it — from here on the saved prompt is what protects an
        // asset from housekeeping (DAS-FR-13). Released after the write has landed,
        // so a pass running in the instant before it still finds the hold.
        if let Some(sweeper) = app.try_project_store::<crate::task_assets::TaskAssetSweeper>() {
            sweeper.release_task(&id);
        }
        // DRS-FR-22: a write refreshes the task's last-activity instant, so the
        // panel's relative timestamps and its ordering follow the author's typing.
        announce(&app, TaskChange::to(&id, vec![path]));
        Ok(saved)
    })
    .await
}
