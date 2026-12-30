//! Reading and writing one run's record (GRD-FR-LGDV, GXD-FR-QGYA).

use super::*;

/// Read one run, wherever the project's store holds it.
pub fn load_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<GraduationRun, String> {
    // A record that cannot be read is an unknown run to this caller too.
    match load_run_if_present(app, run_id) {
        Ok(Some(run)) => Ok(run),
        Ok(None) => Err(ERR_UNKNOWN_RUN.to_string()),
        Err(RunReadError::Unreadable) => Err(ERR_UNKNOWN_RUN.to_string()),
        Err(RunReadError::Store(error)) => Err(error),
    }
}

/// Why [`load_run_if_present`] has no answer about a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RunReadError {
    /// The project's store is not open.
    Store(String),
    /// The record is there and cannot be read. The cause is logged.
    Unreadable,
}

/// GRD-FR-BNTC: read one run, and tell a record that is not there (`None`)
/// from one that cannot be read. A caller that frees what a run holds frees
/// it only for the first.
pub(crate) fn load_run_if_present<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<Option<GraduationRun>, RunReadError> {
    let fs = store::store_fs(app).map_err(RunReadError::Store)?;
    let base = store::store_base(app).map_err(RunReadError::Store)?;
    let Some(mut run) = read_record(app, &fs, &base, run_id)? else {
        return Ok(None);
    };
    // GRS-FR-ZTCF: a run this process writes is read with its live log indexes.
    logs::overlay_live(app, &mut run);
    // GRD-FR-GGNZ: the live turn and the pending permissions of this process.
    live_turn::overlay(&mut run);
    Ok(Some(run))
}

/// One run's record. A record that is not there is `None`. Any other failure
/// is `Unreadable`, and its cause is recorded as a `WARN`.
fn read_record<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    fs: &fsa::FsAccess,
    base: &StoreBase,
    run_id: &str,
) -> Result<Option<GraduationRun>, RunReadError> {
    match fs.read_toml::<GraduationRun>(base.record(run_id)) {
        Ok(run) => Ok(Some(run)),
        Err(fsa::FsError::NotFound { .. }) => Ok(None),
        Err(error) => {
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "graduation could not read a run record",
                log_fields! { "run_id" => run_id, "error_kind" => error.kind_name() },
            );
            Err(RunReadError::Unreadable)
        }
    }
}

/// GXD-FR-QGYA: write one run durably, and tell every reader.
///
/// Nothing is reported before it is durable: the state a caller reads back is
/// what the store holds.
pub fn save_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) -> Result<(), String> {
    run.updated_at = crate::notes::now_rfc3339();
    let fs = store::store_fs(app)?;
    let base = store::store_base(app)?;
    // The order's index carries a summary of each run, so a reader that needs
    // the order or a task's lock opens one file rather than every record.
    // GRD-FR-KYFJ: the record and the order are written under the order's
    // hold, and an order that cannot be read refuses the save.
    let project_key = run.project_key.clone();
    store::update_queue_index(app, &fs, &base, &project_key, |index| {
        // GRD-FR-KSMB: a write is a move too. A loop that a command stopped
        // saves a copy that still reads `working`, and that copy must not bring
        // back a run the command rested or ended.
        let stored = index.runs.iter().find(|e| e.run_id == run.id).map(|e| e.state);
        if let Some(stored) = stored
            .filter(|stored| transitions::agent_work_refused(app, *stored, run.state, &run.id))
        {
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "graduation refused to save a run at rest as agent work",
                log_fields! {
                    "run_id" => run.id.clone(),
                    "stored_state" => stored.as_str().to_string(),
                    "state" => run.state.as_str().to_string(),
                },
            );
            return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", stored.as_str()));
        }
        // GXD-FR-PQRM / GRD-FR-AZER: no copy of the run brings back a
        // permission that was answered, or a live turn that ended.
        live_turn::overlay(run);
        store::write_run_record(&fs, &base, run)?;
        let entry = store::QueueIndexEntry {
            run_id: run.id.clone(),
            stream_id: run.stream_id.clone(),
            task_id: run.input.task_id.clone(),
            state: run.state,
            worktree_path: run
                .direct_target
                .as_ref()
                .map(|target| target.worktree_path.clone())
                .unwrap_or_default(),
            dispatched_direct: run.is_dispatched_direct(),
            merge: run.merge.is_some(),
            archived: run.archived,
            dispatched: run.dispatched,
            pr_summary: run.is_pr_summary(),
            pr_head: run.pr_summary.as_ref().map(|data| data.head.clone()).unwrap_or_default(),
            drift: run.is_drift(),
            slot_free: run.is_slot_free(),
            work_done: run.work_is_done(),
        };
        match index.runs.iter_mut().find(|e| e.run_id == run.id) {
            Some(existing) => *existing = entry,
            // GRD-FR-VLFO: a new run is inserted at the latest end of the order.
            None => index.runs.push(entry),
        }
        Ok(())
    })?;
    events::announce_run(app, run);
    Ok(())
}

