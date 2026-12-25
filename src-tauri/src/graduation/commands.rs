//! The commands a graduation run is managed through (GRD contract surface).

pub(crate) use super::start_preflight::image_preflight;
use super::*;
use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores;

/// GSU-FR-ELZO: start a run, or start nothing. Off the main thread, because
/// the guard read can reach GitHub (GRD-FR-WJLO).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn start_graduation<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    draft_id: String,
    stream_id: String,
    standing_work: StandingWork,
    standing_work_message: Option<String>,
    openspec_change: Option<String>,
) -> Result<GraduationRun, crate::openspec::Refusal> {
    change_runs::prime_stream_write(&app, &stream_id);
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());

    let project_key = queue::project_key(&app);
    if project_key.is_empty() {
        return Err(ERR_NO_PROJECT_OPEN.into());
    }
    // GSU-FR-IJEE: a draft a non-terminal run already holds is refused.
    queue::require_unlocked_draft(&app, &draft_id)?;

    // GSU-FR-JBKZ: the stream must be one the project holds.
    let stream = crate::streams::stream_of(&app, &stream_id)
        .ok_or_else(|| ERR_UNKNOWN_STREAM.to_string())?;
    // RPR-FR-TRNZ: a stream with no branch to target creates no run.
    require_target_branch(&stream)?;
    // GSU-FR-MIVF, GSU-FR-MTDA: a propose start checks OpenSpec before the image.
    // OFP-FR-QLQJ: `openspec_mode_inactive` and `cli_unavailable` reject as an
    // `OpenSpecFailure`.
    if let Some(name) = openspec_change.as_deref() {
        openspec_start::preflight(&app, &stream, name, true)?;
    }

    // GSU-FR-GLVQ: the image preflight probes nothing and refuses before a run
    // exists, so a machine that cannot execute an agent costs no run.
    image_preflight(&app)?;

    // GSU-FR-RWYQ: the prompt is captured whole, once, and never re-read.
    let root = app
        .open_project_state()
        .and_then(|state| state.require_root().ok())
        .ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    write_check::require_stream_write(&app, &stream, "start_graduation")?;
    let record = crate::drafts::read_draft_prompt(&root, &draft_id).map_err(|reason| {
        if reason == crate::drafts::ERR_NOT_SINGLE_FILE {
            ERR_DRAFT_NOT_SINGLE_FILE.to_string()
        } else {
            ERR_DRAFT_NOT_FOUND.to_string()
        }
    })?;
    let input = CapturedGraduationInput {
        draft_id: draft_id.clone(),
        draft_name: record.draft.name.clone(),
        prompt: record.content.clone(),
        prompt_checksum: crate::fs::sha256_bytes(record.content.as_bytes()),
        captured_at: crate::notes::now_rfc3339(),
    };

    // GSU-FR-MLEJ: the author's choice travels with the run, and the run
    // applies it when its turn comes. The start reads no working copy: what
    // stands in the stream now is not what stands there at the dispatch.
    let mut run = new_run(&project_key, &stream, input, standing_work, standing_work_message);
    run.openspec = openspec_change.as_deref().map(openspec_start::propose_data);
    // GRS-FR-KDOY: both streams are created in the write that creates the run,
    // so a run that has emitted nothing still has two readable ones.
    crate::graduation::logs::initialize(&app, &mut run);
    runs::save_run(&app, &mut run)?;
    // GSU-FR-RNOM: the run is enqueued, so the share of the draft is asked
    // for now and never for a refused start. Nothing waits for it.
    events::announce_queue(&app, &run);
    crate::drafts::announce(&app, crate::drafts::DraftChange::to(&draft_id, Vec::new()));
    crate::synthesis_store::state::share_draft(&app, &draft_id);
    dispatch_pending(&app);
    Ok(run)
}

/// GRD-FR-LGDV: every run the project has made, in the project's run order.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_graduation_queue<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<GraduationQueue, String> {
    // GRD-FR-XVUD: the first read after launch is where a run the application
    // stopped without stopping is found. The queue is loaded once and handed to
    // the sweep, which would otherwise load every run record a second time.
    let queue = queue::project_queue(&app).ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    let first_read =
        app.try_project_store::<GraduationState>().is_some_and(|state| state.take_first_read());
    if !first_read {
        reclaim_ended_runs(&app, &queue);
        return Ok(queue);
    }
    sweep_abandoned_runs(&app, &queue);
    // REX-FR-AUTO: after the sweep, so a run a crash stopped is included.
    if let Some(swept) = queue::project_queue(&app) {
        super::remote_run::resume_unread(&app, &swept);
        // EXP-FR-BACK: and a run that waited for its executor.
        executors::offer_waiting(&app, &swept);
    }
    // A sweep that moved a run changed the answer, so it is read again only
    // where something actually moved.
    if queue.runs.iter().any(|run| run.state.is_agent_work()) {
        return queue::project_queue(&app).ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string());
    }
    Ok(queue)
}

