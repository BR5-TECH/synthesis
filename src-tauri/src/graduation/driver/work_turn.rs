//! The work turn of a pass, and the check gate its answer passes before the
//! review (`../ai/GRL-graduation-loop.md` GRL-FR-DXLU, GRL-FR-CPXI,
//! GRL-FR-CHDT, GRL-FR-SMQK, GRL-FR-LAVF, GRL-FR-SUBP, GRL-FR-BOHV,
//! GRL-FR-FGWT, GRL-FR-BVTS, GRL-FR-LNIZ).
//!
//! Split out of `drive.rs`, which holds the two phases and their order. One
//! call drives one **gate episode**: the work turn, and the check correction
//! and the escalate correction that a refused answer gets.

use super::check_gate::{self, GateReading};
use super::check_tree::AnswerTree;
use super::corrections::{self, Corrected};
use super::dispatch::TurnRequest;
use super::drive::{pass_task, pending_correction, settings_for_dispatch, Step};
use super::stops::Stop;
use super::turns::*;
use super::*;
use crate::graduation::branch_update;
use crate::graduation::logs::{self, GraduationLogLevel, GraduationLogProducer, StructuredEvent};
use crate::graduation::plan_updates::PlanCorrectionStep;
use crate::graduation::{
    GraduationCheckCause, GraduationCheckGate, GraduationCheckGateStep, GraduationRest,
    GraduationRestCheck,
};
use std::path::PathBuf;

/// GRL-FR-SUBP: the `refusals.md` section an escalate correction carries.
pub const REFUSAL_CHECKS_ESCALATE: &str = "checks_escalate";

/// What kind of work turn is dispatched next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TurnKind {
    /// A turn the gate did not ask for, which starts a gate episode.
    Episode,
    /// GRD-FR-OERK: the turn Continue from `checks_not_passed` dispatches. It
    /// starts a gate episode and carries the check correction of the cause.
    Continued(GraduationCheckCause),
    /// GRL-FR-BVTS: the saved step of an open check gate.
    Gate(GraduationCheckGateStep, GraduationCheckCause),
    /// OPU-FR-XSRD, OPU-FR-DTYE: a saved correction turn of a plan update.
    Plan(PlanCorrectionStep),
}

fn next_kind(run: &GraduationRun) -> TurnKind {
    if let Some(correction) = run.checkpoint.plan.correction.as_ref() {
        return TurnKind::Plan(correction.step);
    }
    if let Some(gate) = run.checkpoint.check_gate.as_ref() {
        return TurnKind::Gate(gate.step, gate.cause);
    }
    match run.checkpoint.continue_check_correction {
        Some(cause) => TurnKind::Continued(cause),
        None => TurnKind::Episode,
    }
}

