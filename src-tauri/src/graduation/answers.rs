//! The checks of an answer set, and the answers to a live escalation
//! (`GXD-graduation-execution.md` GXD-FR-BJYT, GXD-FR-XWPN, GXD-FR-SDJY).

use super::*;

/// GXD-FR-BJYT: the answers, checked to cover every question and nothing
/// else, with each blank note removed. `Err` records nothing.
pub(super) fn checked_answers<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    escalation: &GraduationEscalation,
    answers: Vec<GraduationEscalationAnswer>,
) -> Result<Vec<GraduationEscalationAnswer>, String> {
    let mut positions: Vec<u32> = answers.iter().map(|a| a.position).collect();
    positions.sort_unstable();
    let expected: Vec<u32> = escalation.questions.iter().map(|q| q.position).collect();
    if positions != expected || answers.iter().any(|a| a.answer.trim().is_empty()) {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation answers do not cover every question",
            log_fields! {
                "run_id" => run.id.clone(),
                "answered" => answers.len() as i64,
                "questions" => expected.len() as i64,
            },
        );
        return Err("the answers do not cover every question".to_string());
    }
    Ok(answers.into_iter().map(GraduationEscalationAnswer::normalized).collect())
}

/// GXD-FR-XWPN / GXD-FR-SDJY: answers to the open tool-form escalation of a
/// live turn. The ledger takes them, and the waiting call gets them, or the
/// phase that asked gets them where the wait ended. The run keeps its state.
pub(super) fn answer_live_escalation<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    mut run: GraduationRun,
    answers: Vec<GraduationEscalationAnswer>,
) -> Result<GraduationRun, String> {
    let Some(escalation) = run.escalation.clone() else {
        return Err(ERR_RUN_STATE_NOT_PERMITTED.to_string());
    };
    let answers = checked_answers(app, &run, &escalation, answers)?;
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
    let Some(delivery) = super::live_escalation::answer(&mut run, &escalation, &answers, entries)
    else {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation refused answers: the question of the turn is no longer open",
            log_fields! { "run_id" => run.id.clone(), "route" => "tool" },
        );
        return Err(ERR_RUN_STATE_NOT_PERMITTED.to_string());
    };
    // The count of notes, never their text.
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "graduation answers accepted",
        log_fields! {
            "run_id" => run.id.clone(),
            "answers" => answers.len() as i64,
            "notes" => answers.iter().filter(|a| a.note.is_some()).count() as i64,
            "decisions" => run.checkpoint.decisions.len() as i64,
            "route" => "tool",
            "delivered" => delivery.as_str(),
        },
    );
    runs::save_run(app, &mut run)?;
    runs::load_run(app, &run.id)
}
