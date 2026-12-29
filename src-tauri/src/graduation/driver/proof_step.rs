//! The proof step (`POD-proof-of-delivery.md`, `GXD-graduation-execution.md`
//! GXD-FR-KOEX).
//!
//! One `proof` turn after the commit of a `ready` review, in the working copy
//! that holds the committed work. The host stores the page it writes beside the
//! source task of the run (POD-FR-YQXC) and commits nothing. The step never
//! changes the verdict and never reverts a commit: it ends with a saved page or
//! a missing one, and the run moves to `completed` either way.

use super::dispatch::TurnRequest;
use super::turns::*;
use super::*;
use crate::graduation::logs::{self, GraduationLogLevel, GraduationLogProducer, StructuredEvent};
use crate::graduation::proof::{self as pod, git as proof_git};
use crate::graduation::{ProofRecord, ProofState};
use crate::logging::LogLevel;
use crate::tasks::proof::StoredProofRecord;
use std::collections::BTreeSet;
use std::path::Path;

/// Who drives the step, and so what the run does when it ends.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProofDriver {
    /// POD-FR-JUWC: the loop, after the commit. The run is `proving` and moves
    /// to `completed` when the step ends.
    Loop,
    /// POD-FR-FBSH: `restart_proof_step`. The run stays `completed`.
    Restart,
}