/// GRL-FR-DXLU: the turn that does the work, and the gate on its answer.
pub(super) async fn work_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &PathBuf,
    cancellation: &CancellationToken,
    dispatch: &dyn seams::GraduationDispatch<R>,
) -> Step {
    let mut first = true;
    loop {
        let kept = run.checkpoint.kept_answer.clone().filter(|_| first);
        // GRD-FR-XHSE: a merge run checks its pinned tips before every dispatch.
        // The check comes before the kind of the turn is read, because a restart
        // closes an open check gate (GRD-FR-HYUN). `prepare` ends a cancelled
        // loop, which restarts nothing. A kept answer dispatches no turn, so the
        // dispatch that follows it makes the check (GRD-FR-VTQS).
        if kept.is_none() && cancellation_reason(app, &run.id, cancellation).is_none() {
            match merge_restart::check_tips(app, run, worktree, merge_restart::Phase::Work) {
                merge_restart::Tips::Stand => {}
                merge_restart::Tips::Restarted => first = true,
                merge_restart::Tips::Stopped => return Step::Stop,
            }
        }
        // RBU-FR-TJOG: a pending branch update comes before the turn.
        if kept.is_none() && !update_branch(app, run, worktree, cancellation).await {
            return Step::Stop;
        }
        let kind = next_kind(run);
        // GRD-FR-VTQS: a kept answer is settled in place of a turn.
        let (corrected, tree) = if kept.is_some() {
            match super::kept_answer::settle_first(app, run, worktree, cancellation) {
                Some((corrected, tree)) => (corrected, AnswerTree::Kept(tree)),
                None => return Step::Stop,
            }
        } else {
            let Some(turn) = prepare(app, run, worktree, cancellation, kind, first) else {
                return Step::Stop;
            };
            // GXD-FR-XPUR: a turn resumes either the session it names or, for the
            // answers of an escalation, the one the run's checkpoint holds.
            let resumed =
                turn.resume.is_some() || super::turns::resume_for(run, phases::PART_WORK).is_some();
            // GRL-FR-QKDC: a refused answer is asked again once, in the same session.
            let corrected = execute_step(app, run, turn, cancellation, dispatch, resumed).await;
            (corrected, AnswerTree::Now)
        };
        first = false;
        let (outcome, bound) = match corrected {
            Corrected::Settle(outcome, bound) => (*outcome, bound),
            Corrected::Stopped => return Step::Stop,
            Corrected::Restarted => {
                first = true;
                continue;
            }
        };
        // RBU-FR-NBXR
        let outcome = branch_update::without_answer(run, outcome);
        let updating = run.checkpoint.branch_update.requested.is_some();
        // OPU-FR-QKLX: a plan correction turn records no ordinary escalation.
        let escalations = kind != TurnKind::Plan(PlanCorrectionStep::Plan);
        let origin = GraduationEscalationOrigin::Work;
        let settled =
            settle_execution_with(app, run, worktree, outcome, origin, bound, escalations);
        super::kept_answer::put_back_after_stop(app, run, kept);
        // GXD-FR-HLQI: the continued correction is spent once the answer of its
        // turn is settled: accepted, gated, or a recorded escalation. A stop
        // before that keeps it.
        let escalated = settled.is_none()
            && run.state == GraduationRunState::AwaitingAuthor
            && run.escalation.is_some();
        let spends = !updating && (settled.is_some() || escalated);
        if matches!(kind, TurnKind::Continued(_)) && spends {
            run.checkpoint.continue_check_correction = None;
            if escalated {
                let _ = crate::graduation::save_run_logged(app, run, "work_turn::work_turn");
            }
        }
        // OPU-FR-XSRD: a plan update correction turn may answer an escalation,
        // which spends the correction.
        if matches!(kind, TurnKind::Plan(_)) && escalated {
            run.checkpoint.plan.correction = None;
            let _ = crate::graduation::save_run_logged(app, run, "work_turn::work_turn");
        }
        let Some(execution) = settled else {
            // GRL-FR-ICGH: an escalation completes the turn too.
            if escalated {
                super::check_tree::after_answer(app, run, worktree, None, &tree);
                let _ = crate::graduation::save_run_logged(app, run, "work_turn::check_tree");
            }
            return Step::Stop;
        };
        // OPU-FR-DTYE: a plan correction turn resumes the last work session.
        if let Some(session) = session_of(&execution).filter(|_| run.is_change_apply()) {
            run.checkpoint.plan.last_work_session = Some(session);
        }
        // RBU-FR-NBXR, RBU-FR-CMYD: the update comes next, then a work turn
        // that continues this session.
        if updating {
            super::check_tree::after_answer(app, run, worktree, None, &tree);
            record_turn_end(app, run, worktree);
            run.checkpoint.resume = session_of(&execution);
            if let Some(gate) = run.checkpoint.check_gate.as_mut() {
                gate.resume = session_of(&execution);
            }
            let _ = crate::graduation::save_run_logged(app, run, "work_turn::branch_update");
            continue;
        }
        // GRL-FR-XWNQ: every completed answer passes the gate, on every vendor.
        let kept = run.checkpoint.check_trees.is_some();
        let reading = check_gate::judge(&execution, run.checkpoint.decisions.len(), kept);
        // GRL-FR-ICGH: saved with the end of the turn.
        // A failure, an answer with no record, and the answer of a plan turn,
        // which never reaches the gate, move no tree.
        if reading.recorded && !matches!(kind, TurnKind::Plan(_)) {
            super::check_tree::after_answer(app, run, worktree, Some(&reading.names), &tree);
        }
        record_turn_end(app, run, worktree);
        // OPU-FR-MBIY: a plan update is read in place of the check gate.
        match super::plan_turns::after_answer(app, run, worktree, &execution) {
            super::plan_turns::PlanNext::Gate => {}
            super::plan_turns::PlanNext::Stop => return Step::Stop,
            super::plan_turns::PlanNext::Correct => continue,
        }
        let escalate_step = match kind {
            TurnKind::Gate(GraduationCheckGateStep::Escalate, saved) => Some(saved),
            _ => None,
        };
        // GRL-FR-FGWT: an escalate correction whose answer is not a recorded
        // escalation rests the run, a green success included.
        let cause = match (reading.cause, escalate_step) {
            (Some(cause), _) => cause,
            (None, Some(saved)) => saved,
            (None, None) => {
                if super::check_tree::left_report_unwritten(worktree, run, &reading.names) {
                    clear_check_folder(app, run, worktree);
                }
                run.checkpoint.reported_checks = Some(reading.names);
                return accept(app, run, &execution);
            }
        };
        let step = match kind {
            TurnKind::Gate(GraduationCheckGateStep::Correct, _) => {
                Some(GraduationCheckGateStep::Escalate)
            }
            TurnKind::Gate(GraduationCheckGateStep::Escalate, _) => None,
            // GRL-FR-LAVF: one check correction in each gate episode.
            // A plan turn's answer never reaches the gate (OPU-FR-FPRX), so it
            // is read as a turn that starts an episode.
            TurnKind::Episode | TurnKind::Continued(_) | TurnKind::Plan(_) => {
                Some(GraduationCheckGateStep::Correct)
            }
        };
        if !note_gated(app, run, cause, step, &reading) {
            return Step::Stop;
        }
        let Some(step) = step else {
            rest_on_checks(app, run, cause, reading.failing);
            return Step::Stop;
        };
        // GRL-FR-BVTS: saved before the step is dispatched.
        run.checkpoint.check_gate =
            Some(GraduationCheckGate { cause, step, resume: session_of(&execution) });
        let _ = crate::graduation::save_run_logged(app, run, "work_turn::work_turn");
    }
}

