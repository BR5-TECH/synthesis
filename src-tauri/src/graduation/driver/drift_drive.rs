//! The loop of a drift run (`../ai/GRL-graduation-loop.md` GRL-FR-VCTL;
//! `../core/GRD-graduation.md` GRD-FR-GVUS, GRD-FR-DWAQ;
//! `../core/DRF-drift-checks.md` DRF-FR-XQZZ to DRF-FR-SNGH).
//!
//! The check is the truth of what is done: each step is stored before the next
//! one starts, and the loop asks the check what comes next. So a run that gave
//! its slot back, that the author paused, or that a new process continues goes on
//! with the first part that is not finished.

use std::collections::BTreeSet;
use std::time::Instant;

use super::drift_checkout::{self, DriftCheckout};
use super::drift_turn::{ask, rest, Asked, Question, Read};
use super::stops::Stop;
use super::turns::cancellation_reason;
use super::*;
use crate::factory::drift::answers::{
    check_findings, read_findings, read_scope, Checked, Findings, Known,
};
use crate::factory::drift::input::{to_test, CheckInput};
use crate::factory::drift::model::{Area, EndReason};
use crate::factory::drift::progress::Next;
use crate::factory::drift::run_side;
use crate::factory::FactoryError;
use crate::graduation::logs::{self, GraduationLogLevel, GraduationLogProducer, StructuredEvent};
use crate::graduation::GraduationFailure;
use crate::project_scope::ProjectStores;

pub(crate) const FAIL_CHECKOUT: &str = "drift_checkout_failed";
pub(crate) const FAIL_TOTAL_TIME: &str = "total_time_limit";

/// What the loop does after a step.
enum Step {
    Next,
    Stop,
}

/// What each step of one dispatch reads.
struct Work<'a, R: tauri::Runtime> {
    app: &'a tauri::AppHandle<R>,
    check_id: String,
    checkout: DriftCheckout,
    input: CheckInput,
    cancellation: &'a CancellationToken,
    dispatch: &'a dyn seams::GraduationDispatch<R>,
}

/// GRL-FR-VCTL: drive a drift run until it ends, rests, or gives its slot back.
pub(super) async fn drive<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    cancellation: &CancellationToken,
    dispatch: &dyn seams::GraduationDispatch<R>,
) {
    let Some(check_id) = run.drift.as_ref().map(|data| data.check_id.clone()) else {
        return;
    };
    // GRL-FR-VCTL: each turn has a new session, so nothing of a stopped turn is
    // carried into the next dispatch.
    run.checkpoint.answer_correction = None;
    run.checkpoint.resume = None;
    let check = match run_side::check_of(app, &check_id) {
        Ok(check) => check,
        Err(error) => return fail_on_state(app, run, &error),
    };
    if !pin(app, run) {
        return;
    }
    let dispatched = StructuredEvent::new(GraduationLogProducer::QueueWait, "run dispatched")
        .with("parts", check.parts.len() as u64);
    if !logs::emit(app, run, dispatched) {
        return;
    }
    if let Some(reason) = cancellation_reason(app, &run.id, cancellation) {
        return rest(app, run, Stop::of_reason(reason));
    }
    let _ = transitions::enter_stage(
        app,
        run,
        observability::GraduationVisualStage::Working,
        observability::StageReason::WorkStarted,
    );
    if transitions::transition(app, run, GraduationRunState::Working).is_err() {
        return;
    }
    let commit = run.drift.as_ref().and_then(|data| data.commit.clone()).unwrap_or_default();
    if let Err(error) = run_side::started(app, &check_id, &commit) {
        return fail_on_state(app, run, &error);
    }
    let checkout = match drift_checkout::obtain(app, run) {
        Ok(checkout) => checkout,
        Err(reason) => return fail_on_checkout(app, run, reason),
    };
    let input = CheckInput::read(app, &check.request, &checkout.sources);
    let work = Work { app, check_id, checkout, input, cancellation, dispatch };
    loop {
        if let Some(reason) = cancellation_reason(app, &run.id, cancellation) {
            return rest(app, run, Stop::of_reason(reason));
        }
        let check = match run_side::check_of(app, &work.check_id) {
            Ok(check) => check,
            Err(error) => return fail_on_state(app, run, &error),
        };
        let next = check.next();
        // GRU-FR-YREV: the part in work, for a surface that shows the run.
        if let Some(data) = run.drift.as_mut() {
            data.parts = check.parts.len() as u32;
            if let Next::Part(at) = next {
                data.part = at as u32 + 1;
            }
        }
        let step = match next {
            Next::End(end) => return complete(app, run, &work.check_id, end),
            Next::Fail => {
                let last = check.parts.iter().rev().find_map(|part| part.cause.clone());
                let code = last.unwrap_or_else(|| "agent_reported_failure".to_string());
                return fail(
                    app,
                    run,
                    &code,
                    "The agent could not check the parts one after the other.",
                );
            }
            Next::Scope | Next::Part(_) => {
                if crate::graduation::save_run_logged(app, run, "drift_drive::drive").is_err() {
                    return;
                }
                match next {
                    Next::Part(at) => part_step(&work, run, at).await,
                    _ => scope_step(&work, run).await,
                }
            }
        };
        match step {
            Ok(Step::Next) => {}
            Ok(Step::Stop) => return,
            Err(error) => return fail_on_state(app, run, &error),
        }
        // GRD-FR-GVUS: only after a part, and only where there is more to do.
        let goes_on = matches!(run_side::next(app, &work.check_id), Ok(Next::Part(_)));
        if matches!(next, Next::Part(_))
            && goes_on
            && crate::graduation::drift_slot_is_wanted(app)
            && give_slot_back(app, run, cancellation)
        {
            return;
        }
    }
}