/// How one proof turn ended.
enum Ended {
    /// POD-FR-IRCO: the turn completed. The page is read next.
    Completed,
    /// POD-FR-VSOX: a missing page, with its error code.
    Missing(&'static str),
    /// POD-FR-VSOX: a missing page of a restarted step whose container may
    /// still run. Nothing of the working copy is touched (GRD-FR-PDNY).
    MissingUntouched(&'static str),
    /// POD-FR-HERX: a pause, a stage time limit, or a shutdown. The run rests
    /// `interrupted` and resumes at the proof step.
    Interrupted(GraduationInterruptionReason, &'static str),
    /// The run left the loop's hands: it was discarded, or a container may
    /// still run. The loop writes nothing more.
    Gone,
}

/// POD-FR-JUWC / POD-FR-FBSH: run the proof step of `run` in `worktree`.
pub(crate) async fn prove<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    cancellation: &CancellationToken,
    dispatch: &dyn seams::GraduationDispatch<R>,
    driver: ProofDriver,
) {
    // POD-FR-HERX: a stop before the turn rests the run at the proof step.
    if driver == ProofDriver::Loop {
        if let Some(reason) = cancellation_reason(app, &run.id, cancellation) {
            rest_at_proof(app, run, reason, stops::detail_of(reason));
            return;
        }
        run.checkpoint.resume_part = Some(phases::PART_PROOF.to_string());
    }
    // A run that an earlier build stopped at this step recorded no task.
    let task_id = run.proof.task_id.clone().or_else(|| pod::source_task(app, run));
    let Some(task_id) = task_id else {
        run.proof = ProofRecord::default();
        end_step(app, run, driver);
        return;
    };
    // POD-FR-DZLU: the step records `running` and announces it.
    run.proof = ProofRecord::of_state(ProofState::Running, Some(task_id));
    if crate::graduation::save_run_logged(app, run, "proof_step::begin").is_err() {
        return;
    }
    pod::log_step(app, LogLevel::Info, "proof of delivery step started", &run.id, log_fields! {});
    let started = StructuredEvent::new(GraduationLogProducer::WorkTurn, "proof started");
    // A driven run that could not store the record rests on it. A restarted
    // step stands in a `completed` run, which no rest moves, so it goes on.
    if !logs::emit(app, run, started) && driver == ProofDriver::Loop {
        return;
    }
    // POD-FR-JZRN: before a restarted turn, what differs from the head is the
    // author's, and the step keeps it. A driven run holds its stream.
    let before = if driver == ProofDriver::Restart {
        match proof_git::dirty_paths(worktree) {
            Ok(paths) => paths,
            // With no knowledge of the author's work, no turn runs and nothing
            // is discarded.
            Err(_) => {
                pod::log_step(
                    app,
                    LogLevel::Warn,
                    "proof of delivery could not read the working copy",
                    &run.id,
                    log_fields! {},
                );
                let code = crate::graduation::PROOF_LAUNCH_FAILED;
                return end_missing(app, run, None, code, driver);
            }
        }
    } else {
        BTreeSet::new()
    };
    let ended = dispatch_proof(app, run, worktree, cancellation, dispatch, driver).await;
    let changes = Changes { worktree, before: &before };
    match ended {
        Ended::Gone => {}
        Ended::Interrupted(reason, detail) => rest_at_proof(app, run, reason, detail),
        Ended::Missing(code) => end_missing(app, run, Some(&changes), code, driver),
        Ended::MissingUntouched(code) => end_missing(app, run, None, code, driver),
        Ended::Completed => keep_page(app, run, &changes, driver),
    }
}

/// POD-FR-JZRN: the working copy of the step, and the paths that differed
/// from its head before the turn.
struct Changes<'a> {
    worktree: &'a Path,
    before: &'a BTreeSet<String>,
}

/// GXD-FR-KOEX: compose and dispatch the one `proof` turn, and read how it
/// ended.
async fn dispatch_proof<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    cancellation: &CancellationToken,
    dispatch: &dyn seams::GraduationDispatch<R>,
    driver: ProofDriver,
) -> Ended {
    let work_commit = match proof_git::work_commit_of(worktree, run) {
        Ok(commit) => commit,
        Err(_) => return Ended::Missing(crate::graduation::PROOF_LAUNCH_FAILED),
    };
    // POD-FR-TZAV: `prove` records the source task before the turn.
    let task_id = run.proof.task_id.clone().unwrap_or_default();
    let change = pod::task_base::task_change(app, run, &task_id, worktree, &work_commit);
    let input = proof_input::compose_proof_input(run, change, &work_commit);
    if input.validate(run.checkpoint.pass_limit).is_err() {
        return Ended::Missing(crate::graduation::PROOF_LAUNCH_FAILED);
    }
    let settings = super::drive::settings_for_dispatch(app, run, phases::PART_PROOF);
    let bound = settings.turn_bound(run.turn_time_used_ms);
    // GRL-FR-WOBK: a run with no total time left dispatches no turn.
    if bound.limit_ms == 0 {
        return Ended::Missing(crate::graduation::PROOF_TIMED_OUT);
    }
    let turn = TurnRequest {
        execution_directory: worktree,
        part: phases::PART_PROOF,
        input,
        bound,
        resume: None,
    };
    let outcome = super::dispatch::execute(app, run, turn, cancellation, dispatch).await;
    // GRD-FR-EWTN: a discarded run takes nothing of what the turn answered. A
    // restarted step stands in a `completed` run, so it asks for a discard.
    let gone = match driver {
        ProofDriver::Loop => discarded_meanwhile(app, run),
        ProofDriver::Restart => crate::graduation::load_run(app, &run.id)
            .is_ok_and(|stored| stored.state == GraduationRunState::Discarded),
    };
    if gone {
        return Ended::Gone;
    }
    // GRD-FR-PDNY: a container that may still run rests a driven run.
    if super::moved_on::container_left(&outcome) {
        if driver == ProofDriver::Restart {
            return Ended::MissingUntouched(crate::graduation::PROOF_TURN_FAILED);
        }
        super::moved_on::rest_on_running_container(app, run, None);
        return Ended::Gone;
    }
    // POD-FR-HERX: a stop that the author or the application made stands,
    // whatever the turn answered.
    if driver == ProofDriver::Loop {
        if let Some(reason) = cancellation_reason_of(app, &run.id)
            .filter(|_| cancellation.is_cancelled())
            .or_else(|| stored_stop(app, run))
        {
            return Ended::Interrupted(reason, stops::detail_of(reason));
        }
    }
    // POD-FR-PEOG: a question is recorded in the log of the run, and the run
    // does not move to `awaiting_author`.
    let asked = outcome
        .as_ref()
        .ok()
        .and_then(|execution| execution.response.as_ref())
        .and_then(|response| response.escalation.as_ref());
    if let Some(escalation) = asked {
        let questions: Vec<String> =
            escalation.questions.iter().map(|question| question.question.clone()).collect();
        let _ = logs::emit(
            app,
            run,
            StructuredEvent::new(GraduationLogProducer::WorkTurn, "proof asked a question")
                .at_level(GraduationLogLevel::Warn)
                .with("reason", escalation.reason.clone())
                .with("questions", questions),
        );
    }
    classify(outcome, bound, driver)
}

/// The stop a command wrote on the stored run while the turn ran.
fn stored_stop<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Option<GraduationInterruptionReason> {
    let stored = crate::graduation::load_run(app, &run.id).ok()?;
    (stored.state == GraduationRunState::Interrupted)
        .then_some(stored.interruption.map(|i| i.reason))
        .flatten()
}