/// RBU-FR-TJOG: perform the pending branch update of a run. `false` where the
/// loop goes no further.
async fn update_branch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &PathBuf,
    cancellation: &CancellationToken,
) -> bool {
    if run.checkpoint.branch_update.requested.is_none()
        || cancellation_reason(app, &run.id, cancellation).is_some()
    {
        // `prepare` ends a stopped loop, and the request stays.
        return true;
    }
    // RBU-FR-PWXD: a run that Continue queued can be paused during the fetch
    // only when it works.
    if run.state != GraduationRunState::Working && !enter_working(app, run) {
        return false;
    }
    match branch_update::perform(app, run, worktree, cancellation).await {
        branch_update::Performed::Done => {
            run.checkpoint.changed_paths = changed_paths(worktree, run);
            true
        }
        branch_update::Performed::Stopped => {
            if let Some(reason) = cancellation_reason(app, &run.id, cancellation) {
                abandon(app, run, worktree, Stop::of_reason(reason));
            }
            false
        }
        branch_update::Performed::Unrestored => {
            let code = "branch_update_not_restored";
            note_blocked(app, run, code);
            let _ = transitions::block(
                app,
                run,
                code,
                "An update of the run's branch did not end, and its files were not restored.",
                "Remove a stale Git index.lock if there is one, then continue the run.",
                phases::PART_WORK,
            );
            false
        }
    }
}