/// GRD-FR-LGDV: one run's whole record.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_graduation_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<GraduationRun, String> {
    runs::load_run(&app, &run_id)
}

/// DRS-FR-18: the run a draft's row names, if it has one.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_draft_graduation<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    draft_id: String,
) -> Result<Option<GraduationRun>, String> {
    let Some(queue) = queue::project_queue(&app) else {
        return Ok(None);
    };
    Ok(queue::latest_run_for(&queue, &draft_id).cloned())
}

/// GRD-FR-CYIB: the one operation behind both Continue and Resume. Off the main
/// thread, because Continue from a plan rest runs the OpenSpec CLI
/// (OPU-FR-PXDY).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn continue_graduation_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<GraduationRun, crate::openspec::Refusal> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());

    let mut run = runs::load_run(&app, &run_id)?;
    if run.state.is_terminal() || run.state == GraduationRunState::Waiting {
        return Err(ERR_RUN_STATE_NOT_PERMITTED.into());
    }
    // AWK-FR-ZKTI: Continue on a rest of assisted work grants new attempts.
    if run.state == GraduationRunState::AwaitingAuthor
        && run.rest.as_ref().is_some_and(GraduationRest::is_assist)
    {
        assist::continue_rest(&app, &mut run)?;
        drop(_write);
        refresh_open_pull_requests_in_background(&app);
        return Ok(runs::load_run(&app, &run_id)?);
    }
    // OFP-FR-ITUD, OFP-FR-TBHX: Continue of a run that rests on an OpenSpec
    // failure clears a kept `failed` CLI check, so the step runs again on a
    // fresh check.
    driver::clear_failed_check_for(&app, &run);
    // GRD-FR-ZJHD: a run that waits on its questions moves on only by the
    // answers or by a discard. A Continue would run the turn that asked again,
    // without the answers, and that turn asks the same questions again.
    if run.state == GraduationRunState::AwaitingAuthor && run.escalation.is_some() {
        logging::log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "graduation refused to continue a run that waits on its questions",
            log_fields! { "run_id" => run.id.clone(), "state" => run.state.as_str().to_string() },
        );
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()).into());
    }
    // OPU-FR-THOZ … OPU-FR-TZBD: a plan rest is checked and cleared on its own
    // terms, and its Continue resets no pass budget (OPU-FR-EUZU).
    let plan_rest =
        plan_updates::continue_plan_rest(&app, &mut run)? == plan_updates::PlanContinue::Continued;
    // GRD-FR-ZJHD: questions that a run outside `awaiting_author` still holds
    // are offered by no surface. They are dropped, so they neither block the
    // run nor reach its next turn.
    if run.escalation.take().is_some() {
        logging::log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "graduation dropped questions a continued run still held",
            log_fields! { "run_id" => run.id.clone(), "state" => run.state.as_str().to_string() },
        );
    }
    let paused = matches!(
        run.interruption.as_ref().map(|i| i.reason),
        Some(GraduationInterruptionReason::AuthorPause)
    );
    if paused {
        if let Some(interruption) = run.interruption.as_mut() {
            interruption.resume_requested_at = Some(crate::notes::now_rfc3339());
        }
    }
    // GRD-FR-IKVE: the pending log writes are retried first, before the run is
    // moved or anything else is attempted. A retry that still fails leaves the
    // run interrupted and Continue available.
    if !crate::graduation::logs::retry_pending(&app, &mut run) {
        return Err(format!(
            "{ERR_RUN_STATE_NOT_PERMITTED}: the run's log stream still cannot be written"
        )
        .into());
    }
    run.auto_start = true;
    // GOB-FR-BTXN: the return to the queue is a backward move, so the author
    // reads that the run was sent round again rather than started afresh. It
    // appends nothing where the run never left the queue.
    if run.blocker.is_some() {
        let _ = transitions::enter_stage(
            &mut_app(&app),
            &mut run,
            crate::graduation::observability::GraduationVisualStage::Queued,
            crate::graduation::observability::StageReason::BlockedRetry,
        );
    }
    // GRL-FR-QZFB: Continue from `blocked` is the retry the count counts, so
    // the count survives it and a second block on the same code reaches the
    // bound. Continue from `awaiting_author` is the author's own decision to
    // try again, having seen what stopped the run twice, so that one starts the
    // bound over.
    //
    // Do not reset unconditionally here. A reset on every Continue makes every
    // block for ever the first one, and the run continues into the same fault
    // for as long as the author keeps asking — which is the whole defect
    // GRL-FR-QZFB exists to stop.
    let rested_for_author =
        run.state == GraduationRunState::AwaitingAuthor && run.blocker.is_some();
    if rested_for_author {
        transitions::clear_block_count(&mut run);
    }
    // GRL-FR-XBUE: a run resting on a spent budget holds no escalation and no
    // blocker, which is what tells it apart from the other two ways a run rests
    // for the author. Read before the blocker is cleared below.
    // The window is measured from the settings as they stand, so a record
    // written before the window existed — which holds no limit at all — is
    // still recognised as a run whose budget is spent.
    let settings = crate::graduation::driver::LoopSettings::read(&app);
    let window = settings.pass_limit_for(&run);
    // GRD-FR-SKLO: a run at rest on its total time is not a run whose pass
    // budget is spent, even where it stands at the last pass of its window.
    let budget_spent = run.state == GraduationRunState::AwaitingAuthor
        && run.escalation.is_none()
        && run.blocker.is_none()
        && run.rest.is_none()
        && !plan_rest
        && run.pass_budget_spent(window);
    // GRL-FR-SPRE / GRD-FR-OERK: a rest is cleared by every Continue, and
    // what that Continue resets depends on the rest's reason.
    continue_rest::clear_rest(&app, &mut run);
    run.blocker = None;
    // GRL-FR-TVXI: the author's Continue resets the refusal count, so a run
    // blocked on two unreadable verdicts gets the whole bound again.
    run.checkpoint.verdict_refusals = 0;
    // GRD-FR-CYIB / GRL-FR-XBUE: a spent pass budget is reset alone.
    if budget_spent {
        continue_rest::reset_spent_budget(&app, &mut run, &settings);
    }
    transitions::transition(&mut_app(&app), &mut run, GraduationRunState::Queued)?;
    dispatch_pending(&app);
    Ok(runs::load_run(&app, &run_id)?)
}

