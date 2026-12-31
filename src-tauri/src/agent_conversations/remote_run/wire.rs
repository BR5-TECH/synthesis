//! The `RunAgentInput` of one run (RAC-FR-RJDN): the instructions, the
//! material, each reply and tool result of the turn, and the tools.

use rig::completion::message::{AssistantContent, ToolResultContent, UserContent};
use rig::completion::Message;
use serde_json::{json, Value};

use super::super::AgentRequest;

/// The start of the id of each message that the application writes, so a
/// snapshot of the agent tells its own messages apart from them.
pub(super) const OWN_ID: &str = "syn-";

/// What names one run.
pub(super) struct RunIds<'a> {
    pub thread: &'a str,
    pub run: &'a str,
    pub version: &'a str,
}

/// RAC-FR-RJDN. `resume` answers the interrupts of an earlier run
/// (RAC-FR-KNCT).
pub(super) fn run_input(
    ids: &RunIds<'_>,
    request: &AgentRequest,
    exchange: &[Message],
    resume: &[Value],
) -> Value {
    let tools: Vec<Value> = request
        .tools
        .iter()
        .map(
            |t| json!({ "name": t.name, "description": t.description, "parameters": t.parameters }),
        )
        .collect();
    let mut messages = Vec::new();
    let mut add = |mut message: Value| {
        message["id"] = json!(format!("{OWN_ID}{}", messages.len()));
        messages.push(message);
    };
    add(json!({ "role": "system", "content": request.instructions }));
    for message in exchange {
        convert(message, &mut add);
    }
    let mut input = json!({
        "threadId": ids.thread,
        "runId": ids.run,
        "protocolVersion": ids.version,
        "state": {},
        "messages": messages,
        "tools": tools,
        "context": [],
        "forwardedProps": {},
    });
    if !resume.is_empty() {
        input["resume"] = Value::Array(resume.to_vec());
    }
    input
}

fn convert(message: &Message, add: &mut impl FnMut(Value)) {
    match message {
        Message::System { content } => add(json!({ "role": "system", "content": content })),
        Message::User { content } => {
            let mut text = Vec::new();
            for part in content.iter() {
                match part {
                    UserContent::Text(t) => text.push(t.text.clone()),
                    UserContent::ToolResult(result) => {
                        let output: Vec<String> = result
                            .content
                            .iter()
                            .filter_map(|part| match part {
                                ToolResultContent::Text(text) => Some(text.text.clone()),
                                ToolResultContent::Json { value } => Some(value.to_string()),
                                _ => None,
                            })
                            .collect();
                        add(json!({
                            "role": "tool",
                            "toolCallId": result.call.to_string(),
                            "content": output.join("\n"),
                        }));
                    }
                    // RAC-FR-SHRV: no picture goes as bytes.
                    _ => {}
                }
            }
            if !text.is_empty() {
                add(json!({ "role": "user", "content": text.join("\n\n") }));
            }
        }
        Message::Assistant(turn) => {
            let mut text = String::new();
            let mut calls = Vec::new();
            for part in turn.content.iter() {
                match part {
                    AssistantContent::Text(t) => text.push_str(&t.text),
                    AssistantContent::ToolCall(call) => calls.push(json!({
                        "id": call.id.to_string(),
                        "type": "function",
                        "function": {
                            "name": call.function.name.to_string(),
                            "arguments": Value::Object(call.function.arguments.clone()).to_string(),
                        },
                    })),
                    _ => {}
                }
            }
            let mut message = json!({ "role": "assistant", "content": text });
            if !calls.is_empty() {
                message["toolCalls"] = Value::Array(calls);
            }
            add(message);
        }
    }
}