/// Compose and announce the next turn, or rest the run where it may not run.
fn prepare<'a, R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &'a PathBuf,
    cancellation: &CancellationToken,
    kind: TurnKind,
    first: bool,
) -> Option<TurnRequest<'a>> {
    // GRL-FR-WCZE: a cancelled loop composes no turn, the first one included.
    if let Some(reason) = cancellation_reason(app, &run.id, cancellation) {
        abandon(app, run, worktree, Stop::of_reason(reason));
        return None;
    }
    let settings = settings_for_dispatch(app, run, phases::PART_WORK);
    // GRL-FR-ARPX / GRL-FR-XBUE: the window was just recomputed from the
    // settings as they stand, so a budget the author lowered rests the run here
    // rather than reaching the task validation below as a fault.
    if first && run.pass_beyond_window() {
        rest_for_author(app, run);
        return None;
    }
    // GRL-FR-WOBK / GRL-FR-BVTS: a run with no total time left dispatches no
    // turn, and an open check gate stays saved for Continue.
    if time_budget::rest_if_spent(app, run, &settings, phases::PART_WORK) {
        return None;
    }
    let purpose = purpose_for(run);
    let mut input = task_input::compose_input(run, phases::PART_WORK, purpose);
    let refusal = |section: &str| prompts::prompt_section(&prompts::REFUSALS, section);
    let mut resume = None;
    match kind {
        TurnKind::Episode => {}
        TurnKind::Continued(cause) => input.check_correction = refusal(cause.correction_section()),
        TurnKind::Gate(step, cause) => {
            match step {
                GraduationCheckGateStep::Correct => {
                    input.check_correction = refusal(cause.correction_section());
                }
                GraduationCheckGateStep::Escalate => {
                    input.correction = refusal(REFUSAL_CHECKS_ESCALATE);
                }
            }
            // GRL-FR-SMQK: the session the refused turn reported.
            resume =
                run.checkpoint.check_gate.as_ref().and_then(|gate| gate.resume.as_ref()).and_then(
                    |resume| {
                        resume.session_id.clone().map(|session_id| SessionRef {
                            session_id: Some(session_id),
                            continuation_token: resume.continuation_token.clone(),
                            vendor: resume.vendor.clone(),
                        })
                    },
                );
        }
        // OPU-FR-XSRD, OPU-FR-DTYE: the correction text, the plan findings,
        // and the session to resume.
        TurnKind::Plan(_) => resume = super::plan_turns::correction_input(run, &mut input),
    }
    // OPU-FR-SKTV: the turn after Continue from a plan rest.
    super::plan_turns::attach_next_turn(run, &mut input);
    if let Err(reason) = input.validate(run.checkpoint.pass_limit) {
        note_blocked(app, run, "task_invalid");
        let _ = transitions::block(
            app,
            run,
            "task_invalid",
            reason,
            "Continue the run.",
            phases::PART_WORK,
        );
        return None;
    }
    if first && !enter_working(app, run) {
        return None;
    }
    // GRL-FR-BOHV: each correction of the gate is one more work turn.
    run.work_turns += 1;
    branch_update::handover::carried(run);
    let escalate = matches!(kind, TurnKind::Gate(GraduationCheckGateStep::Escalate, _));
    // GLG-FR-ZJTP / GLG-FR-WLFB: the record that starts the turn says what it is.
    let started = StructuredEvent::new(GraduationLogProducer::WorkTurn, "work turn started")
        .with("purpose", purpose)
        .with("turn", run.work_turns)
        .with("corrected", escalate || pending_correction(run, phases::PART_WORK))
        .with("check_correction", input.check_correction.is_some());
    if !logs::emit(app, run, started) {
        return None;
    }
    // GRL-FR-KYYW: a turn that corrects keeps the record of the turn before it.
    let continues = kind != TurnKind::Episode || corrections::will_correct(run, phases::PART_WORK);
    // GRL-FR-DWRG: an escalate correction and a plan turn run no check.
    let runs_checks =
        !matches!(kind, TurnKind::Gate(GraduationCheckGateStep::Escalate, _) | TurnKind::Plan(_));
    if runs_checks {
        // GRL-FR-XWOU: a saved answer correction ends the turn that wrote the
        // report, so it starts no episode.
        let starts_episode = matches!(kind, TurnKind::Episode | TurnKind::Continued(_))
            && !corrections::will_correct(run, phases::PART_WORK);
        input.earlier_checks =
            super::check_tree::for_turn(app, run, worktree, !continues, starts_episode);
    }
    let keeps_record = continues || !input.earlier_checks.is_empty();
    prepare_check_folder(app, run, worktree, keeps_record);
    super::plan_turns::prepare_scratch(app, run, worktree);
    // GRL-FR-EFTM / GRL-FR-SMQK: the bound is read before each dispatch.
    let bound = settings.turn_bound(run.turn_time_used_ms);
    Some(TurnRequest {
        execution_directory: worktree,
        part: phases::PART_WORK,
        input,
        bound,
        resume,
    })
}

/// Open the pass and move the run into `working`, before the first turn of
/// this loop or the kept answer that stands for it.
pub(super) fn enter_working<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) -> bool {
    // GRL-FR-ISIL: a resumed turn continues the pass it was in, so a pass
    // already open is kept rather than opened again.
    run.observability.open_pass(run.pass(), pass_task(run), crate::notes::now_rfc3339());
    let _ = transitions::enter_stage(
        app,
        run,
        observability::GraduationVisualStage::Working,
        observability::StageReason::WorkStarted,
    );
    transitions::transition(app, run, GraduationRunState::Working).is_ok()
}