/// RST-FR-VYNG, GXD-FR-PQRM: write the live fields of one run (the steering
/// log, the live turn, the pending permissions, and the stage condition) that
/// this process holds, into the stored record.
///
/// The record is read and written under the hold of every record write, and
/// no other field changes. So a write of the executor never brings back an
/// old copy of what a command saved at the same time. Each failure is logged
/// here.
pub(crate) fn save_live_fields<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    op: &str,
) -> Result<(), String> {
    let fs = store::store_fs(app)?;
    let base = store::store_base(app)?;
    let written = store::with_record_hold(|| {
        let mut run = read_record(app, &fs, &base, run_id)
            .map_err(|_| "the run record cannot be read".to_string())?
            .ok_or_else(|| ERR_UNKNOWN_RUN.to_string())?;
        live_turn::overlay(&mut run);
        run.updated_at = crate::notes::now_rfc3339();
        store::write_run_record(&fs, &base, &run)?;
        Ok::<_, String>(run)
    });
    match written {
        Ok(run) => {
            events::announce_run(app, &run);
            Ok(())
        }
        Err(error) => {
            logging::log_error(
                app,
                &BUFFER,
                &[Domain::Backend],
                "graduation could not save the live fields of a run",
                log_fields! { "run_id" => run_id, "op" => op, "error" => error.clone() },
            );
            Err(error)
        }
    }
}

/// [`save_run`] for a caller that goes on whether or not the save landed.
///
/// A failed save is recorded as an `ERROR` that names the run and the
/// operation, so that it is not lost where the caller drops the result.
pub fn save_run_logged<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    op: &str,
) -> Result<(), String> {
    let saved = save_run(app, run);
    // A refused move is recorded as a `WARN` where it is refused (GRD-FR-KSMB).
    let refused_move = |error: &String| error.starts_with(ERR_RUN_STATE_NOT_PERMITTED);
    if let Some(error) = saved.as_ref().err().filter(|error| !refused_move(error)) {
        logging::log_error(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation could not save a run",
            log_fields! { "run_id" => run.id.clone(), "op" => op, "error" => error.clone() },
        );
    }
    saved
}

/// GXD-FR-HGSU: record what an agent stopped to ask.
pub fn record_escalation<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    reason: String,
    questions: Vec<GraduationEscalationQuestion>,
    origin: GraduationEscalationOrigin,
    resume: Option<GraduationResumeRef>,
) -> Result<(), String> {
    run.escalation = Some(GraduationEscalation {
        reason,
        questions,
        origin,
        raised_at: crate::notes::now_rfc3339(),
        resume,
        // ESU-FR-KQQR: a Review turn escalates through its result, every other
        // turn through its envelope.
        route: if origin == GraduationEscalationOrigin::Review {
            GraduationEscalationRoute::Result
        } else {
            GraduationEscalationRoute::Envelope
        },
        live_until: None,
    });
    // A caller that goes on after a failed save still has it logged.
    save_run_logged(app, run, "record_escalation")
}

/// GXD-FR-GMDI: record what a stopped run is continued from.
pub fn record_checkpoint<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    checkpoint: GraduationCheckpoint,
) -> Result<(), String> {
    run.checkpoint = checkpoint;
    save_run_logged(app, run, "record_checkpoint")
}

/// ESU-FR-19: the rules an `escalate_to_user` request must satisfy.
///
/// One to eight questions, each with at most three proposed responses, and no
/// blank text anywhere. A request that breaks one of them records nothing.
pub fn validate_escalation_request(
    reason: &str,
    questions: &[GraduationEscalationQuestion],
) -> Result<(), String> {
    if reason.trim().is_empty() {
        return Err("escalation reason is blank".to_string());
    }
    if questions.is_empty() || questions.len() > 8 {
        return Err("an escalation asks between one and eight questions".to_string());
    }
    for question in questions {
        if question.question.trim().is_empty() {
            return Err("an escalation question is blank".to_string());
        }
        if question.options.len() > 3 {
            return Err("a question offers at most three responses".to_string());
        }
        for option in &question.options {
            if option.answer.trim().is_empty() || option.summary.trim().is_empty() {
                return Err("a proposed response is blank".to_string());
            }
        }
    }
    Ok(())
}
