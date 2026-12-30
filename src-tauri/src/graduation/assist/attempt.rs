//! The start and the end of one maintainer attempt (`AWK-assisted-work.md`
//! AWK-FR-CWKF to AWK-FR-ZKTI, AWK-FR-SAKY, AWK-FR-TJOQ).

use std::path::Path;

use super::super::*;
use super::triggers;
use crate::project_scope::ProjectStores;

/// The prefix of the ref that keeps the uncommitted work of an ended attempt.
pub(super) const ABANDONED_PREFIX: &str = "refs/synthesis/abandoned/";

/// AWK-FR-CWKF, AWK-FR-SDHM: start an attempt on a waiting run whose last read
/// holds a new trigger, or rest it where its limit is spent.
pub(super) fn start_if_due<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str, limit: u32) {
    if let Err(reason) = try_start(app, run_id, limit) {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "assisted work could not start an attempt",
            log_fields! { "run_id" => run_id.to_string(), "reason" => reason },
        );
    }
}

fn try_start<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    limit: u32,
) -> Result<(), String> {
    {
        let state = app.try_project_store::<GraduationState>();
        let _write = state.as_ref().map(|state| state.write_guard());
        let mut run = runs::load_run(app, run_id)?;
        if run.state != GraduationRunState::Waiting || run.attempt().is_some() {
            return Ok(());
        }
        let Some(assist) = run.assist.as_ref().filter(|a| !a.stopped) else {
            return Ok(());
        };
        let Some(read) = assist.read.clone() else {
            return Ok(());
        };
        let found = triggers::new_triggers(&read, &assist.handled_keys);
        if found.is_empty() {
            return Ok(());
        }
        // AWK-FR-FTYA: a run of the same queue that works or rests in it goes
        // first. The next read tries again.
        let held = queue::project_queue(app)
            .is_some_and(|queue| queue::holder_of_queue(&queue, &run.queue_key()).is_some());
        if held {
            return Ok(());
        }
        let used = assist.attempts_used;
        let assist = run.assist.get_or_insert_default();
        assist.handled_keys.extend(found.iter().map(|t| t.key.clone()));
        let kinds: Vec<&str> = found.iter().map(|t| t.kind.as_str()).collect();
        if used >= limit {
            run.rest = Some(GraduationRest::assist(REST_ASSIST_ATTEMPT_LIMIT, now()));
            super::log(
                app,
                &run,
                "assisted work rested a run: its attempts are spent",
                log_fields! { "triggers" => kinds.join(","), "attempts" => used },
            );
            return transitions::transition(app, &mut run, GraduationRunState::AwaitingAuthor);
        }
        assist.attempts_used = used + 1;
        assist.known_head = Some(read.head_sha.clone());
        assist.note(AssistActionKind::AttemptStarted, now());
        assist.wait_reason = Some(AssistWaitReason::WaitsForAgent);
        assist.attempt = Some(AssistAttempt {
            triggers: found.clone(),
            start_head: read.head_sha.clone(),
            target_tip: read.target_tip.clone(),
            original_base: run.base_commit.clone(),
            ..Default::default()
        });
        reset_loop(&mut run);
        super::log(
            app,
            &run,
            "assisted work started an attempt",
            log_fields! { "triggers" => kinds.join(","), "attempt" => used + 1 },
        );
        transitions::transition(app, &mut run, GraduationRunState::Queued)?;
    }
    // AWK-FR-FTYA: dispatched as any queued run, once the record write is done.
    dispatch_pending(app);
    Ok(())
}

fn now() -> String {
    crate::notes::now_rfc3339()
}

/// AWK-FR-NEPD: an attempt has a pass budget and a total time limit of its own,
/// and carries nothing of the loop that came before it. Its first turn starts a
/// fresh session, because the session before it can hold the text of a comment or
/// a review (AWK-FR-OSMC, AWK-FR-QRUZ).
fn reset_loop(run: &mut GraduationRun) {
    let pass = run.pass() + 1;
    let checkpoint = &mut run.checkpoint;
    checkpoint.pass = pass;
    checkpoint.pass_floor = pass;
    checkpoint.pass_limit = 0;
    checkpoint.loop_instruction = None;
    checkpoint.agent_account = None;
    checkpoint.pending_escalation_answers.clear();
    checkpoint.verdict_refusals = 0;
    checkpoint.resume = None;
    checkpoint.resume_part = None;
    checkpoint.blocked_code = None;
    checkpoint.block_attempts = 0;
    checkpoint.answer_correction = None;
    checkpoint.kept_answer = None;
    checkpoint.check_gate = None;
    checkpoint.check_trees = None;
    checkpoint.kept_report = None;
    checkpoint.reported_checks = None;
    checkpoint.continue_check_correction = None;
    // RBU-FR-WNDI: the attempt starts from the head of the stream.
    crate::graduation::branch_update::reset(run);
    run.turn_time_used_ms = 0;
    clear_rests(run);
}

fn clear_rests(run: &mut GraduationRun) {
    run.rest = None;
    run.blocker = None;
    run.escalation = None;
    run.interruption = None;
    run.failure = None;
}

