//! What the pull request end writes to run records and to the stream record
//! (`RPR-run-pull-request.md` RPR-FR-AWLL, RPR-FR-LXUO, RPR-FR-WWSJ).

use std::sync::Mutex;

use super::super::*;

/// The one hold of every write of this module. A write reads the record again
/// under it, so two writes of one run never undo each other.
static RECORD_WRITE: Mutex<()> = Mutex::new(());

/// Change one run record. Nothing is written, and nothing is announced, where
/// `change` answers false. Answers whether the record was written.
pub(super) fn patch_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    change: impl FnOnce(&mut GraduationRun) -> bool,
) -> Result<bool, String> {
    let _held = RECORD_WRITE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut run = runs::load_run(app, run_id)?;
    if !change(&mut run) {
        return Ok(false);
    }
    runs::save_run(app, &mut run)?;
    Ok(true)
}

/// The runs of a stream that can end in a pull request: their work is done, and
/// they are neither a merge, a pull, a rework nor a PR summary run. Read from the
/// order index, then one record each.
pub(super) fn stream_runs<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
) -> Vec<GraduationRun> {
    let (Ok(fs), Ok(base)) = (store::store_fs(app), store::store_base(app)) else {
        return Vec::new();
    };
    let key = queue::project_key(app);
    let Ok(index) = store::try_read_queue_index(&fs, &base, &key) else {
        return Vec::new();
    };
    index
        .runs
        .iter()
        .filter(|entry| {
            entry.stream_id == stream_id
                && entry.work_is_done()
                && !entry.merge
                && !entry.is_taskless()
        })
        .filter_map(|entry| runs::load_run(app, &entry.run_id).ok())
        .filter(super::applies)
        .collect()
}

/// RPR-FR-KWCA: put a run in the state that its pull request gives: a
/// `completed` run with an `open` one waits, and a `waiting` run with a merged or
/// closed one completes. A maintainer attempt ends with it (AWK-FR-TJOQ).
pub(super) fn settle_run_state<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str) {
    let Ok(mut run) = runs::load_run(app, run_id) else {
        return;
    };
    let Some(state) = run.pull_request.as_ref().map(|held| held.state) else {
        return;
    };
    let open = state == PullRequestState::Open;
    let moved = if !open && run.attempt().is_some() {
        crate::graduation::assist::end_with_pull_request(app, run_id)
    } else if open && run.state == GraduationRunState::Completed {
        transitions::transition(app, &mut run, GraduationRunState::Waiting)
    } else if !open && (run.state == GraduationRunState::Waiting || run.work_is_done()) {
        transitions::transition(app, &mut run, GraduationRunState::Completed)
    } else {
        Ok(())
    };
    if let Err(reason) = moved {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "pull request state could not move a run",
            log_fields! { "run_id" => run_id.to_string(), "reason" => reason },
        );
    }
}

/// RPR-FR-AWLL: whether a run takes `pull_request` as the pull request it ended
/// in. A run that holds a pull request of another number takes it only where
/// that one is `closed`, because a new one replaces a closed one (RPR-FR-NQZY).
fn takes(run: &GraduationRun, pull_request: &RunPullRequest) -> bool {
    run.target_branch.as_deref() == Some(pull_request.base.as_str())
        && run.pull_request.as_ref().is_none_or(|held| {
            held.number == pull_request.number || held.state == PullRequestState::Closed
        })
}

/// RPR-FR-AWLL, RPR-FR-LXUO: record the pull request on the run that ended in
/// it and on every run of the stream that ended in the same one, clear their
/// notes, and write it to the stream record. Answers the ids of the runs whose
/// record changed.
pub(super) fn record_pull_request<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    stream_id: &str,
    pull_request: &RunPullRequest,
) -> Result<Vec<String>, String> {
    let mut targets: Vec<String> = stream_runs(app, stream_id)
        .into_iter()
        .filter(|run| run.id == run_id || takes(run, pull_request))
        .map(|run| run.id)
        .collect();
    if !targets.iter().any(|id| id == run_id) {
        targets.push(run_id.to_string());
    }
    let mut changed = Vec::new();
    for id in targets {
        let written = patch_run(app, &id, |run| {
            if run.pull_request.as_ref() == Some(pull_request) && run.pr_note.is_none() {
                return false;
            }
            run.pull_request = Some(pull_request.clone());
            run.pr_note = None;
            true
        })?;
        if written {
            changed.push(id.clone());
        }
        settle_run_state(app, &id);
    }
    if let Err(reason) =
        crate::streams::record_stream_pull_request(app, stream_id, Some(pull_request.clone()))
    {
        // The stream may be gone (an author removed it). The runs hold it.
        logging::log_debug(
            app,
            &BUFFER,
            &[Domain::Backend],
            "pull request end left the stream record as it was",
            log_fields! { "stream_id" => stream_id.to_string(), "reason" => reason },
        );
    }
    Ok(changed)
}

/// RPR-FR-WWSJ: record why the end of a run holds no pull request. A run that
/// already holds this note is not written again.
pub(super) fn record_note<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    note: PullRequestNote,
) -> Result<bool, String> {
    patch_run(app, run_id, |run| {
        if run.pr_note == Some(note) {
            return false;
        }
        run.pr_note = Some(note);
        true
    })
}
