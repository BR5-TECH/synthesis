//! An escalation that a remote A2A agent raised, through the run
//! (`ESU-escalate-to-user-tool.md` ESU-FR-GGKI, ESU-FR-RYRO;
//! `GXD-graduation-execution.md` GXD-FR-XPUR).

use super::*;

// ESU-FR-GGKI, ESU-FR-RYRO, GXD-FR-XPUR, GBX-FR-WTHN: an A2A task that asked
// for input rests the run on its questions, as every other escalation. The
// answers go into the next work turn, which resumes the same task: its
// context, its task id, and its vendor. Every turn names the run's exchange
// branch.
#[test]
fn the_answers_to_a_remote_task_continue_that_task() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");

    let dispatch = ScriptedDispatch::new(vec![Turn::answering(Answer::Escalate(vec![
        "Which database?".to_string(),
    ]))
    .with_executor_session("ctx-1", "task-1", None)
    .with_session_vendor("a2a:pab-1")]);
    let run = fx.drive(&run, dispatch.clone());
    assert_eq!(run.state, GraduationRunState::AwaitingAuthor);
    let escalation = run.escalation.clone().expect("the questions");
    assert_eq!(escalation.questions.len(), 1);
    assert_eq!(dispatch.seen()[0].exchange_run.as_deref(), Some(run.id.as_str()));

    fx.app.state::<GraduationState>().set_loop_enabled(false);
    crate::graduation::answer_graduation_escalation(
        fx.app.clone(),
        run.id.clone(),
        vec![GraduationEscalationAnswer {
            position: 1,
            answer: "Postgres".to_string(),
            summary: "Postgres".to_string(),
            note: None,
        }],
        None,
        Default::default(),
    )
    .expect("the answers");
    fx.app.state::<GraduationState>().set_loop_enabled(true);

    let run = fx.reload(&run.id);
    let dispatch =
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]);
    let run = fx.drive(&run, dispatch.clone());

    assert_eq!(run.state, GraduationRunState::Completed);
    let work = dispatch.of_part("work");
    assert_eq!(work[0].purpose, "escalation_answer");
    assert_eq!(work[0].resume_session.as_deref(), Some("ctx-1"));
    assert_eq!(work[0].resume_token.as_deref(), Some("task-1"));
    assert_eq!(work[0].resume_vendor.as_deref(), Some("a2a:pab-1"));
    assert_eq!(work[0].list_len("escalation_answers"), 1);
    assert_eq!(work[0].exchange_run.as_deref(), Some(run.id.as_str()));
}