/// GRD-FR-MDQZ: the author's own stop, accepted only while the run is doing
/// agent work.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn pause_graduation_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<GraduationRun, String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());

    let mut run = runs::load_run(&app, &run_id)?;
    stop_turn(&app, &mut run, GraduationInterruptionReason::AuthorPause)?;
    Ok(run)
}

/// GRD-FR-MDQZ, GRD-FR-JSKF: stop the turn of a run that does agent work. The
/// caller holds the write guard of the project.
fn stop_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    reason: GraduationInterruptionReason,
) -> Result<(), String> {
    let run_id = run.id.clone();
    // GRD-FR-MDQZ: `working`, `reviewing`, or `proving`.
    if !run.state.is_agent_work() {
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()));
    }
    // GRL-FR-ZDKP: the turn is stopped through the one cancellation path, and
    // nothing it already wrote is undone.
    if let Some(state) = app.try_project_store::<GraduationState>() {
        state.cancel_run(&run_id, reason);
    }
    // RST-FR-KCPL: a message that waits is not delivered to a paused run.
    steering::undeliver_queued(app, &run_id);
    // GXD-FR-HWRK: no permission waits on a paused run. Each wait ends with
    // no answer, so the executor answers the agent `cancelled`.
    let cancelled = live_turn::cancel_pending(&run_id);
    if cancelled > 0 {
        logging::log_info(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation cancelled the pending permissions of a paused run",
            log_fields! { "run_id" => run_id.clone(), "count" => cancelled },
        );
    }
    // GXD-FR-TJRV: a run paused in the review resumes at the review.
    // POD-FR-HERX: a run paused in `proving` resumes at the proof step.
    if let Some(part) = driver::phases::resume_part_of(run.state) {
        run.checkpoint.resume_part = Some(part.to_string());
    }
    transitions::interrupt(app, run, reason, driver::detail_of(reason))
}

/// GRD-FR-JSKF, GRD-FR-IYYT: in-process `restart_live_turn(run_id, text)`: stop
/// the live turn and start the same phase again. The text goes to the next work
/// turn as a delivered message of the Maintainer (RST-FR-SDEN). Where the run
/// cannot go on, it stays `interrupted`, and the author can continue it.
pub fn restart_live_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    text: &str,
) -> Result<GraduationRun, String> {
    let text = steering::checked_text(text)?;
    {
        let state = app.try_project_store::<GraduationState>();
        let _write = state.as_ref().map(|state| state.write_guard());
        let mut run = runs::load_run(app, run_id)?;
        let live = run
            .live_turn
            .clone()
            .filter(|_| waits_for_nobody(&run))
            .ok_or_else(|| format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()))?;
        if !run.state.is_agent_work() {
            return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()));
        }
        let entry_id = steering::add_restart_note(&run, &text, &live.turn_kind);
        let stopped = stop_turn(app, &mut run, GraduationInterruptionReason::MaintainerRestart);
        if stopped.is_err() {
            steering::drop_entry(run_id, &entry_id);
        }
        stopped?;
        steering::announce_entry(app, run_id, &entry_id);
    }
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation restarted a live turn",
        log_fields! { "run_id" => run_id },
    );
    continue_graduation_run(app.clone(), run_id.to_string(), Default::default())
        .map_err(|refusal| refusal.to_string())
}