/// What an answer of a turn can name.
fn known_of<'a, R: tauri::Runtime>(work: &'a Work<'_, R>) -> Known<'a> {
    let (sources, features) = (&work.checkout.sources, &work.input.feature_ids);
    let specifications = &work.input.specification_paths;
    Known { area: Area::Built, sources, features, specifications, plan: None }
}

/// DRF-FR-UNEL: one record for the end of a step.
fn note_step<R: tauri::Runtime>(
    work: &Work<'_, R>,
    run: &GraduationRun,
    step: &str,
    outcome: &str,
    started: Instant,
    counts: crate::logging::Fields,
) {
    let mut fields = log_fields! {
        "run_id" => run.id.clone(),
        "check_id" => work.check_id.clone(),
        "step" => step.to_string(),
        "part" => run.drift.as_ref().map(|data| data.part).unwrap_or_default() as i64,
        "outcome" => outcome.to_string(),
        "ms" => started.elapsed().as_millis() as u64,
    };
    fields.extend(counts);
    logging::log_info(
        work.app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "drift step ended",
        fields,
    );
}

/// DRF-FR-UNEL: and one for its start.
fn note_start<R: tauri::Runtime>(work: &Work<'_, R>, run: &GraduationRun, step: &str) -> Instant {
    logging::log_debug(
        work.app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "drift step started",
        log_fields! { "run_id" => run.id.clone(), "step" => step.to_string() },
    );
    Instant::now()
}

/// DRF-FR-NYEK: the total time is used. The check ends with what it has.
fn time_is_up<R: tauri::Runtime>(
    work: &Work<'_, R>,
    run: &mut GraduationRun,
) -> Result<Step, FactoryError> {
    match run_side::check_of(work.app, &work.check_id)?.time_is_up() {
        Some(end) => complete(work.app, run, &work.check_id, end),
        None => fail(
            work.app,
            run,
            FAIL_TOTAL_TIME,
            "The run used its total time before it checked one part.",
        ),
    }
    Ok(Step::Stop)
}

/// DRF-FR-XQZZ, DRF-FR-EUAP: the scope step. It has no part to fail, so its
/// failure ends the run.
async fn scope_step<R: tauri::Runtime>(
    work: &Work<'_, R>,
    run: &mut GraduationRun,
) -> Result<Step, FactoryError> {
    let started = note_start(work, run, phases::PART_DRIFT_SCOPE);
    let (_, file) = crate::factory::drift::load_home(work.app)?;
    let sources = &work.checkout.sources;
    let question = Question {
        directory: &work.checkout.directory,
        part: phases::PART_DRIFT_SCOPE,
        context: work.input.context(&file, &work.check_id, None, sources),
    };
    let known = known_of(work);
    let read = |result: &serde_json::Value| match read_scope(result, &known) {
        Ok(parts) => Read { usable: Some(parts), problems: Vec::new() },
        Err(problems) => Read { usable: None, problems },
    };
    let asked = ask(work.app, run, question, read, work.cancellation, work.dispatch).await;
    let note = |run: &GraduationRun, outcome: &str, parts: usize| {
        let counts = log_fields! { "parts" => parts };
        note_step(work, run, phases::PART_DRIFT_SCOPE, outcome, started, counts);
    };
    match asked {
        Asked::Answer(parts) => {
            note(run, "ok", parts.len());
            run_side::scoped(work.app, &work.check_id, parts)?;
            Ok(Step::Next)
        }
        Asked::Failed(cause) => {
            note(run, &cause, 0);
            fail(work.app, run, &cause, "The agent could not divide the request into parts.");
            Ok(Step::Stop)
        }
        Asked::TimeSpent => {
            note(run, FAIL_TOTAL_TIME, 0);
            time_is_up(work, run)
        }
        Asked::Rested => {
            note(run, "stopped", 0);
            Ok(Step::Stop)
        }
    }
}

