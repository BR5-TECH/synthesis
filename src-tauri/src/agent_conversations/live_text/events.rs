//! LVT-FR-QTHD: the AG-UI 1.0 events of a run, as our own small types. A test checks
//! each one against the JSON schema of the protocol (LVT-FR-NTMI).

use serde::Serialize;

pub(super) const PROTOCOL_VERSION: &str = "1.0";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE", rename_all_fields = "camelCase")]
pub(super) enum Event {
    RunStarted {
        thread_id: String,
        run_id: String,
        protocol_version: &'static str,
    },
    TextMessageStart {
        message_id: String,
        role: &'static str,
    },
    TextMessageContent {
        message_id: String,
        delta: String,
    },
    TextMessageEnd {
        message_id: String,
    },
    ToolCallStart {
        tool_call_id: String,
        tool_call_name: String,
    },
    ToolCallEnd {
        tool_call_id: String,
    },
    ToolCallResult {
        message_id: String,
        tool_call_id: String,
        content: &'static str,
    },
    /// LVT-FR-EBJJ: always empty, because nothing that is set aside stays.
    MessagesSnapshot {
        messages: [(); 0],
    },
    RunFinished {
        thread_id: String,
        run_id: String,
        outcome: Outcome,
    },
    RunError {
        message: String,
        code: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Outcome {
    Success,
    Cancelled,
}

/// LVT-FR-STNQ, LVT contract surface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveBatch {
    pub turn_id: String,
    pub discussion_id: String,
    pub number: u64,
    pub events: Vec<Event>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEMA: &str = include_str!("../testdata/ag-ui-1.0.schema.json");

    // LVT-FR-NTMI, LVT-FR-QTHD, LVT-FR-ORKF.
    #[test]
    fn each_event_is_valid_in_the_schema_of_the_protocol() {
        let schema: serde_json::Value = serde_json::from_str(SCHEMA).unwrap();
        let validator = jsonschema::validator_for(&schema).expect("the schema");
        let id = || "turn-1".to_string();
        let events = [
            Event::RunStarted { thread_id: id(), run_id: id(), protocol_version: PROTOCOL_VERSION },
            Event::TextMessageStart { message_id: id(), role: "assistant" },
            Event::TextMessageContent { message_id: id(), delta: "Hi".into() },
            Event::TextMessageEnd { message_id: id() },
            Event::ToolCallStart { tool_call_id: id(), tool_call_name: "recall".into() },
            Event::ToolCallEnd { tool_call_id: id() },
            Event::ToolCallResult { message_id: id(), tool_call_id: id(), content: "" },
            Event::MessagesSnapshot { messages: [] },
            Event::RunFinished { thread_id: id(), run_id: id(), outcome: Outcome::Success },
            Event::RunFinished { thread_id: id(), run_id: id(), outcome: Outcome::Cancelled },
            Event::RunError { message: "The turn failed.".into(), code: "unreachable".into() },
        ];
        for event in events {
            let value = serde_json::to_value(&event).unwrap();
            let faults: Vec<String> =
                validator.iter_errors(&value).map(|fault| fault.to_string()).collect();
            assert!(faults.is_empty(), "{value}: {faults:?}");
        }
        assert!(!validator.is_valid(&serde_json::json!({ "type": "RUN_STARTED" })));
    }
}
