//! A reply with a diagram that does not draw (`CVL-conversation-loop.md`
//! CVL-FR-KGDP to CVL-FR-CUIB). The check of a source has its own tests in
//! `diagram_source`.
//!
//! One part of `../tests/mod.rs`, which holds the harness.

use super::asking_author::run_draft_turn;
use super::compaction::sized_harness;
use super::context_limits::{records_of, refusal, TOO_LONG};
use super::speech_turns::{delivered_bodies, gated, post, user_texts};
use super::*;
use crate::agent_conversations::scripted::SCRIPTED_STRUCTURED;

/// What the author reads where the diagram is right.
const GOOD: &str = "The flow:\n\n```mermaid\nflowchart TD\n  A --> B\n```";

/// A reply whose one diagram has an arrow with no end. `word` tells two apart.
fn broken(word: &str) -> String {
    format!("The {word} flow:\n\n```mermaid\nflowchart TD\n  A[{word} --> B\n```")
}

fn answers(texts: &[&str]) -> Vec<Result<ScriptedReply, &'static str>> {
    texts.iter().map(|text| Ok(ScriptedReply::answer(*text))).collect()
}

/// The agent comments of the turn of `script`, with the turn and the harness.
fn delivered(
    script: Vec<Result<ScriptedReply, &'static str>>,
) -> (Harness, AgentTurn, Vec<String>) {
    let h = Harness::scripted(script);
    h.mount();
    h.create_agent("arch", "");
    let (turn, draft_id, thread) = run_draft_turn(&h, "arch");
    let bodies = delivered_bodies(&h, &draft_id, &thread.id);
    (h, turn, bodies)
}

// CVL-FR-KGDP, CVL-FR-EFYJ, CVL-FR-CUIB: the author gets only the corrected
// reply. The model gets its own reply back with the place and the reason, and
// the record holds no source.
#[test]
fn a_broken_diagram_goes_back_to_the_agent_with_its_error() {
    let (h, turn, bodies) = delivered(answers(&[&broken("first"), GOOD]));

    assert_eq!(turn.state, AgentTurnState::Delivered);
    assert_eq!(bodies, [said(GOOD)]);
    let exchanges = h.seam.exchanges();
    assert_eq!(exchanges.len(), 2);
    let texts = user_texts(&exchanges[1]);
    let correction = texts.last().unwrap();
    assert!(correction.contains("- Diagram 1 of 1 (`mermaid`, first line `flowchart TD`): "));
    assert!(correction.contains("Diagram parse error"), "{correction}");
    assert!(correction.contains("Write the whole reply again"));
    assert_eq!(exchanges[1].len(), exchanges[0].len() + 2, "the reply and its correction");

    let records = records_of(&turn.id, "agent reply set aside for a broken diagram");
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.level, LogLevel::Warn);
    assert_eq!(record.domains, [Domain::Ai, Domain::Backend]);
    assert_eq!(field(record, "kinds"), "mermaid");
    assert_eq!(record.fields["brokenDiagrams"], 1);
    assert_eq!(record.fields["corrections"], 0);
    let text = format!("{record:?}");
    assert!(!text.contains("A[first") && !text.contains("parse error"), "{text}");
}

// CVL-FR-PFIN: after two corrections the reply is delivered as it stands.
#[test]
fn a_diagram_that_stays_broken_does_not_cost_the_answer() {
    let third = broken("third");
    let script = answers(&[&broken("first"), &broken("second"), &third, "unreachable"]);
    let (h, turn, bodies) = delivered(script);

    assert_eq!(turn.state, AgentTurnState::Delivered);
    assert_eq!(bodies, [said(third)]);
    assert_eq!(h.seam.call_count(), 3);
    let records = records_of(&turn.id, "agent reply delivered with a broken diagram");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].fields["corrections"], 2);
}

// CVL-FR-PFIN: a call that fails after a correction gives the author the reply
// that was set aside.
#[test]
fn a_correction_that_fails_delivers_the_reply_that_was_set_aside() {
    let first = broken("first");
    let mut script = answers(&[&first]);
    script.extend((0..MAX_ATTEMPTS).map(|_| Err(FAIL_UNREACHABLE)));
    let (h, turn, bodies) = delivered(script);

    assert_eq!(turn.state, AgentTurnState::Delivered);
    assert_eq!(bodies, [said(first)]);
    assert_eq!(h.seam.call_count(), 1 + MAX_ATTEMPTS, "the correction was asked for");
}

// CVL-FR-PFIN: the last call under the logical bound is not asked again.
#[test]
fn the_last_call_of_a_turn_delivers_its_reply_as_it_stands() {
    let reads = || ScriptedReply::calls("read_file", serde_json::json!({ "path": "spec.md" }));
    let mut script: Vec<_> = (1..MAX_MODEL_CALLS).map(|_| Ok(reads())).collect();
    let last = broken("last");
    script.extend(answers(&[&last, "unreachable"]));
    let (h, turn, bodies) = delivered(script);

    assert_eq!(turn.state, AgentTurnState::Delivered);
    assert_eq!(bodies, [said(last)]);
    assert_eq!(h.seam.call_count(), MAX_MODEL_CALLS);
    assert_eq!(records_of(&turn.id, "agent reply delivered with a broken diagram").len(), 1);
}

// CVL-FR-PFIN, CVL-FR-QJLU: the correction makes the exchange longer, and one
// that no longer fits and cannot be compacted does not cost the answer.
#[test]
fn a_correction_over_the_context_size_delivers_the_reply_that_was_set_aside() {
    let first = broken("first");
    let script =
        vec![Ok(ScriptedReply::answer(&first)), Err(SCRIPTED_STRUCTURED), Err(FAIL_REJECTED)];
    let h = sized_harness(script, Some(200_000), None);
    h.seam.push_structured(refusal(400, TOO_LONG));
    let (turn, draft_id, thread) = run_draft_turn(&h, "arch");

    assert_eq!(turn.state, AgentTurnState::Delivered, "{:?}", turn.failure);
    assert_eq!(delivered_bodies(&h, &draft_id, &thread.id), [said(first)]);
}

// CVL-FR-PFIN: once the turn read a later message of the author, the reply from
// before it is no answer, so a failure is a failure.
#[test]
fn a_steering_message_drops_the_reply_that_was_set_aside() {
    let (h, gate) = gated(vec![
        Ok(ScriptedReply::answer(broken("first"))),
        Ok(ScriptedReply::answer(GOOD)),
        Err(FAIL_REJECTED),
    ]);
    let (draft_id, thread) = seed_discussion(&h, &["@arch draw the flow"]);
    let origin = ConversationOrigin::of(&thread);
    let turn = h.dispatch("arch", origin.clone(), &thread.comments[0].id).expect("dispatch");
    gate.wait_entered(1);
    gate.release();
    gate.wait_entered(2);
    let comment = post(&h, &draft_id, &thread, "@arch without the worker");
    h.dispatch("arch", origin, &comment).expect("steers the turn");
    gate.release();
    gate.wait_entered(3);
    gate.release();

    assert_eq!(wait_for_terminal(&h, &turn.id).state, AgentTurnState::Failed);
    assert_eq!(delivered_bodies(&h, &draft_id, &thread.id), Vec::<String>::new());
}
