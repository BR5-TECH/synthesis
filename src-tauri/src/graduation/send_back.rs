//! Send-back runs (GRD-FR-VKEN, GRD-FR-JYQT, GRD-FR-BWZO, GRD-FR-RHXD,
//! GRD-FR-UPGC): a run that corrects the work of a completed run, on the same
//! stream, with the text of the author.
//!
//! The captured prompt holds the text, so a restart keeps it with the rest of
//! the captured input.

use super::*;

/// GRD-FR-VKEN: what stands between the prompt of the earlier run and the text
/// of the author.
const SENT_BACK: &str = "# Sent back by the author

The work that the text above describes is committed on this branch. The author read the result and sent it back. Correct only what the text below says, and keep the rest of the work. Where the two texts differ, the text below applies.";

/// GRD-FR-VKEN, GRD-FR-JYQT: the captured input of a run that corrects
/// `completed`.
fn input_of(completed: &GraduationRun, instruction: &str) -> CapturedGraduationInput {
    let earlier = match completed.openspec.as_ref().filter(|_| completed.is_change_apply()) {
        Some(data) => {
            format!("The OpenSpec change \"{}\" is implemented on this branch.", data.change)
        }
        None => completed.input.prompt.trim_end().to_string(),
    };
    let prompt = format!("{earlier}\n\n{SENT_BACK}\n\n{}\n", instruction.trim());
    CapturedGraduationInput {
        draft_id: completed.input.draft_id.clone(),
        draft_name: completed.listing_name(),
        prompt_checksum: crate::fs::sha256_bytes(prompt.as_bytes()),
        prompt,
        captured_at: crate::notes::now_rfc3339(),
    }
}

/// GRD-FR-BWZO: whether the work of a run can be sent back.
fn correctable(run: &GraduationRun) -> bool {
    run.state.work_is_done()
        && !run.stream_id.is_empty()
        && !run.is_direct()
        && !run.is_merge()
        && !run.is_pr_summary()
        && !run.is_change_rework()
}

/// GRD-FR-MXTR: **Send back** of the author on any surface that shows a run. A
/// run of a Factory item goes through the Factory, so the new run joins the
/// record of that item and the limits of the Factory apply.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn send_back_graduation_run(
    app: crate::runtime::AppHandle,
    run_id: String,
    instruction: String,
) -> Result<GraduationRun, String> {
    let effects = &crate::factory::orchestrator::effects::LiveEffects;
    let sent = crate::factory::decided::send_back_run_of_item(&app, effects, &run_id, &instruction);
    match sent {
        Some(sent) => {
            let created = sent?;
            crate::factory::orchestrator::recompute::schedule(&app);
            runs::load_run(&app, &created)
        }
        None => start_send_back_run(&app, &run_id, &instruction),
    }
}

/// GRD-FR-BWZO: a new run that corrects the completed run `run_id`.
pub fn start_send_back_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    instruction: &str,
) -> Result<GraduationRun, String> {
    if let Ok(run) = runs::load_run(app, run_id) {
        change_runs::prime_stream_write(app, &run.stream_id);
    }
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());

    let start = || {
        if instruction.trim().is_empty() {
            return Err(ERR_BLANK_INSTRUCTION.to_string());
        }
        let completed = runs::load_run(app, run_id)?;
        if !correctable(&completed) {
            return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", completed.state.as_str()));
        }
        let input = input_of(&completed, instruction);
        enqueue(app, &completed, input, "start_send_back_run", |run| {
            run.sent_back_from_run_id = Some(completed.id.clone());
        })
    };
    start().inspect_err(|reason| log_refusal(app, run_id, reason))
}

/// The code alone: a refusal of the write check carries more after it.
fn log_refusal<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str, reason: &str) {
    logging::log_warn(
        app,
        &BUFFER,
        &[Domain::Backend],
        "graduation refused a send-back run",
        log_fields! {
            "run_id" => run_id.to_string(),
            "code" => reason.split(':').next().unwrap_or_default().to_string(),
        },
    );
}

/// GRD-FR-UPGC: a discarded send-back run again, over its captured input and on
/// its own stream. The caller holds the store hold and has checked the state.
pub(super) fn restart_send_back_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discarded: &GraduationRun,
) -> Result<GraduationRun, String> {
    enqueue(app, discarded, discarded.input.clone(), "restart_graduation_run", |run| {
        run.sent_back_from_run_id = discarded.sent_back_from_run_id.clone();
        run.restarted_from_run_id = Some(discarded.id.clone());
    })
    .inspect_err(|reason| log_refusal(app, &discarded.id, reason))
}

/// GRD-FR-BWZO, GRD-FR-RHXD: the checks of a start, then the run, on the stream
/// of `of`.
fn enqueue<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    of: &GraduationRun,
    input: CapturedGraduationInput,
    operation: &'static str,
    link: impl FnOnce(&mut GraduationRun),
) -> Result<GraduationRun, String> {
    // GRD-FR-RHXD: an apply run has no draft to hold.
    let has_draft = !input.draft_id.is_empty();
    if has_draft {
        queue::require_no_running_graduation(app, &input.draft_id)?;
    }
    let stream = crate::streams::stream_of(app, &of.stream_id)
        .ok_or_else(|| ERR_UNKNOWN_STREAM.to_string())?;
    commands::require_target_branch(&stream)?;
    write_check::require_stream_write(app, &stream, operation)?;
    image_preflight(app)?;

    let mut run = commands::new_run(&of.project_key, &stream, input, StandingWork::Keep, None);
    link(&mut run);
    crate::graduation::logs::initialize(app, &mut run);
    runs::save_run(app, &mut run)?;
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "graduation enqueued a send-back run",
        log_fields! {
            "run_id" => run.id.clone(),
            "stream_id" => run.stream_id.clone(),
            "of_run_id" => of.id.clone(),
            "operation" => operation,
        },
    );
    events::announce_queue(app, &run);
    if has_draft {
        let draft_id = &run.input.draft_id;
        crate::drafts::announce(app, crate::drafts::DraftChange::to(draft_id, Vec::new()));
        crate::synthesis_store::state::share_draft(app, draft_id);
    }
    dispatch_pending(app);
    Ok(run)
}
