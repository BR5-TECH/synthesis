//! The restart of a live turn by the Maintainer (`GRD-graduation.md`
//! GRD-FR-JSKF, GRD-FR-IYYT). It is the pause and the Continue of the author as
//! one operation, with its own reason and with a text for the next work turn.

use super::commands::stop_turn;
use super::*;
use crate::project_scope::ProjectStores;

/// GRD-FR-JSKF, GRD-FR-IYYT: in-process `restart_live_turn(run_id, text)`: stop
/// the live turn and start the same phase again. The text goes to the next work
/// turn as a delivered message of the Maintainer (RST-FR-SDEN). Answers whether
/// the run goes on. Where it cannot, it stays `interrupted`, and the author can
/// continue it.
pub fn restart_live_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    text: &str,
) -> Result<bool, String> {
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
    let goes_on = continue_graduation_run(app.clone(), run_id.to_string(), Default::default())
        .is_ok()
        // The author can continue the run between the two steps.
        || runs::load_run(app, run_id).is_ok_and(|run| run.state != GraduationRunState::Interrupted);
    if !goes_on {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation stopped a live turn and could not start it again",
            log_fields! { "run_id" => run_id },
        );
    }
    Ok(goes_on)
}

/// MNT-FR-ZDRT: whether no answer and no permission of the author is open.
pub(crate) fn waits_for_nobody(run: &GraduationRun) -> bool {
    run.escalation.is_none() && run.pending_permissions.is_empty()
}