/// POD-FR-VSOX, POD-FR-PEOG, POD-FR-HERX: how the outcome of the turn ends
/// the step.
fn classify(
    outcome: Result<TurnReport, TurnFailure>,
    bound: settings::TurnBound,
    driver: ProofDriver,
) -> Ended {
    let execution = match outcome {
        Ok(execution) => execution,
        Err(_) => return Ended::Missing(crate::graduation::PROOF_LAUNCH_FAILED),
    };
    match execution.process_outcome {
        ProcessOutcome::Completed => {
            let asked = execution.response.as_ref().is_some_and(|r| r.escalation.is_some());
            if asked {
                Ended::Missing(crate::graduation::PROOF_ASKED_QUESTION)
            } else {
                Ended::Completed
            }
        }
        // POD-FR-HERX: the stage time limit rests a driven run. The total time
        // of the run, and every limit of a restart, end the step as missing.
        ProcessOutcome::Timeout if driver == ProofDriver::Loop && !bound.total_governs => {
            Ended::Interrupted(
                GraduationInterruptionReason::ExecutionTimeout,
                "The proof step reached the stage time limit.",
            )
        }
        ProcessOutcome::Timeout => Ended::Missing(crate::graduation::PROOF_TIMED_OUT),
        _ => Ended::Missing(crate::graduation::PROOF_TURN_FAILED),
    }
}

/// POD-FR-HERX: rest the run `interrupted`, to resume at the proof step.
fn rest_at_proof<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    reason: GraduationInterruptionReason,
    detail: &str,
) {
    run.checkpoint.resume_part = Some(phases::PART_PROOF.to_string());
    run.proof = ProofRecord::of_state(ProofState::Pending, run.proof.task_id.clone());
    pod::log_step(
        app,
        LogLevel::Info,
        "proof of delivery step interrupted",
        &run.id,
        log_fields! { "reason" => reason.as_str() },
    );
    let _ = transitions::interrupt(app, run, reason, detail);
}

/// POD-FR-IRCO: read the page, then store it beside the source task, or end
/// as missing.
fn keep_page<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    changes: &Changes<'_>,
    driver: ProofDriver,
) {
    let path = crate::graduation::proof_path(&run.id);
    let bytes = match read_written_page(changes.worktree, &path) {
        Ok(bytes) => bytes,
        Err(code) => return end_missing(app, run, Some(changes), code, driver),
    };
    // POD-FR-JZRN: the step leaves nothing of the turn in the working copy.
    clean(app, run, changes);
    let Some(task_id) = run.proof.task_id.clone() else {
        return end_missing(app, run, None, crate::graduation::PROOF_STORE_FAILED, driver);
    };
    // POD-FR-YQXC, POD-FR-SIMY: the host write of the stored proof.
    if let Err(code) = store_page(app, run, &task_id, &bytes) {
        return end_missing(app, run, None, code, driver);
    }
    let size = bytes.len() as u64;
    run.proof = ProofRecord::saved(&task_id, size);
    pod::log_step(
        app,
        LogLevel::Info,
        "proof of delivery page saved",
        &run.id,
        log_fields! { "size" => size },
    );
    let _ = logs::emit(
        app,
        run,
        StructuredEvent::new(GraduationLogProducer::Commit, "proof saved").with("size", size),
    );
    end_step(app, run, driver);
}

/// POD-FR-YQXC: store the page and its record in the folder of the source
/// task. The sync of `synthesis` commits and pushes it on its own
/// (POD-FR-CTEJ).
fn store_page<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    task_id: &str,
    bytes: &[u8],
) -> Result<(), &'static str> {
    let record = StoredProofRecord {
        run_id: run.id.clone(),
        run_name: run.listing_name(),
        run_created_at: run.created_at.clone(),
        change: pod::change_of(app, run),
        saved_at: crate::notes::now_rfc3339(),
    };
    let stored = crate::factory::settings::project_root(app).map_err(|_| ()).and_then(|root| {
        crate::tasks::proof::write_stored_proof(&root, task_id, bytes, &record).map_err(|_| ())
    });
    stored.map_err(|()| {
        // POD-FR-CTEJ, POD-FR-JFLC: no text of the page and no path.
        pod::log_step(
            app,
            LogLevel::Warn,
            "proof of delivery page could not be stored",
            &run.id,
            log_fields! { "task_id" => task_id.to_string() },
        );
        crate::graduation::PROOF_STORE_FAILED
    })
}

/// POD-FR-JZRN: remove the page of the turn, also where an ignore rule of the
/// project keeps it out of the changes, then discard each other change.
fn clean<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun, changes: &Changes<'_>) {
    if let Ok(fs) = crate::fs::FsAccess::builder().owned_root(changes.worktree).build() {
        let path = crate::graduation::proof_path(&run.id);
        let _ = fs.delete_path(changes.worktree.join(path), false);
    }
    discard(app, run, changes);
}

/// POD-FR-IRCO: the page the turn wrote, or the code of a missing page.
fn read_written_page(worktree: &Path, path: &str) -> Result<Vec<u8>, &'static str> {
    let fs = crate::fs::FsAccess::builder()
        .allow_root(worktree)
        .build()
        .map_err(|_| crate::graduation::PROOF_FILE_MISSING)?;
    // The page is agent output, so a link or a special file is not read.
    let bytes = fs
        .read_regular_bytes(worktree.join(path), PAGE_READ_LIMIT)
        .map_err(|_| crate::graduation::PROOF_FILE_MISSING)?;
    if pod::is_html(&bytes) {
        Ok(bytes)
    } else {
        Err(crate::graduation::PROOF_NOT_HTML)
    }
}

