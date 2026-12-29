//! The task base of a proof step (`POD-proof-of-delivery.md` POD-FR-TZAV): the
//! commit that the branch held before the first work on the task.
//!
//! A stopped run and a run that was sent back each made a part of the same
//! change. The page is about the whole change, so it starts at the first of
//! them.

use super::*;
use std::path::Path;

/// POD-FR-AGCE: where the change of the task starts, and the paths that differ
/// between that commit and the committed work.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskChange {
    pub base_commit: String,
    pub changed_paths: Vec<String>,
}

/// POD-FR-TZAV: the change of the source task `task_id` of `run`, whose work
/// stands at `work_commit` in `worktree`.
pub fn task_change<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    task_id: &str,
    worktree: &Path,
    work_commit: &str,
) -> TaskChange {
    let of_run = TaskChange {
        base_commit: run.base_commit.clone().unwrap_or_default(),
        changed_paths: run.checkpoint.changed_paths.clone(),
    };
    let queue = crate::graduation::queue::project_queue(app);
    let runs = queue.as_ref().map_or(&[][..], |queue| &queue.runs);
    let first = first_base(runs, run, |other| match change_among(runs, other) {
        None => applies_to(other) && other.input.task_id == task_id,
        Some(_) => source_task(app, other).as_deref() == Some(task_id),
    });
    let Some(first) = first.filter(|first| *first != of_run.base_commit) else {
        return of_run;
    };
    match git::straight_change(worktree, &first, work_commit) {
        Ok(Some(changed_paths)) => TaskChange { base_commit: first, changed_paths },
        // The branch was rewritten, or it took in other work on the way.
        Ok(None) => {
            let message = "proof of delivery starts at the run and not at the task";
            log_step(app, crate::logging::LogLevel::Info, message, &run.id, log_fields! {});
            of_run
        }
        Err(_) => {
            let message = "proof of delivery could not read the start of the task";
            log_step(app, crate::logging::LogLevel::Warn, message, &run.id, log_fields! {});
            of_run
        }
    }
}

/// POD-FR-TZAV: the base commit of the oldest run of the series that ends with
/// `run`. `runs` is in the order of the queue, the oldest first. A discarded run
/// counts too: its commits stay on the branch.
pub(super) fn first_base(
    runs: &[GraduationRun],
    run: &GraduationRun,
    of_task: impl Fn(&GraduationRun) -> bool,
) -> Option<String> {
    let at = runs.iter().position(|other| other.id == run.id)?;
    runs[..at]
        .iter()
        .rev()
        .filter(|other| other.stream_id == run.stream_id && !other.commits.is_empty())
        .take_while(|other| of_task(other))
        .filter_map(|other| other.base_commit.clone())
        .last()
}
