//! The decomposition facts a task record carries (`DRS-task-storage.md`
//! DRS-FR-MXQF, DRS-FR-LPCX, DRS-FR-EMKG, DRS-FR-UBWN, DRS-FR-NAZG).
//!
//! A task that an accepted new-task proposal created carries a `sequence`,
//! and a task whose decomposition the author confirmed carries a `superseded`
//! marker. Both are written once, here, and no other operation rewrites them.

use super::*;

/// DRS-FR-UBWN: a marker is written once.
pub const ERR_ALREADY_SUPERSEDED: &str = "decomposition_confirmed";
/// DRS-FR-UBWN: a graduated task is not superseded.
pub const ERR_TASK_GRADUATED: &str = "task_graduated";

/// DRS-FR-EMKG: the one path to a task that carries a `sequence`.
///
/// The task is created as `create_task` creates one, in `folder`, but its
/// prompt holds `prompt` normalised to the project's line-ending convention,
/// and the task template is not applied. Registered as no Tauri command:
/// `crate::new_task_proposals` calls it when a proposal is accepted.
pub fn create_task_with_prompt(
    root: &fs::RootFs,
    name: &str,
    folder: &str,
    prompt: &str,
    sequence: TaskSequence,
) -> Result<TaskCreated, String> {
    let now = now_rfc3339();
    let parent = resolve_tasks_folder(root, folder)?;
    let name = match name.trim() {
        "" => default_task_name(root),
        trimmed => trimmed.to_string(),
    };
    let primary = prompt_file_name(&name);
    let record = TaskRecord {
        id: new_task_id(),
        name,
        prompt_path: Some(primary.clone()),
        status: TaskStatus::Active,
        created_at: now.clone(),
        updated_at: now,
        follows_run_id: None,
        github_issue: None,
        sequence: Some(sequence),
        superseded: None,
    };
    let starting = project_settings::line_endings_for(root).normalize(prompt);
    scaffold_task(root, &parent, &record, &primary, &starting)?;
    Ok(TaskCreated { task: record, file: primary })
}

/// DCP-FR-KOOA: the tasks-root-relative folder that holds a task now.
pub fn task_folder_of(root: &fs::RootFs, id: &str) -> Result<String, String> {
    Ok(find_task(root, id)?.folder)
}

/// DRS-FR-UBWN: store `archived` and the marker in one write of `draft.toml`.
///
/// The caller emits `"tasks changed"`. It refuses a GitHub-shadow task, a
/// graduated task, and a task that already carries a marker. The graduation
/// lock is the caller's check, because it reads the runs of the application.
pub fn mark_task_superseded(
    root: &fs::RootFs,
    id: &str,
    marker: SupersededMarker,
) -> Result<TaskRecord, String> {
    super::task_lock::with_task_lock(id, || mark_task_superseded_locked(root, id, marker))
}

/// [`mark_task_superseded`] for a caller that holds the task lock.
fn mark_task_superseded_locked(
    root: &fs::RootFs,
    id: &str,
    marker: SupersededMarker,
) -> Result<TaskRecord, String> {
    let dir = task_dir(root, id)?;
    let mut record = read_record_at(root, &dir, id)?;
    refuse_shadow_record(&record)?;
    if record.status == TaskStatus::Graduated {
        return Err(ERR_TASK_GRADUATED.to_string());
    }
    if record.superseded.is_some() {
        return Err(ERR_ALREADY_SUPERSEDED.to_string());
    }
    record.status = TaskStatus::Archived;
    record.superseded = Some(marker);
    record.updated_at = now_rfc3339();
    write_record_at(root, &dir, &record)?;
    Ok(record)
}
