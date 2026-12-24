//! What a turn's tool-form escalation means for the run when the turn
//! returns (`GXD-graduation-execution.md` GXD-FR-WWDL, GXD-FR-SDJY,
//! GXD-FR-FFJU).

use super::*;

/// GXD-FR-FFJU: the open tool-form escalation of a turn that did not
/// complete leaves the run. It enters no ledger.
pub(super) fn withdraw<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &mut GraduationRun) {
    if run
        .escalation
        .as_ref()
        .is_some_and(|e| e.route == crate::graduation::GraduationEscalationRoute::Tool)
    {
        run.escalation = None;
        logging::log_info(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation withdrew an escalation of a turn that did not complete",
            log_fields! { "run_id" => run.id.clone(), "route" => "tool" },
        );
    }
}

/// GXD-FR-WWDL / GXD-FR-SDJY: a completed turn whose tool-form escalation is
/// open rests the run `awaiting_author` with it, and the loop reads no other
/// part of the response. A turn with answers given after the wait goes into
/// the phase that asked with them. `true` where one of the two settled the
/// turn.
pub(super) fn settle<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    execution: &TurnReport,
    origin: GraduationEscalationOrigin,
    late: Vec<GraduationEscalationAnswer>,
) -> bool {
    let open = run
        .escalation
        .as_ref()
        .is_some_and(|e| e.route == crate::graduation::GraduationEscalationRoute::Tool);
    let pending = !late.is_empty() && run.escalation.is_none();
    if !open && !pending {
        return false;
    }
    // GXD-FR-XPUR: a review's answers go into a fresh review turn; a work
    // turn's answers resume its session.
    let resume = if origin == GraduationEscalationOrigin::Review {
        run.checkpoint.resume_part = Some(phases::PART_REVIEW.to_string());
        None
    } else {
        super::work_turn::session_of(execution)
    };
    let envelope = match execution.response.as_ref().map(|r| r.outcome) {
        Some(crate::implementation_agents::protocol::AgentOutcome::Success) => "success",
        Some(crate::implementation_agents::protocol::AgentOutcome::Failure) => "failure",
        Some(crate::implementation_agents::protocol::AgentOutcome::EscalationRequired) => {
            "escalation_required"
        }
        None => "none",
    };
    if open {
        if let Some(escalation) = run.escalation.as_mut() {
            escalation.resume = resume;
        }
        logging::log_info(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation run rests on the open question of its turn",
            log_fields! { "run_id" => run.id.clone(), "route" => "tool", "envelope" => envelope },
        );
        let _ = crate::graduation::save_run_logged(app, run, "rest_on_tool_escalation");
        let _ = transitions::transition(app, run, GraduationRunState::AwaitingAuthor);
        return true;
    }
    run.checkpoint.resume = resume;
    run.checkpoint.pending_escalation_answers = late;
    logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation run continues with answers given after the wait",
        log_fields! {
            "run_id" => run.id.clone(),
            "answers" => run.checkpoint.pending_escalation_answers.len() as i64,
            "envelope" => envelope,
        },
    );
    let _ = transitions::transition(app, run, GraduationRunState::Queued);
    true
}
