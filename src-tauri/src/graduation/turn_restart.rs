//! The restart of a live turn by the Maintainer (`GRD-graduation.md`
//! GRD-FR-JSKF, GRD-FR-IYYT). It is the pause and the Continue of the author as
//! one operation, with its own reason and with a text for the next work turn.

use super::commands::stop_turn;
use super::*;
use crate::project_scope::ProjectStores;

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