/// MNT-FR-ZDRT: whether no answer and no permission of the author is open.
pub(crate) fn waits_for_nobody(run: &GraduationRun) -> bool {
    run.escalation.is_none() && run.pending_permissions.is_empty()
}

/// GRD-FR-TKUR: whether a stream's queue may start this run.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_graduation_auto_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    enabled: bool,
) -> Result<GraduationRun, String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());

    let mut run = runs::load_run(&app, &run_id)?;
    if run.state != GraduationRunState::Queued {
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()));
    }
    if run.auto_start == enabled {
        return Ok(run);
    }
    run.auto_start = enabled;
    runs::save_run(&app, &mut run)?;
    events::announce_queue(&app, &run);
    if enabled {
        dispatch_pending(&app);
    }
    Ok(run)
}

/// GRD-FR-JOFE: where the author filed a run. Independent of its lifecycle.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn archive_graduation_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<GraduationRun, String> {
    set_archived(&app, &run_id, true)
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn unarchive_graduation_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<GraduationRun, String> {
    set_archived(&app, &run_id, false)
}

pub(super) fn set_archived<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    archived: bool,
) -> Result<GraduationRun, String> {
    // GRD-FR-WSXA: a landing recorded at the same time is not lost.
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    let mut run = runs::load_run(app, run_id)?;
    // Idempotent: archiving an archived run writes nothing and emits nothing.
    if run.archived == archived {
        return Ok(run);
    }
    run.archived = archived;
    run.archived_at = archived.then(crate::notes::now_rfc3339);
    runs::save_run(app, &mut run)?;
    Ok(run)
}

/// GXD-FR-BJYT: the author's answers, covering every recorded question.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn answer_graduation_escalation<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    answers: Vec<GraduationEscalationAnswer>,
) -> Result<GraduationRun, String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());

    let mut run = runs::load_run(&app, &run_id)?;
    // GXD-FR-BJYT: a run that has ended takes no answers, whatever escalation
    // its record still holds.
    if run.state.is_terminal() {
        logging::log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "graduation refused answers to a run that has ended",
            log_fields! { "run_id" => run.id.clone(), "state" => run.state.as_str().to_string() },
        );
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()));
    }
    // GXD-FR-EKEU / GXD-FR-XWPN: an open tool-form escalation of a live turn
    // is answered inside that turn, and starts no turn of its own.
    if super::live_escalation::holds_open(&run) {
        return super::answers::answer_live_escalation(&app, run, answers);
    }
    // GXD-FR-EKEU: an accepted answer starts a turn. A run that is not at rest
    // for the author can have a turn of its own that runs, and a second turn
    // beside it would write into the same working copy.
    if run.state != GraduationRunState::AwaitingAuthor {
        logging::log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "graduation refused answers to a run that does not wait on the author",
            log_fields! { "run_id" => run.id.clone(), "state" => run.state.as_str().to_string() },
        );
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()));
    }
    let Some(escalation) = run.escalation.clone() else {
        logging::log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "graduation refused answers to a run that asks nothing",
            log_fields! { "run_id" => run.id.clone(), "state" => run.state.as_str().to_string() },
        );
        return Err(ERR_RUN_STATE_NOT_PERMITTED.to_string());
    };
    // An ordered set covering every question and nothing else. A set that does
    // not cover them all records nothing. GXD-FR-BJYT: a blank note is stored
    // as no note.
    let answers = super::answers::checked_answers(&app, &run, &escalation, answers)?;
    // The count of notes, never their text.
    logging::log_info(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "graduation answers accepted",
        log_fields! {
            "run_id" => run.id.clone(),
            "answers" => answers.len() as i64,
            "notes" => answers.iter().filter(|a| a.note.is_some()).count() as i64,
            "decisions" => (run.checkpoint.decisions.len() + answers.len()) as i64,
        },
    );
    // GXD-FR-NWSL: one ledger entry for each answered question, in the order of
    // the positions. The answers were checked above to cover every question.
    let turn = escalation.origin.decision_turn(run.is_merge());
    let pass = run.pass();
    let entries: Vec<GraduationDecision> = escalation
        .questions
        .iter()
        .filter_map(|question| {
            let answer = answers.iter().find(|a| a.position == question.position)?;
            Some(GraduationDecision::from_answer(question, answer, turn, pass))
        })
        .collect();
    run.checkpoint.decisions.extend(entries);
    run.checkpoint.pending_escalation_answers = answers;
    run.checkpoint.resume = escalation.resume.clone();
    run.escalation = None;
    // GRL-FR-LNIZ: the answers close an open check gate.
    continue_rest::close_gate_for_answers(&app, &mut run);
    // GRL-FR-NVGQ: the turn that takes the answers gets the whole total time
    // limit. The pass budget stays as it is.
    if run.turn_time_used_ms > 0 || run.rest.is_some() {
        logging::log_info(
            &app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation reset the used total time for the answers",
            log_fields! {
                "run_id" => run.id.clone(),
                "used_ms" => run.turn_time_used_ms as i64,
            },
        );
    }
    run.turn_time_used_ms = 0;
    run.rest = None;
    transitions::transition(&app, &mut run, GraduationRunState::Queued)?;
    dispatch_pending(&app);
    runs::load_run(&app, &run_id)
}

