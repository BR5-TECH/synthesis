//! The AG-UI 1.0 events that the application sends, as our own small types: the
//! preview of a turn (`LVT-live-text.md`) and the AG-UI server
//! (`AGS-agui-server.md`). A test checks each one against the JSON schema of the
//! protocol (LVT-FR-NTMI, AGS-FR-FEKC).

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTOCOL_VERSION: &str = "1.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Assistant,
    /// LVT-FR-CYTT: the role of a reasoning message.
    Reasoning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE", rename_all_fields = "camelCase")]
pub enum Event {
    RunStarted {
        thread_id: String,
        run_id: String,
        protocol_version: String,
    },
    TextMessageStart {
        message_id: String,
        role: Role,
        /// The name of the agent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    TextMessageContent {
        message_id: String,
        delta: String,
    },
    TextMessageEnd {
        message_id: String,
    },
    /// LVT-FR-CYTT: the reasoning that a remote agent sends.
    ReasoningMessageStart {
        message_id: String,
        role: Role,
    },
    ReasoningMessageContent {
        message_id: String,
        delta: String,
    },
    ReasoningMessageEnd {
        message_id: String,
    },
    ToolCallStart {
        tool_call_id: String,
        tool_call_name: String,
    },
    ToolCallArgs {
        tool_call_id: String,
        delta: String,
    },
    ToolCallEnd {
        tool_call_id: String,
    },
    ToolCallResult {
        message_id: String,
        tool_call_id: String,
        content: String,
    },
    /// AGS-FR-VINC: something that a client draws as its own part.
    ActivitySnapshot {
        message_id: String,
        activity_type: String,
        content: Value,
        replace: bool,
    },
    /// The whole conversation, in the message shapes of the protocol.
    MessagesSnapshot {
        messages: Vec<Value>,
    },
    Custom {
        name: String,
        value: Value,
    },
    RunFinished {
        thread_id: String,
        run_id: String,
        outcome: Outcome,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        usage: Vec<TokenUsage>,
    },
    RunError {
        message: String,
        code: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Outcome {
    Success,
    Cancelled,
    /// AGS-FR-THFK.
    Interrupt {
        interrupts: Vec<Interrupt>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Interrupt {
    pub id: String,
    pub reason: String,
    pub message: String,
    pub response_schema: Value,
}

/// AGS-FR-VFYD. The cached tokens are a part of the input tokens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
}

/// LVT-FR-STNQ, LVT contract surface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveBatch {
    pub turn_id: String,
    pub discussion_id: String,
    pub number: u64,
    pub events: Vec<Event>,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    const SCHEMA: &str = include_str!("agent_conversations/testdata/ag-ui-1.0.schema.json");

    /// What the schema of the protocol says against one event.
    pub(crate) fn faults(event: &Value) -> Vec<String> {
        static VALIDATOR: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        let validator = VALIDATOR.get_or_init(|| {
            let schema: Value = serde_json::from_str(SCHEMA).unwrap();
            jsonschema::validator_for(&schema).expect("the schema")
        });
        validator.iter_errors(event).map(|fault| fault.to_string()).collect()
    }

    // LVT-FR-NTMI, LVT-FR-QTHD, LVT-FR-ORKF, AGS-FR-FEKC.
    #[test]
    fn each_event_is_valid_in_the_schema_of_the_protocol() {
        let id = || "turn-1".to_string();
        let events = [
            Event::RunStarted {
                thread_id: id(),
                run_id: id(),
                protocol_version: PROTOCOL_VERSION.into(),
            },
            Event::TextMessageStart { message_id: id(), role: Role::Assistant, name: None },
            Event::TextMessageStart {
                message_id: id(),
                role: Role::Assistant,
                name: Some("Gerald".into()),
            },
            Event::TextMessageContent { message_id: id(), delta: "Hi".into() },
            Event::TextMessageEnd { message_id: id() },
            Event::ReasoningMessageStart { message_id: id(), role: Role::Reasoning },
            Event::ReasoningMessageContent { message_id: id(), delta: "Hm".into() },
            Event::ReasoningMessageEnd { message_id: id() },
            Event::ToolCallStart { tool_call_id: id(), tool_call_name: "recall".into() },
            Event::ToolCallEnd { tool_call_id: id() },
            Event::ToolCallResult { message_id: id(), tool_call_id: id(), content: "".into() },
            Event::ToolCallArgs { tool_call_id: id(), delta: "{}".into() },
            Event::Custom { name: "synthesis.quiet".into(), value: json!({ "reason": "x" }) },
            Event::MessagesSnapshot { messages: Vec::new() },
            Event::RunFinished {
                thread_id: id(),
                run_id: id(),
                outcome: Outcome::Interrupt {
                    interrupts: vec![Interrupt {
                        id: id(),
                        reason: "author_input".into(),
                        message: "Which one?".into(),
                        response_schema: json!({ "type": "string" }),
                    }],
                },
                usage: vec![TokenUsage {
                    model: Some("m".into()),
                    input_tokens: 100,
                    cached_input_tokens: 90,
                    output_tokens: 7,
                }],
            },
            Event::RunFinished {
                thread_id: id(),
                run_id: id(),
                outcome: Outcome::Success,
                usage: Vec::new(),
            },
            Event::RunFinished {
                thread_id: id(),
                run_id: id(),
                outcome: Outcome::Cancelled,
                usage: Vec::new(),
            },
            Event::RunError { message: "The turn failed.".into(), code: "unreachable".into() },
        ];
        for event in events {
            let value = serde_json::to_value(&event).unwrap();
            assert_eq!(faults(&value), Vec::<String>::new(), "{value}");
            assert_eq!(serde_json::from_value::<Event>(value).unwrap(), event);
        }
        assert_ne!(faults(&json!({ "type": "RUN_STARTED" })), Vec::<String>::new());
    }
}