/// DRF-FR-GHUJ, DRF-FR-YGBV: the compare step of one part, and its confirm step
/// where it gave a difference.
async fn part_step<R: tauri::Runtime>(
    work: &Work<'_, R>,
    run: &mut GraduationRun,
    at: usize,
) -> Result<Step, FactoryError> {
    let sources = &work.checkout.sources;
    let known = known_of(work);
    let (_, file) = crate::factory::drift::load_home(work.app)?;
    let context = work.input.context(&file, &work.check_id, Some(at), sources);
    let earlier: BTreeSet<String> =
        context.earlier_differences.iter().map(|entry| entry.id.clone()).collect();
    let read = |result: &serde_json::Value, tested: Option<&BTreeSet<String>>| {
        let mut findings = match read_findings(result) {
            Ok(findings) => findings,
            Err(problems) => return Read { usable: None, problems },
        };
        let found = std::mem::take(&mut findings.differences);
        let mut checked = check_findings(found, &known, &earlier, tested);
        let problems = std::mem::take(&mut checked.problems);
        Read { usable: Some((findings, checked)), problems }
    };

    let question = Question {
        directory: &work.checkout.directory,
        part: phases::PART_DRIFT_COMPARE,
        context: context.clone(),
    };
    let compared = turn(work, run, question, |result| read(result, None)).await;
    let (findings, found) = match settle(work, run, at, compared)? {
        Ok(answer) => answer,
        Err(step) => return Ok(step),
    };
    let (mut dropped, mut same) = (found.wrong, found.same);
    let mut confirmed = Vec::new();
    if !found.good.is_empty() {
        let mut context = context;
        context.differences = to_test(&found.good, sources);
        let tested: BTreeSet<String> =
            context.differences.iter().filter_map(|d| d.id.clone()).collect();
        let question = Question {
            directory: &work.checkout.directory,
            part: phases::PART_DRIFT_CONFIRM,
            context,
        };
        let answer = turn(work, run, question, |result| read(result, Some(&tested))).await;
        let (_, tested) = match settle(work, run, at, answer)? {
            Ok(answer) => answer,
            Err(step) => return Ok(step),
        };
        dropped += tested.wrong;
        same.extend(tested.same);
        confirmed = tested.good;
    }
    let report = run_side::part_checked(
        work.app,
        &work.check_id,
        at,
        &findings,
        (confirmed, same),
        dropped,
        sources,
    )?;
    logging::log_info(
        work.app,
        &crate::logging::BUFFER,
        &[Domain::Backend],
        "drift part checked",
        log_fields! {
            "run_id" => run.id.clone(),
            "check_id" => work.check_id.clone(),
            "part" => at as i64 + 1,
            "added" => report.added as i64,
            "old_text" => report.old_text as i64,
            "dropped" => dropped as i64,
            "more" => findings.more,
        },
    );
    Ok(Step::Next)
}

type PartAnswer = (Findings, Checked);

/// One turn of a part, with its records.
async fn turn<R: tauri::Runtime>(
    work: &Work<'_, R>,
    run: &mut GraduationRun,
    question: Question<'_>,
    read: impl Fn(&serde_json::Value) -> Read<PartAnswer>,
) -> Asked<PartAnswer> {
    let step = question.part;
    let started = note_start(work, run, step);
    let asked = ask(work.app, run, question, read, work.cancellation, work.dispatch).await;
    let (outcome, counts) = match &asked {
        Asked::Answer((findings, checked)) => (
            "ok".to_string(),
            log_fields! {
                "differences" => checked.good.len(),
                "same" => checked.same.len(),
                "wrong" => checked.wrong,
                "read_paths" => findings.read_paths.len(),
                "not_checked" => findings.not_checked.len(),
            },
        ),
        Asked::Failed(cause) => (cause.clone(), log_fields! {}),
        Asked::TimeSpent => (FAIL_TOTAL_TIME.to_string(), log_fields! {}),
        Asked::Rested => ("stopped".to_string(), log_fields! {}),
    };
    note_step(work, run, step, &outcome, started, counts);
    asked
}