/// GRD-FR-BLCR: revert the commits one completed run made, as new commits.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn revert_graduation_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<GraduationRun, String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());

    let mut run = runs::load_run(&app, &run_id)?;
    // GRD-FR-YTCR: a merge run holds a merge, and a merge commit is not undone
    // by replaying commits in reverse.
    // GRD-FR-CQGB: a PR summary run makes no commit.
    // OCR-FR-GWGE: a rework run makes no commit either.
    if run.is_merge() || run.is_pr_summary() || run.is_change_rework() {
        return Err(ERR_RUN_NOT_REVERTABLE.to_string());
    }
    // A run still doing agent work has a working copy that holds uncommitted
    // work. Reverting under it would rewrite the tree a turn is writing into. A
    // queued run is refused too: the queue may start it on the reverted branch
    // at any moment (GRD-FR-BLCR). A run at rest holds its queue, so nothing
    // starts on the reverted branch while it waits for the author.
    if run.state.is_agent_work() || run.state == GraduationRunState::Queued {
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()));
    }
    if run.commits.is_empty() {
        return Err(ERR_RUN_NOT_REVERTABLE.to_string());
    }
    let worktree = direct::target_worktree(&app, &run).ok_or_else(|| {
        if run.is_direct() {
            ERR_DIRECT_WORKTREE_MISSING.to_string()
        } else {
            ERR_UNKNOWN_STREAM.to_string()
        }
    })?;
    // GRD-FR-VAUE: a revert is a commit, so it lands on the pinned branch alone.
    if !direct::commit_target_ok(&run, &worktree) {
        return Err(ERR_DIRECT_TARGET_CHANGED.to_string());
    }
    if let Err(error) = commit::revert_run_commits(&worktree, &run.commits) {
        landings::log_revert_refusal(&app, &run.id, &error);
        return Err(error);
    }
    landings::record_revert(&app, &mut run, &worktree);
    logging::log_info(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "graduation run reverted",
        log_fields! { "run_id" => run.id.clone(), "commits" => run.commits.len() as i64 },
    );
    // GRD-FR-BLCR: a run that has not ended ends with its work reverted, so no
    // turn continues on a branch that no longer holds that work.
    // GRD-FR-DPQX: a run whose work is done keeps its state.
    if run.state.is_terminal() || run.work_is_done() {
        runs::save_run(&app, &mut run)?;
        // GRD-FR-LCWE: a reverted run has its exchange branch deleted. A run
        // that is not ended yet has it deleted by its discard below.
        super::exchange_cleanup::delete_run_exchange_branch(&app, &run);
    } else {
        end_discarded(&app, &mut run)?;
    }
    Ok(run)
}

/// GRD-FR-EWTN: end a run without reverting anything it committed.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn discard_graduation_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<GraduationRun, String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());

    let mut run = runs::load_run(&app, &run_id)?;
    // GRD-FR-RKWQ: a `failed` run is discarded like any other; it is the only
    // way its queue is released.
    // GRD-FR-EWTN: a run whose pull request is open is not discarded.
    let open = run.pull_request.as_ref().is_some_and(|held| held.state == PullRequestState::Open);
    if matches!(run.state, GraduationRunState::Completed | GraduationRunState::Discarded)
        || run.state == GraduationRunState::Waiting
        || open
    {
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()));
    }
    end_discarded(&app, &mut run)?;
    Ok(run)
}