/// AWK-FR-SAKY, AWK-FR-XNAG, AWK-FR-TJOQ: end the attempt of a run from outside
/// its loop, and move the run to `next`.
///
/// A loop that still stands in the run stops its turn, and cleans the working
/// copy when it returns. Without one, the working copy is cleaned now.
pub(super) fn end<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    kind: AssistActionKind,
    next: GraduationRunState,
) -> Result<(), String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    let mut run = runs::load_run(app, run_id)?;
    let looping = state.as_ref().is_some_and(|state| state.is_looping(run_id));
    let Some(attempt) = run.assist.as_mut().and_then(|a| a.attempt.as_mut()) else {
        return Ok(());
    };
    attempt.ending = Some(kind);
    if looping {
        // The loop reads the mark from the record before it writes anything.
        runs::save_run(app, &mut run)?;
        if let Some(state) = state.as_ref() {
            state.cancel_run(run_id, GraduationInterruptionReason::AuthorPause);
        }
        steering::undeliver_queued(app, run_id);
        live_turn::cancel_pending(run_id);
    } else {
        clean(app, &mut run);
    }
    if let Some(assist) = run.assist.as_mut() {
        assist.note(kind, now());
        // AWK-FR-XNAG: written with the end, so no later write of the loop
        // takes it away.
        if kind == AssistActionKind::Stopped && next == GraduationRunState::Waiting {
            assist.stopped = true;
            assist.mode = AssistMode::Stopped;
        }
    }
    clear_rests(&mut run);
    super::log(
        app,
        &run,
        "assisted work ended an attempt",
        log_fields! { "cause" => kind.as_str(), "next" => next.as_str() },
    );
    transitions::transition(app, &mut run, next)
}

/// AWK-FR-QRUZ: end the attempt of a run that a review started in an earlier
/// build. Its other triggers can start a new one.
pub(super) fn end_with_review<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<(), String> {
    super::patch(app, run_id, |run| {
        run.assist.get_or_insert_default().handled_keys.clear();
        true
    })?;
    end(app, run_id, AssistActionKind::Postponed, GraduationRunState::Waiting)
}

/// AWK-FR-TJOQ: the pull request of a run reads merged or closed.
pub(crate) fn end_with_pull_request<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<(), String> {
    end(app, run_id, AssistActionKind::Stopped, GraduationRunState::Completed)
}

/// Whether the attempt of a run was ended while its loop drove it, so that loop
/// writes and commits nothing of its turn.
pub(crate) fn ended_meanwhile<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str) -> bool {
    runs::load_run(app, run_id)
        .is_ok_and(|stored| stored.attempt().is_some_and(|attempt| attempt.ending.is_some()))
}

/// The end of a loop: clean what an ended attempt left (AWK-FR-SAKY).
pub(crate) fn settle_ended<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str) {
    if !ended_meanwhile(app, run_id) {
        return;
    }
    let settled = super::patch(app, run_id, |run| {
        clean(app, run);
        true
    });
    if let Err(reason) = settled {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "assisted work could not clean an ended attempt",
            log_fields! { "run_id" => run_id.to_string(), "reason" => reason },
        );
    }
}

/// Put the working copy back at the head of the stream, keep its uncommitted
/// work on a ref, and drop the attempt.
fn clean<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &mut GraduationRun) {
    let Some(attempt) = run.assist.as_mut().and_then(|a| a.attempt.take()) else {
        return;
    };
    // A preparation that was cut also left its writes in the working copy.
    if !attempt.prepared && !attempt.preparing {
        return;
    }
    run.base_commit = attempt.original_base.clone();
    let Some(worktree) = target_worktree(app, run) else {
        return;
    };
    // AWK-FR-AUXP: a restore on another branch would remove the author's work.
    if !super::branch::may_write(app, run, &worktree) {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "assisted work did not restore a working copy that has another branch",
            log_fields! { "run_id" => run.id.clone() },
        );
        return;
    }
    // RBU-FR-WNDI: the restore drops what an update merged.
    crate::graduation::branch_update::reset(run);
    if let Err(reason) = keep_and_restore(&worktree, &run.id, attempt.merge_parent.as_deref()) {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "assisted work could not restore the stream working copy",
            log_fields! { "run_id" => run.id.clone(), "reason" => reason },
        );
    }
}

/// AWK-FR-SAKY: commit the work of the attempt to its own ref, then restore the
/// head of the stream.
pub(super) fn keep_and_restore(
    worktree: &Path,
    run_id: &str,
    merge_parent: Option<&str>,
) -> Result<(), String> {
    let text = |e: git2::Error| e.message().to_string();
    let repo = git2::Repository::open(worktree).map_err(text)?;
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(text)?;
    if let Some(kept) = run_tree(worktree, &head.id().to_string())? {
        let tree = repo.find_tree(kept.tree).map_err(text)?;
        let signature = repo.signature().map_err(text)?;
        let merged = merge_parent
            .and_then(|id| git2::Oid::from_str(id).ok())
            .and_then(|id| repo.find_commit(id).ok());
        let parents: Vec<&git2::Commit<'_>> = std::iter::once(&head).chain(merged.iter()).collect();
        let message = "Uncommitted work of an ended maintainer attempt";
        let oid =
            repo.commit(None, &signature, &signature, message, &tree, &parents).map_err(text)?;
        repo.reference(&format!("{ABANDONED_PREFIX}{run_id}"), oid, true, message).map_err(text)?;
    }
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)?
        .ok_or_else(|| "the repository index is held by another write".to_string())?;
    repo.reset(head.as_object(), git2::ResetType::Hard, None).map_err(text)?;
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force().remove_untracked(true);
    repo.checkout_head(Some(&mut checkout)).map_err(text)?;
    repo.cleanup_state().map_err(text)
}

/// AWK-FR-ZKTI: Continue on a rest of assisted work grants new attempts.
pub(crate) fn continue_rest<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) -> Result<(), String> {
    run.rest = None;
    let assist = run.assist.get_or_insert_default();
    assist.attempts_used = 0;
    assist.handled_keys.clear();
    assist.attempt = None;
    assist.wait_reason = assist.read.as_ref().map(triggers::wait_reason_of);
    super::log(app, run, "assisted work was granted new attempts", log_fields! {});
    transitions::transition(app, run, GraduationRunState::Waiting)
}