/// DRF-FR-SNGH: the answer of a turn of a part, or what its end means. A failed
/// turn sets the part to `not_checked`, and the loop goes on.
fn settle<R: tauri::Runtime>(
    work: &Work<'_, R>,
    run: &mut GraduationRun,
    at: usize,
    asked: Asked<PartAnswer>,
) -> Result<Result<PartAnswer, Step>, FactoryError> {
    match asked {
        Asked::Answer(answer) => Ok(Ok(answer)),
        Asked::Failed(cause) => {
            run_side::part_failed(work.app, &work.check_id, at, &cause)?;
            Ok(Err(Step::Next))
        }
        Asked::TimeSpent => time_is_up(work, run).map(Err),
        Asked::Rested => Ok(Err(Step::Stop)),
    }
}

/// DRF-FR-TYFD: pin the commit of the active worktree at the first dispatch.
fn pin<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &mut GraduationRun) -> bool {
    if run.drift.as_ref().is_some_and(|data| data.commit.is_some()) {
        return true;
    }
    match drift_checkout::active_commit(app) {
        Ok(commit) => {
            if let Some(data) = run.drift.as_mut() {
                data.commit = Some(commit.to_string());
            }
            crate::graduation::save_run_logged(app, run, "drift_drive::pin").is_ok()
        }
        Err(reason) => {
            fail_on_checkout(app, run, reason);
            false
        }
    }
}

/// GRD-FR-GVUS: the run goes back to the queue with no slot, and keeps its place
/// and its checkout. Answers whether it did.
fn give_slot_back<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    cancellation: &CancellationToken,
) -> bool {
    let event =
        StructuredEvent::new(GraduationLogProducer::StageTransition, "run gave its slot back")
            .leaving(run.observability.current_stage);
    if !logs::emit(app, run, event) {
        return true;
    }
    // A pause is written under the same hold, so it is not lost under this move.
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    if cancellation_reason(app, &run.id, cancellation).is_some() {
        return false;
    }
    logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[Domain::Backend],
        "graduation gave the slot of a drift run back",
        log_fields! { "run_id" => run.id.clone() },
    );
    transitions::transition(app, run, GraduationRunState::Queued).is_ok()
}

/// DRF-FR-NYEK: store the reason of the end, and complete the run.
fn complete<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    check_id: &str,
    end: EndReason,
) {
    if let Err(error) = run_side::ended(app, check_id, end) {
        return fail_on_state(app, run, &error);
    }
    let _ = transitions::enter_stage(
        app,
        run,
        observability::GraduationVisualStage::Done,
        observability::StageReason::Finished,
    );
    let _ = transitions::transition(app, run, GraduationRunState::Completed);
    logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[Domain::Backend],
        "graduation completed a drift run",
        log_fields! { "run_id" => run.id.clone(), "end" => end.as_str() },
    );
}

fn fail_on_state<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    error: &FactoryError,
) {
    fail(app, run, &error.code, "The application could not read or write the check of this run.");
}

fn fail_on_checkout<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    reason: String,
) {
    logging::log_error(
        app,
        &crate::logging::BUFFER,
        &[Domain::Backend],
        "graduation could not make the checkout of a drift run",
        log_fields! { "run_id" => run.id.clone(), "reason" => reason },
    );
    fail(app, run, FAIL_CHECKOUT, "The application could not make a checkout of the project.");
}

/// DRF-FR-SNGH, GRD-FR-DWAQ: end the run `failed`. What the check has stays.
fn fail<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    code: &str,
    message: &str,
) {
    logging::log_warn(
        app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation failed a drift run",
        log_fields! { "run_id" => run.id.clone(), "code" => code.to_string() },
    );
    run.failure = Some(GraduationFailure {
        code: code.to_string(),
        message: message.to_string(),
        retryable: false,
    });
    let failed = StructuredEvent::new(GraduationLogProducer::StageTransition, "run failed")
        .at_level(GraduationLogLevel::Error)
        .leaving(run.observability.current_stage)
        .with("code", code.to_string());
    let _ = logs::emit(app, run, failed);
    let _ = transitions::enter_stage(
        app,
        run,
        observability::GraduationVisualStage::Done,
        observability::StageReason::Ended,
    );
    let _ = transitions::transition(app, run, GraduationRunState::Failed);
}
