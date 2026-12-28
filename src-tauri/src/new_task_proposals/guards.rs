//! The states of the original task that refuse every new-task operation
//! (DCP-FR-LTEZ).

use super::*;

/// DCP-FR-LTEZ: refuse while the original task is a GitHub-shadow task,
/// carries a `superseded` marker, is `graduated`, is `archived`, or is held by
/// a non-terminal graduation run. Each case has its own typed error.
pub fn require_open_original<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    task_id: &str,
) -> Result<tasks::TaskRecord, String> {
    let record =
        tasks::read_task_record(root, task_id).map_err(|_| ERR_TASK_NOT_FOUND.to_string())?;
    if record.github_issue.is_some() || record.status == tasks::TaskStatus::GithubShadow {
        return Err(ERR_TASK_GITHUB_SHADOW.into());
    }
    if record.superseded.is_some() {
        return Err(ERR_DECOMPOSITION_CONFIRMED.into());
    }
    if record.status == tasks::TaskStatus::Graduated {
        return Err(ERR_TASK_GRADUATED.into());
    }
    if record.status == tasks::TaskStatus::Archived {
        return Err(ERR_TASK_ARCHIVED.into());
    }
    crate::graduation::require_unlocked_task(app, task_id)
        .map_err(|_| ERR_TASK_LOCKED.to_string())?;
    Ok(record)
}