/// GRL-FR-SMQK / GRL-FR-ZOBN: dispatch one turn. A resume that the executor
/// refused before it created a container ran nothing, so the turn runs once
/// more as a fresh turn in the same working copy. A turn that the vendor ran
/// as a fresh session already got that same input, so it settles on its own
/// answer.
async fn execute_step<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    turn: TurnRequest<'_>,
    cancellation: &CancellationToken,
    dispatch: &dyn seams::GraduationDispatch<R>,
    resumed: bool,
) -> Corrected {
    let retry = resumed.then(|| TurnRequest {
        execution_directory: turn.execution_directory,
        part: turn.part,
        input: turn.input.clone(),
        bound: turn.bound,
        resume: None,
    });
    let pending = corrections::will_correct(run, phases::PART_WORK);
    let corrected =
        corrections::execute_with_correction(app, run, turn, cancellation, dispatch).await;
    let Some(mut retry) = retry.filter(|_| !pending) else {
        return corrected;
    };
    let unresumed = matches!(&corrected, Corrected::Settle(outcome, _) if outcome.as_ref().as_ref().is_ok_and(|execution| {
        execution.resume_refused_before_launch()
            && execution.process_outcome != ProcessOutcome::InvalidStructuredOutput
    }));
    if !unresumed {
        return corrected;
    }
    logging::log_warn(
        app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation runs a work turn as a fresh turn: the vendor did not resume",
        log_fields! { "run_id" => run.id.clone() },
    );
    if let Some(gate) = run.checkpoint.check_gate.as_mut() {
        gate.resume = None;
    }
    // GXD-FR-XPUR: the answers of an escalation go into a fresh work turn, so
    // the session the checkpoint holds is not asked for again.
    run.checkpoint.resume = None;
    // GRD-FR-XHSE: the fresh turn is a dispatch of its own.
    match merge_restart::check_tips(app, run, retry.execution_directory, merge_restart::Phase::Work)
    {
        merge_restart::Tips::Stand => {}
        merge_restart::Tips::Restarted => return Corrected::Restarted,
        merge_restart::Tips::Stopped => return Corrected::Stopped,
    }
    let settings = settings_for_dispatch(app, run, phases::PART_WORK);
    retry.bound = settings.turn_bound(run.turn_time_used_ms);
    corrections::execute_with_correction(app, run, retry, cancellation, dispatch).await
}

/// GRL-FR-XWNQ / GRL-FR-LNIZ / GRL-FR-DNKA: an accepted answer closes the
/// gate, and its account goes to the review.
fn accept<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    execution: &TurnReport,
) -> Step {
    if let Some(gate) = run.checkpoint.check_gate.take() {
        logging::log_info(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation check gate accepted a corrected answer",
            log_fields! { "run_id" => run.id.clone(), "cause" => gate.cause.as_str() },
        );
    }
    run.checkpoint.agent_account = account_of(execution);
    branch_update::handover::accepted(run, session_of(execution));
    let _ = crate::graduation::save_run_logged(app, run, "work_turn::accept");
    if !logs::emit(
        app,
        run,
        StructuredEvent::new(GraduationLogProducer::WorkTurn, "work turn ended")
            .with("changed_paths", run.checkpoint.changed_paths.len() as u64)
            .with("hidden_paths", run.checkpoint.hidden_paths.len() as u64),
    ) {
        return Step::Stop;
    }
    Step::Continue
}

/// GLG-FR-FSZH: the refusal is in the run's own log. It carries counts and
/// never a check name or a command.
fn note_gated<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    cause: GraduationCheckCause,
    step: Option<GraduationCheckGateStep>,
    reading: &GateReading,
) -> bool {
    let next = step.map(GraduationCheckGateStep::as_str).unwrap_or("rest");
    logging::log_warn(
        app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation check gate refused a work answer",
        log_fields! {
            "run_id" => run.id.clone(),
            "cause" => cause.as_str(),
            "next" => next,
            "checks" => reading.checks as i64,
            "unfinished" => reading.unfinished as i64,
            "red" => reading.red as i64,
            "waived" => reading.waived as i64,
            "carried" => reading.names.carried.len() as i64,
        },
    );
    let part = if run.is_merge() { phases::PART_MERGE_WORK } else { phases::PART_WORK };
    let gated = StructuredEvent::new(GraduationLogProducer::StageTransition, "work answer gated")
        .at_level(GraduationLogLevel::Warn)
        .with("part", part)
        .with("cause", cause.as_str())
        .with("next", next)
        .with("checks", reading.checks as u64)
        .with("unfinished", reading.unfinished as u64)
        .with("red", reading.red as u64)
        .with("waived", reading.waived as u64)
        .with("carried", reading.names.carried.len() as u64);
    logs::emit(app, run, gated)
}

