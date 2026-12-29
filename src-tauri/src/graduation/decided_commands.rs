//! The commands with which the author decides about a run, each with its entry in
//! the decision record (`CTL-conversation-timeline.md` CTL-FR-XMCN).
//!
//! The Factory discards a run by itself when it restarts an item, so it calls the
//! operation and not the command. The entry is written after the operation, when
//! the write hold of the runs is free.

use super::*;
use crate::conversation::decisions::answer_words;
use crate::conversation::{
    record_author_decision, Decided, DecisionContext, DecisionKind, DecisionSubject, Place,
    SubjectKind,
};

fn subject_of(run: &GraduationRun) -> DecisionSubject {
    DecisionSubject::new(SubjectKind::Run, &run.id, name_of(run))
}

/// The task of the run, or the title of a drift run, which has none.
fn name_of(run: &GraduationRun) -> &str {
    run.drift.as_ref().map_or(&run.input.task_name, |data| &data.name)
}

/// GXD-FR-BJYT: the author's answers, covering every recorded question.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn answer_graduation_escalation<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    answers: Vec<GraduationEscalationAnswer>,
    decided_at: Option<DecisionContext>,
) -> Result<GraduationRun, String> {
    let said: Vec<String> = answers.iter().map(|a| a.answer.trim().to_string()).collect();
    let run = answer_escalation_in_process(&app, run_id, answers)?;
    let words = answer_words(&said.iter().map(String::as_str).collect::<Vec<_>>());
    let decided = Decided::new(DecisionKind::Answer, subject_of(&run), words, decided_at);
    record_author_decision(&app, decided);
    Ok(run)
}

/// GRD-FR-EWTN: end a run without reverting anything it committed.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn discard_graduation_run<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    decided_at: Option<DecisionContext>,
) -> Result<GraduationRun, String> {
    let run = discard_run_in_process(&app, run_id)?;
    let words = format!("You discarded the run of {}", name_of(&run));
    let decided = Decided::new(DecisionKind::Discard, subject_of(&run), words, decided_at);
    record_author_decision(&app, decided);
    Ok(run)
}

/// RNF-FR-DWOT: decide one follow-up of a run agent. Accepted in
/// every run state (RNF-FR-BTXR).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn decide_follow_up<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    follow_up_id: String,
    decision: FollowUpDecision,
    revision: Option<u32>,
    decided_at: Option<DecisionContext>,
) -> Result<GraduationRun, String> {
    let run = decide_follow_up_in_process(&app, &run_id, &follow_up_id, decision, revision)?;
    record_follow_up_decision(&app, (&run_id, &follow_up_id), decision, decided_at.into());
    Ok(run)
}

/// CTL-FR-JIAA `follow_up`: the entry of a decision about the follow-up `of` a run.
pub(crate) fn record_follow_up_decision<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    of: (&str, &str),
    decision: FollowUpDecision,
    place: Place,
) {
    let (run_id, follow_up_id) = of;
    let Ok(run) = runs::load_run(app, run_id) else { return };
    let follow_up = run.follow_ups.iter().find(|f| f.id == follow_up_id);
    let title = follow_up.map_or(follow_up_id, |f| f.title.as_str());
    let words = match decision {
        FollowUpDecision::Go => format!("You gave the go for the follow-up {title}"),
        FollowUpDecision::Plan => format!("You added the follow-up {title} to the plan"),
        FollowUpDecision::Accept => format!("You accepted the follow-up {title}"),
        FollowUpDecision::Dismiss => format!("You dismissed the follow-up {title}"),
    };
    let decided = Decided::new(DecisionKind::FollowUp, subject_of(&run), words, place);
    record_author_decision(app, decided.refused_if(decision == FollowUpDecision::Dismiss));
}