/// GRD-FR-EWTN, GRD-FR-QCZF: stop the turn of a run, move the run to
/// `discarded`, and remove the runs queued behind it where it held its queue.
///
/// The caller holds the store hold (GRD-FR-WSXA), and this holds the dispatch
/// pass as well, so the removal and the discard are one step to every other
/// operation and to the loop of the run that is ending: no pass can dispatch a
/// run that the removal is about to delete.
///
/// The runs behind are removed first, then the run is written as `discarded`,
/// and only then are the readers told (GRD-FR-WSXA: write, and only then emit).
/// A removal that fails changes nothing, and the author repeats the discard. A
/// discard that fails after the removal leaves the run in its held state with
/// the runs behind it already gone. The author repeats the discard, which then
/// finds no run behind it. The readers are told in this case too, because the
/// removal is durable.
fn end_discarded<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) -> Result<(), String> {
    use crate::tools::agent_exec::remote::{mark_discarded, unmark_discarded};

    let state = app.try_project_store::<GraduationState>();
    // REX-FR-KILL: the remote turn hears of the discard before its cancel.
    mark_discarded(&run.id);
    if let Some(state) = &state {
        state.cancel_run(&run.id, GraduationInterruptionReason::AuthorPause);
    }
    let _pass = state.as_ref().map(|state| state.dispatch_guard());
    // Read before the move: the move takes the run out of the state that says it
    // held its queue.
    let held = run.holds_queue();
    let removed = cascade::remove_behind_discarded(app, run, held)
        .inspect_err(|_| unmark_discarded(&run.id))?;
    // OPU-FR-ZBXF: the question set of a plan update goes with the run.
    plan_updates::delete_plan_question_set(app, run);
    let ended = transitions::transition(app, run, GraduationRunState::Discarded);
    if !removed.is_empty() {
        cascade::announce_removed(app, run, &removed);
    }
    ended.inspect_err(|_| unmark_discarded(&run.id))?;
    plan_updates::reclaim_plan_base(app, run);
    drop(_pass);
    // GRD-FR-NYSH: a run at rest held a slot and has no loop behind it to offer
    // the slot on, so the discard offers it. A discarded working run offers it
    // again from its loop's end, which a pass answers with no start.
    dispatch_pending(app);
    Ok(())
}

/// GRD-FR-ZAMI: a new run over a discarded run's captured prompt. Off the main
/// thread, because the guard read can reach GitHub (GRD-FR-WJLO).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn restart_graduation_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    stream_id: String,
    standing_work: StandingWork,
    standing_work_message: Option<String>,
) -> Result<GraduationRun, String> {
    write_check::prime_restart_write(&app, &run_id, &stream_id);
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());

    let discarded = runs::load_run(&app, &run_id)?;
    // GRD-FR-YTCR: a merge run has no captured draft input to run again.
    if discarded.is_merge() {
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: a merge run is not restarted"));
    }
    // GRD-FR-CQGB: a PR summary run has no draft input to run again either.
    if discarded.is_pr_summary() {
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: a PR summary run is not restarted"));
    }
    if discarded.state != GraduationRunState::Discarded {
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", discarded.state.as_str()));
    }
    // OCR-FR-SAVO: an OpenSpec change run restarts on its own stream, and the
    // stream and standing-work arguments are not read.
    if discarded.is_change_run() {
        return change_runs::restart_change_run(&app, &discarded);
    }
    // GRD-FR-UPGC: so does a send-back run, whose draft the run it corrects holds.
    if discarded.sent_back_from_run_id.is_some() {
        return send_back::restart_send_back_run(&app, &discarded);
    }
    queue::require_unlocked_draft(&app, &discarded.input.draft_id)?;
    // GSU-FR-NPFB / GRD-FR-PNMU: a discarded direct run restarts on the worktree
    // and branch it pinned. The stream, the standing-work choice and the message
    // the caller names belong to a stream run and are not read.
    if let Some(target) = discarded.direct_target.clone() {
        write_check::require_direct_write(&app, &target, "restart_graduation_run")?;
        image_preflight(&app)?;
        // A pinned worktree can stand outside every root of the instance.
        if !fsa::probe_is_dir(std::path::Path::new(&target.worktree_path)) {
            return Err(ERR_DIRECT_WORKTREE_MISSING.to_string());
        }
        let stream_name = crate::streams::stream_of(&app, &discarded.stream_id)
            .map(|stream| stream.name)
            .unwrap_or_else(|| discarded.stream_name.clone());
        let mut run = build_run(
            &discarded.project_key,
            discarded.stream_id.clone(),
            stream_name,
            Some(target),
            discarded.input.clone(),
            StandingWork::Keep,
            None,
        );
        run.restarted_from_run_id = Some(discarded.id.clone());
        // RPR-FR-UDHT: a restart on a stream's working copy joins that stream.
        run.target_branch = crate::streams::stream_of(&app, &discarded.stream_id)
            .and_then(|stream| require_target_branch(&stream).ok());
        crate::graduation::logs::initialize(&app, &mut run);
        runs::save_run(&app, &mut run)?;
        events::announce_queue(&app, &run);
        crate::synthesis_store::state::share_draft(&app, &run.input.draft_id);
        dispatch_pending(&app);
        return Ok(run);
    }
    let stream = crate::streams::stream_of(&app, &stream_id)
        .ok_or_else(|| ERR_UNKNOWN_STREAM.to_string())?;
    // RPR-FR-TRNZ: a stream with no branch to target creates no run.
    require_target_branch(&stream)?;
    write_check::require_stream_write(&app, &stream, "restart_graduation_run")?;
    // GSU-FR-QSNE: a restart of a propose run checks the mode and the name afresh.
    if let Some(data) = discarded.openspec.as_ref() {
        openspec_start::preflight(&app, &stream, &data.change, false)?;
    }
    image_preflight(&app)?;

    // The captured input travels whole: the run answers the prompt as it stood
    // when the author judged it finished, and the draft's current prompt is a
    // different prompt. Everything else starts empty.
    // GSU-FR-IRAC: a restart takes its own standing-work choice, against the
    // stream it names, rather than the choice the discarded run carried.
    let mut run = new_run(
        &discarded.project_key,
        &stream,
        discarded.input.clone(),
        standing_work,
        standing_work_message,
    );
    run.restarted_from_run_id = Some(discarded.id.clone());
    run.openspec = discarded.openspec.clone();
    crate::graduation::logs::initialize(&app, &mut run);
    runs::save_run(&app, &mut run)?;
    events::announce_queue(&app, &run);
    crate::synthesis_store::state::share_draft(&app, &run.input.draft_id);
    dispatch_pending(&app);
    Ok(run)
}