/// The most bytes the step reads of a page. POD sets no size, so the bound is
/// a guard of the host's memory alone.
const PAGE_READ_LIMIT: u64 = 256 * 1024 * 1024;

/// POD-FR-JZRN / POD-FR-JFLC: discard what the turn changed, and log the count
/// of paths, never a path.
fn discard<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    changes: &Changes<'_>,
) {
    match proof_git::discard_except(changes.worktree, changes.before) {
        Ok(0) => {}
        Ok(count) => pod::log_step(
            app,
            LogLevel::Warn,
            "proof of delivery discarded the changes of the turn",
            &run.id,
            log_fields! { "paths" => count as u64 },
        ),
        Err(_) => pod::log_step(
            app,
            LogLevel::Warn,
            "proof of delivery could not discard the changes of the turn",
            &run.id,
            log_fields! {},
        ),
    }
}

/// POD-FR-VSOX: record a missing page and end the step. The stored proof of the
/// task stays as it is (POD-FR-YQXC).
fn end_missing<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    changes: Option<&Changes<'_>>,
    code: &'static str,
    driver: ProofDriver,
) {
    if let Some(changes) = changes {
        clean(app, run, changes);
    }
    run.proof = ProofRecord::missing(run.proof.task_id.clone(), code);
    pod::log_step(
        app,
        LogLevel::Warn,
        "proof of delivery page missing",
        &run.id,
        log_fields! { "code" => code },
    );
    let _ = logs::emit(
        app,
        run,
        StructuredEvent::new(GraduationLogProducer::WorkTurn, "proof missing")
            .at_level(GraduationLogLevel::Warn)
            .with("code", code),
    );
    end_step(app, run, driver);
}

/// POD-FR-JUWC: a driven run moves to `completed`; a restarted step leaves the
/// run `completed` and saves the record (POD-FR-DZLU).
fn end_step<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    driver: ProofDriver,
) {
    match driver {
        ProofDriver::Loop => {
            run.checkpoint.resume_part = None;
            let _ = transitions::enter_stage(
                app,
                run,
                observability::GraduationVisualStage::Done,
                observability::StageReason::Finished,
            );
            // GRD-FR-PXQN: a direct run records its landing in the write that
            // completes it.
            crate::graduation::landings::record_direct_landing(run);
            let _ = transitions::transition(app, run, GraduationRunState::Completed);
        }
        ProofDriver::Restart => {
            let _ = crate::graduation::save_run_logged(app, run, "proof_step::end");
        }
    }
}

/// POD-FR-DZLU: the claim a restarted proof step holds on the queue of its
/// run. `None` where another run holds the queue, or no slot is free.
pub(crate) fn claim_for_restart<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Option<RestartClaim> {
    let queue_key = run.queue_key();
    let ticket = super::claim::claim(app, &run.id, &queue_key)?;
    Some(RestartClaim { ticket, queue_key })
}

/// POD-FR-DZLU: the claim of one restarted proof step.
pub(crate) struct RestartClaim {
    ticket: super::claim::LoopTicket,
    queue_key: String,
}

/// POD-FR-FBSH / POD-FR-DZLU: run a restarted proof step, then give the queue
/// back and offer the slots again. With `blocking`, on the calling thread.
pub(crate) fn run_restart<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: GraduationRun,
    worktree: std::path::PathBuf,
    claim: RestartClaim,
    dispatch: Arc<dyn seams::GraduationDispatch<R>>,
    blocking: bool,
) {
    let app = app.clone();
    let job = move || {
        let RestartClaim { ticket, queue_key } = claim;
        let super::claim::LoopTicket { cancellation, loop_id } = ticket;
        let mut run = run;
        let end = super::claim::LoopEnd {
            app: &app,
            run_id: &run.id.clone(),
            stream_id: &queue_key,
            loop_id,
        };
        if let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
            runtime.block_on(prove(
                &app,
                &mut run,
                &worktree,
                &cancellation,
                dispatch.as_ref(),
                ProofDriver::Restart,
            ));
        }
        crate::graduation::logs::release(&app, &run.id);
        drop(end);
        crate::graduation::advance_all_queues(&app);
    };
    if blocking {
        job();
    } else {
        crate::project_scope::context::thread_spawn(job);
    }
}

/// POD-FR-AKZX: give back the claim of a restart that did not start.
pub(crate) fn release_restart_claim<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    claim: RestartClaim,
) {
    let end = super::claim::LoopEnd {
        app,
        run_id,
        stream_id: &claim.queue_key,
        loop_id: claim.ticket.loop_id,
    };
    drop(end);
}