/// GRL-FR-FGWT / GRD-FR-PYJN: the gate is spent. The run rests for the author
/// with nothing reviewed and nothing committed, and keeps its queue, its
/// project slot and its checkpoint.
fn rest_on_checks<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    cause: GraduationCheckCause,
    failing: Vec<GraduationRestCheck>,
) {
    // GLG-FR-YCVA: the count of checks, never a name or a command.
    let event =
        StructuredEvent::new(GraduationLogProducer::StageTransition, "run rested for the author")
            .leaving(run.observability.current_stage)
            .with("reason", crate::graduation::REST_CHECKS_NOT_PASSED)
            .with("cause", cause.as_str())
            .with("checks", failing.len() as u64);
    // GRD-FR-IKVE: the rest is set only after its record is stored.
    if !logs::emit(app, run, event) {
        return;
    }
    logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation rested a run whose checks did not pass",
        log_fields! {
            "run_id" => run.id.clone(),
            "cause" => cause.as_str(),
            "checks" => failing.len() as i64,
        },
    );
    run.rest = Some(GraduationRest::checks_not_passed(crate::notes::now_rfc3339(), cause, failing));
    let _ = transitions::transition(app, run, GraduationRunState::AwaitingAuthor);
}

/// GRL-FR-SMQK: the session a refused turn reported.
pub(super) fn session_of(execution: &TurnReport) -> Option<GraduationResumeRef> {
    let session = execution
        .session
        .as_ref()
        .or_else(|| execution.response.as_ref().and_then(|r| r.session.as_ref()))?;
    let session_id = session.session_id.clone().filter(|id| !id.is_empty())?;
    Some(GraduationResumeRef {
        session_id: Some(session_id),
        continuation_token: session.continuation_token.clone(),
        vendor: session.vendor.clone(),
    })
}

/// GRL-FR-DNKA: the account of an accepted turn, which is its summary. A
/// blank account is none at all, so an agent that reported nothing adds no
/// empty line to the review's input.
fn account_of(execution: &TurnReport) -> Option<String> {
    execution
        .response
        .as_ref()
        .map(|r| r.summary.clone())
        .filter(|account| !account.trim().is_empty())
}

/// GRL-FR-LXWU / GRL-FR-KYYW: before a `work` or `merge_work` turn, the
/// repository hides the check folder, and the folder holds no result of an
/// unknown state.
///
/// `keeps_record` is a turn that carries `correction` or `check_correction` and
/// continues the record of the turn before it, or a turn whose check tree says
/// what changed since the record. A step that fails is
/// reported and the turn runs all the same: the review then finds the report
/// wrong or missing, which is a finding (GRL-FR-NTFD) rather than a stop.
fn prepare_check_folder<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    worktree: &std::path::Path,
    keeps_record: bool,
) {
    match checks_folder::ensure_excluded(worktree) {
        Ok(true) => logging::log_debug(
            app,
            &crate::logging::BUFFER,
            &[Domain::Backend],
            "graduation hid the check folder in the repository exclude file",
            log_fields! { "run_id" => run.id.clone() },
        ),
        Ok(false) => {}
        Err(reason) => logging::log_warn(
            app,
            &crate::logging::BUFFER,
            &[Domain::Backend],
            "graduation could not hide the check folder",
            log_fields! { "run_id" => run.id.clone(), "reason" => reason },
        ),
    }
    if !keeps_record {
        clear_check_folder(app, run, worktree);
    }
}

/// GRL-FR-KYYW, GRL-FR-XWOU: remove the check folder of the working copy.
fn clear_check_folder<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    worktree: &std::path::Path,
) {
    match checks_folder::clear(worktree) {
        Ok(removed) => logging::log_debug(
            app,
            &crate::logging::BUFFER,
            &[Domain::Backend],
            "graduation emptied the check folder",
            log_fields! { "run_id" => run.id.clone(), "removed" => removed },
        ),
        Err(reason) => logging::log_warn(
            app,
            &crate::logging::BUFFER,
            &[Domain::Backend],
            "graduation could not empty the check folder",
            log_fields! { "run_id" => run.id.clone(), "reason" => reason },
        ),
    }
}