// ---------------------------------------------------------------------------
// Internals
// ---------------------------------------------------------------------------

/// RPR-FR-DKQQ, RPR-FR-UDHT, RPR-FR-TRNZ: the branch a run of `stream` targets.
///
/// A run that joins a stream takes the `base_branch` of that stream, so every
/// run of one stream ends in one pull request target. A stream a start creates
/// takes the active worktree's branch as its `base_branch` (WKS-FR-PWNR), and
/// the creation refuses a detached worktree with `base_branch_required`. A
/// stream record that holds no branch gives the typed `target_branch_required`,
/// and the caller creates no run.
pub(crate) fn require_target_branch(stream: &crate::streams::WorkStream) -> Result<String, String> {
    let branch = stream.base_branch.trim();
    if branch.is_empty() {
        return Err(ERR_TARGET_BRANCH_REQUIRED.to_string());
    }
    Ok(branch.to_string())
}

pub(super) fn new_run(
    project_key: &str,
    stream: &crate::streams::WorkStream,
    input: CapturedGraduationInput,
    standing_work: StandingWork,
    standing_work_message: Option<String>,
) -> GraduationRun {
    let mut run = build_run(
        project_key,
        stream.id.clone(),
        stream.name.clone(),
        None,
        input,
        standing_work,
        standing_work_message,
    );
    // RPR-FR-SRXY: recorded here once, and no later checkout changes it.
    run.target_branch = require_target_branch(stream).ok();
    run
}

/// GRD-FR-PZAK / GRD-FR-BSNI: a run in the state a fresh enqueue leaves it in,
/// placed in a stream, in a pinned worktree, or both.
pub(crate) fn build_run(
    project_key: &str,
    stream_id: String,
    stream_name: String,
    direct_target: Option<DirectTarget>,
    input: CapturedGraduationInput,
    standing_work: StandingWork,
    standing_work_message: Option<String>,
) -> GraduationRun {
    let now = crate::notes::now_rfc3339();
    let mut observability = GraduationObservability::default();
    observability.stage_history.push(StageTransition {
        from: GraduationVisualStage::Queued,
        to: GraduationVisualStage::Queued,
        pass: 1,
        at: now.clone(),
        reason: StageReason::Enqueued,
    });
    GraduationRun {
        id: store::new_run_id(),
        stream_id,
        stream_name,
        direct_target,
        target_hold: None,
        project_key: project_key.to_string(),
        state: GraduationRunState::Queued,
        // GRD-FR-HQPD / GRD-FR-RJFC: recorded once, and read at the dispatch.
        standing_work,
        standing_work_message,
        target_branch: None,
        pull_request: None,
        pr_note: None,
        assist: None,
        standing_work_outcome: None,
        input,
        base_commit: None,
        commits: Vec::new(),
        // GRD-FR-TKUR: every run entering the queue starts eligible.
        auto_start: true,
        dispatched: false,
        archived: false,
        archived_at: None,
        work_turns: 0,
        review_turns: 0,
        turn_time_used_ms: 0,
        rest: None,
        logs: crate::graduation::logs::GraduationLogIndexes::default(),
        checkpoint: GraduationCheckpoint {
            // GRL-FR-ARPX: every run starts at its first pass.
            pass: 1,
            ..GraduationCheckpoint::default()
        },
        observability,
        escalation: None,
        remote: None,
        executor: None,
        steering: Vec::new(),
        live_turn: None,
        work_backend: None,
        pending_permissions: Vec::new(),
        agent_notes: Vec::new(),
        follow_ups: Vec::new(),
        blocker: None,
        interruption: None,
        restarted_from_run_id: None,
        sent_back_from_run_id: None,
        failure: None,
        merge: None,
        pr_summary: None,
        openspec: None,
        run_summary: None,
        behaviors: Vec::new(),
        pushed_head: None,
        landings: Vec::new(),
        reverts: Vec::new(),
        proof: ProofRecord::default(),
        stage_overrides: None,
        created_at: now.clone(),
        updated_at: now,
    }
}

