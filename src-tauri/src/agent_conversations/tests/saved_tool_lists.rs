//! The tool list that a delivered answer saves with its comment (AGC-FR-WNQE,
//! AGC-FR-PXLV, AGC-FR-YBJC).

use super::*;

fn tool_call(seq: u64, state: ToolCallState, advisor: Option<&str>) -> TurnToolCall {
    TurnToolCall {
        id: format!("call-{seq}"),
        tool: format!("tool_{seq}"),
        activation_seq: seq,
        state,
        key_input: Some(format!("input {seq}")),
        advisor: advisor.map(str::to_string),
    }
}

// AGC-FR-WNQE: the list is in activation order, and a call that has not finished
// is saved as failed.
#[test]
fn a_saved_list_follows_activation_order_and_holds_no_running_call() {
    let saved = delivery::saved_tool_calls(&[
        tool_call(3, ToolCallState::Running, None),
        tool_call(1, ToolCallState::Done, None),
        tool_call(2, ToolCallState::Failed, None),
    ]);
    let tools: Vec<&str> = saved.iter().map(|c| c.tool.as_str()).collect();
    assert_eq!(tools, ["tool_1", "tool_2", "tool_3"]);
    assert_eq!(saved[0].state, comments::SavedToolState::Done);
    assert_eq!(saved[1].state, comments::SavedToolState::Failed);
    assert_eq!(saved[2].state, comments::SavedToolState::Failed);
    assert_eq!(saved[0].key_input.as_deref(), Some("input 1"));
}

// AGC-FR-PXLV: an advisor's call keeps the advisor's name, and a call of the
// answering agent has none.
#[test]
fn a_saved_list_keeps_the_advisor_name_of_an_advisor_call() {
    let saved = delivery::saved_tool_calls(&[
        tool_call(1, ToolCallState::Done, Some("sec")),
        tool_call(2, ToolCallState::Done, None),
    ]);
    assert_eq!(saved[0].advisor.as_deref(), Some("sec"));
    assert_eq!(saved[1].advisor, None);
}

// AGC-FR-WNQE: a delivered answer carries the calls of its turn. RFT-FR-GPAX: the
// read is done, so the file of the discussion is read although it has no type.
#[test]
fn a_delivered_answer_carries_the_tool_list_of_its_turn() {
    let h = Harness::scripted(vec![
        Ok(ScriptedReply::calls("read_file", serde_json::json!({ "path": "spec.md" }))),
        Ok(ScriptedReply::answer("I read it.")),
    ]);
    h.mount();
    h.create_agent("arch", "");
    let (terminal, thread) = run_one(&h, "arch");
    assert_eq!(terminal.state, AgentTurnState::Delivered);
    let folded = folded(&h, "spec.md", &thread.id);
    let answer = folded.comments.last().expect("the answer");
    assert_eq!(answer.tool_calls.len(), 1);
    assert_eq!(answer.tool_calls[0].tool, "read_file");
    assert_eq!(answer.tool_calls[0].state, comments::SavedToolState::Done);
    assert_eq!(answer.tool_calls[0].advisor, None);
    assert!(folded.comments[0].tool_calls.is_empty(), "the author's comment carries no tool list",);
}

// AGC-FR-WNQE: a turn with no tool call writes no list.
#[test]
fn a_delivered_answer_without_tool_calls_carries_no_list() {
    let h = Harness::scripted(vec![Ok(ScriptedReply::answer("Nothing to look up."))]);
    h.mount();
    h.create_agent("arch", "");
    let (terminal, thread) = run_one(&h, "arch");
    assert_eq!(terminal.state, AgentTurnState::Delivered);
    let folded = folded(&h, "spec.md", &thread.id);
    assert!(folded.comments.last().expect("the answer").tool_calls.is_empty());
}

// AGC-FR-YBJC, AGC-FR-WNQE: the comment a turn ends on by a question carries the
// tool list of the turn, and the call that appended it is saved as done.
#[test]
fn a_question_comment_carries_the_tool_list_of_its_turn() {
    let h = Harness::scripted(vec![
        Ok(ScriptedReply::calls("read_file", serde_json::json!({ "path": "spec.md" }))),
        Ok(ScriptedReply::calls(
            crate::tools::ask_user_comment::NAME,
            serde_json::json!({ "question": said("Which reading?") }),
        )),
    ]);
    h.mount();
    h.create_agent("arch", "");
    let (terminal, thread) = run_one(&h, "arch");
    assert_eq!(terminal.state, AgentTurnState::AwaitingReply);
    let folded = folded(&h, "spec.md", &thread.id);
    let question = folded.comments.last().expect("the question");
    assert!(question.body.contains("Which reading?"));
    let saved: Vec<(&str, Option<&str>, comments::SavedToolState)> = question
        .tool_calls
        .iter()
        .map(|c| (c.tool.as_str(), c.key_input.as_deref(), c.state))
        .collect();
    assert_eq!(
        saved,
        vec![
            ("read_file", Some("spec.md"), comments::SavedToolState::Done),
            (crate::tools::ask_user_comment::NAME, None, comments::SavedToolState::Done),
        ]
    );
}

// AGC-FR-WNQE, AGC-FR-YBJC: on a comment that a tool appends, the call that the
// loop runs now is saved as done. Every other running call is saved as failed:
// a later call of the same reply that did not run yet, an older running call,
// and a running call of an advisor.
#[test]
fn a_contribution_saves_only_the_appending_call_as_done() {
    let saved = delivery::contribution_tool_calls(
        &[
            tool_call(4, ToolCallState::Running, Some("sec")),
            tool_call(1, ToolCallState::Running, None),
            tool_call(2, ToolCallState::Done, None),
            tool_call(3, ToolCallState::Running, None),
            tool_call(5, ToolCallState::Running, None),
        ],
        Some("call-3"),
    );
    let states: Vec<comments::SavedToolState> = saved.iter().map(|c| c.state).collect();
    assert_eq!(
        states,
        vec![
            comments::SavedToolState::Failed,
            comments::SavedToolState::Done,
            comments::SavedToolState::Done,
            comments::SavedToolState::Failed,
            comments::SavedToolState::Failed,
        ]
    );
    assert_eq!(saved[3].advisor.as_deref(), Some("sec"));
    // With no call running now, no running call is saved as done.
    let none =
        delivery::contribution_tool_calls(&[tool_call(1, ToolCallState::Running, None)], None);
    assert_eq!(none[0].state, comments::SavedToolState::Failed);
}

// AGC-FR-YBJC: a reply that asks the author first and then reads a file saves
// the question call as done and the read, which never ran, as failed.
#[test]
fn a_question_before_a_later_call_of_its_reply_is_the_call_saved_as_done() {
    let h = Harness::scripted(vec![Ok(ScriptedReply::calls(
        crate::tools::ask_user_comment::NAME,
        serde_json::json!({ "question": said("Which reading?") }),
    )
    .and_calls("read_file", serde_json::json!({ "path": "spec.md" })))]);
    h.mount();
    h.create_agent("arch", "");
    let (terminal, thread) = run_one(&h, "arch");
    assert_eq!(terminal.state, AgentTurnState::AwaitingReply);
    let folded = folded(&h, "spec.md", &thread.id);
    let question = folded.comments.last().expect("the question");
    let saved: Vec<(&str, comments::SavedToolState)> =
        question.tool_calls.iter().map(|c| (c.tool.as_str(), c.state)).collect();
    assert_eq!(
        saved,
        vec![
            (crate::tools::ask_user_comment::NAME, comments::SavedToolState::Done),
            ("read_file", comments::SavedToolState::Failed),
        ]
    );
}
