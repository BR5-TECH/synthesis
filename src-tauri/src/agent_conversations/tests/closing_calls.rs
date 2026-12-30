//! The last model calls of a turn: a question or a proposal still runs there,
//! and a search does not (`CVL-conversation-loop.md` CVL-FR-CMKS, CVL-FR-YHZB,
//! CVL-FR-FSAY, CVL-FR-NOHO).
//!
//! One part of `../tests/mod.rs`, which holds the harness.

use super::asking_author::{folded_discussion, run_task_turn};
use super::question_set_turns::{asks_questions, two_questions};
use super::*;

type Reply = Result<ScriptedReply, &'static str>;

fn reads() -> ScriptedReply {
    ScriptedReply::calls(crate::tools::skill_list::NAME, serde_json::json!({}))
}

/// `last`, after as many reads as leave one call under the bound.
pub(super) fn at_the_bound(last: Vec<Reply>) -> Vec<Reply> {
    let mut script: Vec<Reply> = (0..MAX_MODEL_CALLS - 1).map(|_| Ok(reads())).collect();
    script.extend(last);
    script
}

/// A question set that the tool refuses, because a question has one option.
fn refused_set() -> ScriptedReply {
    asks_questions(serde_json::json!([
        { "question": "One or two?", "options": [{ "label": "one", "description": "Small." }] },
    ]))
}

/// A turn on a task whose last regular call gets the first reply of `last`: the
/// harness, the turn, the recorded set, and the comments of the agent.
fn turn_with(
    last: Vec<Reply>,
) -> (Harness, AgentTurn, Option<crate::comments::PendingQuestionSet>, Vec<String>) {
    let h = Harness::scripted(at_the_bound(last));
    h.mount();
    h.create_agent("arch", "");
    let (turn, task_id, thread) = run_task_turn(&h, "arch");
    let set = crate::comments::read_question_set(&h.root(), &h.root(), &thread.id);
    let bodies = folded_discussion(&h, &task_id, &thread.id).comments[1..]
        .iter()
        .map(|comment| comment.body.clone())
        .collect();
    (h, turn, set, bodies)
}

/// How many tool calls of the turn ran.
fn dispatched(turn: &AgentTurn) -> usize {
    records_where("turnId", &turn.id)
        .iter()
        .filter(|record| record.message == "agent tool call completed")
        .count()
}

// CVL-FR-CMKS, CVL-FR-NOHO, CVL-FR-15: a question set of the last call is recorded, with no
// text and no spoken part beside it. A read of the same reply does not run.
#[test]
fn a_question_set_of_the_last_call_is_recorded() {
    let beside = reads().and_calls(
        crate::tools::ask_discussion_questions::NAME,
        serde_json::json!({ "questions": two_questions() }),
    );
    for reply in [asks_questions(two_questions()), beside] {
        let (h, turn, set, bodies) = turn_with(vec![Ok(reply)]);
        assert_eq!(turn.state, AgentTurnState::AwaitingReply, "{:?}", turn.failure);
        assert_eq!(h.seam.call_count(), MAX_MODEL_CALLS, "no reply is asked for again");
        assert_eq!(set.expect("the set").questions.len(), 2);
        assert!(bodies.is_empty(), "{bodies:?}");
        assert_eq!(dispatched(&turn), MAX_MODEL_CALLS, "the reads before it, and the set");
    }
}

// CVL-FR-YHZB, CVL-FR-CMKS: after a refusal the agent corrects its question in one more
// call, which reads the refusal. A read beside the refused call says that it did not run.
#[test]
fn a_refused_question_of_the_last_call_can_be_corrected() {
    let refused = refused_set().and_calls(crate::tools::skill_list::NAME, serde_json::json!({}));
    let (h, turn, set, _) = turn_with(vec![Ok(refused), Ok(asks_questions(two_questions()))]);
    assert_eq!(turn.state, AgentTurnState::AwaitingReply, "{:?}", turn.failure);
    assert_eq!(set.expect("the corrected set").questions.len(), 2);
    let exchanges = h.seam.exchanges();
    assert_eq!(exchanges.len(), MAX_MODEL_CALLS + 1);
    let extra = &exchanges[MAX_MODEL_CALLS];
    assert!(tool_results(extra).iter().any(|result| result.contains(LAST_CALL_NOT_RUN)));
    assert_eq!(*extra.last().unwrap(), rig::completion::Message::user(LAST_CALL_LINE));
}

// CVL-FR-YHZB: where the call after the refusal fails, the text beside the refused call is
// the answer.
#[test]
fn a_failed_correction_does_not_cost_the_answer() {
    let refused = refused_set().with_text(said("One spec or two?"));
    let (h, turn, set, bodies) = turn_with(vec![Ok(refused), Err("invalid_request")]);
    assert_eq!(turn.state, AgentTurnState::Delivered, "{:?}", turn.failure);
    assert_eq!(bodies, vec![said("One spec or two?")]);
    assert!(set.is_none());
    assert!(h.seam.call_count() > MAX_MODEL_CALLS);
}

// CVL-FR-YHZB, CVL-FR-13: after a second refusal, one call gives the answer as text and runs
// no tool, whatever the reply asks for.
#[test]
fn after_two_refusals_the_answer_is_text() {
    let answer = asks_questions(two_questions()).with_text(said("One spec or two?"));
    let (h, turn, set, bodies) =
        turn_with(vec![Ok(refused_set()), Ok(refused_set()), Ok(answer), Ok(reads())]);
    assert_eq!(turn.state, AgentTurnState::Delivered, "{:?}", turn.failure);
    assert_eq!(bodies, vec![said("One spec or two?")]);
    assert!(set.is_none());
    let exchanges = h.seam.exchanges();
    assert_eq!(exchanges.len(), MAX_MODEL_CALLS + 2, "the turn makes no further call");
    let last = exchanges[MAX_MODEL_CALLS + 1].last().unwrap();
    assert_eq!(*last, rig::completion::Message::user(LAST_CALL_TEXT_LINE));
}