/// A borrow the transition helper can take without moving the handle.
fn mut_app<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::AppHandle<R> {
    app.clone()
}

/// GRS-FR-RZXA: one page of one stream for one run, phase, and pass scope.
///
/// Read-only. It writes nothing to either stream, and the only thing it may
/// change about the run is the record of a damaged file (GRS-FR-EYNU).
// Reason: the flat named parameters are the IPC contract with the frontend `invoke()`.
#[allow(clippy::too_many_arguments)]
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn read_graduation_logs<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    phase_id: String,
    pass: serde_json::Value,
    stream: String,
    cursor: Option<logs::GraduationLogCursor>,
    limit: Option<u32>,
    query: Option<String>,
    kinds: Option<Vec<String>>,
) -> Result<logs::GraduationLogPage, String> {
    // Every refusal is reported, so a window that says it could not read the
    // log is answerable from the Logs panel. The values named here are the
    // caller's own identifiers and carry no record content.
    let refuse = |code: &str| {
        logging::log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "graduation refused a run log read",
            log_fields! {
                "run_id" => run_id.clone(),
                "phase_id" => phase_id.clone(),
                "stream" => stream.clone(),
                "code" => code.to_string(),
            },
        );
    };
    // GRS-FR-KJVN: every phase is one of the progress-bar ids, so a value
    // outside them is named back rather than answered from the wrong scope.
    if !GraduationVisualStage::from_id(&phase_id) {
        refuse(logs::read::ERR_UNKNOWN_PHASE);
        return Err(format!("{}: {phase_id}", logs::read::ERR_UNKNOWN_PHASE));
    }
    let selected = match stream.as_str() {
        "activity" => GraduationLogStream::Activity,
        "structured" => GraduationLogStream::Structured,
        _ => {
            refuse(ERR_UNKNOWN_STREAM);
            return Err(ERR_UNKNOWN_STREAM.to_string());
        }
    };
    let scope: logs::GraduationLogPassScope = match serde_json::from_value(pass) {
        Ok(scope) => scope,
        Err(_) => {
            refuse(logs::read::ERR_UNKNOWN_SCOPE);
            return Err(logs::read::ERR_UNKNOWN_SCOPE.to_string());
        }
    };

    let run = runs::load_run(&app, &run_id).inspect_err(|reason| {
        refuse(reason);
    })?;
    let fs = store_fs(&app)?;
    let paths = logs::paths_for(&app, &run_id)?;

    let page = logs::read::read_page(
        &fs,
        &paths,
        &run.logs,
        logs::read::PageRequest {
            run_id: &run_id,
            phase_id: &phase_id,
            scope: &scope,
            stream: selected,
            cursor,
            limit,
            query,
            kinds,
        },
    )
    .inspect_err(|reason| {
        refuse(reason);
    })?;

    // The shape of the answer, and no part of what it holds: no summary, no
    // structured field, and no query text reaches a diagnostic record.
    logging::log_debug(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "graduation read one page of a run log stream",
        log_fields! {
            "run_id" => run_id.clone(),
            "phase_id" => phase_id.clone(),
            "stream" => stream.clone(),
            "status" => page.status.clone(),
            "search" => page.search.clone(),
            "entries" => page.entries.len() as i64,
            "matched_total" => page.matched_total as i64,
        },
    );

    // GRS-FR-EYNU / GRS-FR-MRKO: a damaged file is recorded on the run and
    // leaves the persistence status alone. It interrupts no run, cancels no
    // agent action, and moves no run state.
    let met = page.failure.clone().filter(|_| page.status == logs::read::STATUS_UNAVAILABLE);
    if let Some(failure) = met.as_ref() {
        logging::log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "graduation could not read a run log stream whole",
            log_fields! {
                "run_id" => run_id.clone(),
                "stream" => failure.stream.as_str().to_string(),
                "code" => failure.code.clone(),
            },
        );
    }
    read_failure::record_read_failure(&app, &run_id, selected, met);
    Ok(page)
}
