//! The topic tag of a model reply (`TPL-conversation-topics.md` TPL-FR-EUOU).
//!
//! The tag is cut when the reply arrives: from its text, and from the text that a
//! tool call gives as the body of a comment. So the exchange, its replay, the
//! activity, the records of the tools, and the other agents of a group never hold
//! it. What the tag said waits for the comment that this turn appends.

use super::*;
use rig::completion::message::AssistantContent;

/// The arguments of a tool that become the body of a comment. The other text of a
/// call, such as the new text of a file, is material and stays as it is.
const COMMENT_ARGUMENTS: [&str; 5] = ["rationale", "message", "question", "reason", "comment"];

/// Cut the tags of `text`, and keep what the first one of the reply said.
fn cut(text: &mut String, read: &mut comments::TopicRead) {
    if !text.contains("<topic>") && !text.contains("</topic>") {
        return;
    }
    let taken = comments::take_topic_tag(text);
    *text = taken.body;
    if *read == comments::TopicRead::None {
        *read = taken.read;
    }
}

fn cut_arguments(call: &mut rig::completion::message::ToolCall, read: &mut comments::TopicRead) {
    let arguments = &mut call.function.arguments;
    for name in COMMENT_ARGUMENTS {
        if let Some(serde_json::Value::String(text)) = arguments.get_mut(name) {
            cut(text, read);
        }
    }
    let questions = arguments.get_mut("questions").and_then(serde_json::Value::as_array_mut);
    for question in questions.into_iter().flatten() {
        if let Some(serde_json::Value::String(text)) = question.get_mut("question") {
            cut(text, read);
        }
    }
}

/// TPL-FR-PIQL, TPL-FR-EUOU: cut each topic tag of a reply. The first one counts.
pub(super) fn take_reply_topic(reply: &mut ModelReply) {
    let mut read = comments::TopicRead::None;
    cut(&mut reply.text, &mut read);
    for call in &mut reply.tool_calls {
        cut_arguments(call, &mut read);
    }
    // CVL-FR-ETAH: the turn that goes back into the exchange has the same text
    // and the same calls. What its tags say is known already.
    if let Some(turn) = &mut reply.turn {
        let mut again = comments::TopicRead::None;
        for block in &mut turn.content {
            match block {
                AssistantContent::Text(text) => cut(&mut text.text, &mut again),
                AssistantContent::ToolCall(call) => cut_arguments(call, &mut again),
                _ => {}
            }
        }
    }
    reply.topic = read;
}

/// TPL-FR-WSFI, TPL-FR-MQGE: hand the tag of a reply to the next comment that this
/// turn appends. The reply of an advisor and of a sub-agent is no comment.
pub(super) fn keep_for_comment(plan: &TurnPlan, reply: &ModelReply) {
    let comments_of_its_own = plan.sub_agent.is_none() && role_of(plan) != Some(GroupRole::Advisor);
    // Each reply speaks for itself, so one with no tag also ends an earlier tag
    // that no comment took.
    if comments_of_its_own {
        let discussion_id = plan.origin.discussion_id();
        comments::set_turn_topic(discussion_id, &plan.author, reply.topic.clone());
    }
}

/// The end of the turn: a tag that no comment took goes.
pub(super) fn forget(plan: &TurnPlan) {
    if plan.sub_agent.is_none() && role_of(plan) != Some(GroupRole::Advisor) {
        let discussion_id = plan.origin.discussion_id();
        comments::set_turn_topic(discussion_id, &plan.author, comments::TopicRead::None);
    }
}
