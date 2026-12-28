//! The two versions of the protocol (APS-FR-WFGW, APS-FR-MFJU, APS-FR-ULTF).
//! The shapes are those of `schema/v1/schema.json` and `schema/v2/schema.json`
//! of the protocol.

use serde_json::{json, Value};

use super::super::session::Session;
use super::super::{Outcome, Place, SessionEvent, ToolState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Version {
    V1 = 1,
    V2 = 2,
}

pub const SUPPORTED: [i64; 2] = [1, 2];

impl Version {
    /// APS-FR-XUSG: the highest version that is not above `requested`.
    pub fn select(requested: i64) -> Option<Version> {
        match requested {
            ..=0 => None,
            1 => Some(Version::V1),
            _ => Some(Version::V2),
        }
    }

    pub fn initialized(self) -> Value {
        let info = json!({
            "name": "synthesis", "title": "Synthesis", "version": env!("CARGO_PKG_VERSION"),
        });
        match self {
            // APS-FR-UMGS: no MCP server of the client is used.
            Version::V1 => json!({
                "protocolVersion": 1,
                "agentInfo": info,
                "agentCapabilities": {
                    "loadSession": true,
                    "promptCapabilities": {},
                    "mcpCapabilities": { "http": false, "sse": false },
                    "sessionCapabilities": { "list": {}, "resume": {}, "close": {} },
                },
                "authMethods": [],
            }),
            Version::V2 => json!({
                "protocolVersion": 2,
                "info": info,
                "capabilities": { "session": { "prompt": {} } },
            }),
        }
    }

    /// APS-FR-URSX: the config options of a session.
    pub fn config(self, session: &Session, places: &[(Place, String)]) -> Value {
        let options: Vec<Value> =
            places.iter().map(|(p, name)| json!({ "value": p.value(), "name": name })).collect();
        let id = match self {
            Version::V1 => "id",
            Version::V2 => "configId",
        };
        json!([{
            id: "surface",
            "name": "Surface",
            "description": "Where the next prompts go.",
            "type": "select",
            "currentValue": session.place.value(),
            "options": options,
        }])
    }

    /// The `update` objects that tell a client about `event`.
    pub fn updates(self, event: &SessionEvent) -> Vec<Value> {
        let text = |text: &str| json!({ "type": "text", "text": text });
        match (self, event) {
            (Version::V1, SessionEvent::UserMessage { id, text: body }) => vec![json!({
                "sessionUpdate": "user_message_chunk", "messageId": id, "content": text(body),
            })],
            (
                Version::V1,
                SessionEvent::AgentMessage { id, text: body, .. }
                | SessionEvent::Waiting { id, text: body, told: false },
            ) => vec![json!({
                "sessionUpdate": "agent_message_chunk", "messageId": id, "content": text(body),
            })],
            (Version::V2, SessionEvent::UserMessage { id, text: body }) => vec![json!({
                "sessionUpdate": "user_message", "messageId": id, "content": [text(body)],
            })],
            (
                Version::V2,
                SessionEvent::AgentMessage { id, text: body, .. }
                | SessionEvent::Waiting { id, text: body, told: false },
            ) => vec![json!({
                "sessionUpdate": "agent_message", "messageId": id, "content": [text(body)],
            })],
            // A client of this protocol gets the comment of a panel, and not the panel.
            (_, SessionEvent::Panel { .. }) => Vec::new(),
            (_, SessionEvent::ToolCall { id, name, input, state, new }) => {
                let status = match state {
                    ToolState::Running => "in_progress",
                    ToolState::Done => "completed",
                    ToolState::Failed => "failed",
                };
                let mut update = json!({
                    "sessionUpdate": "tool_call_update", "toolCallId": id, "status": status,
                });
                if *new {
                    let title = match input {
                        Some(input) => format!("{name}: {input}"),
                        None => name.clone(),
                    };
                    update["title"] = json!(title);
                    update["name"] = json!(name);
                    update["kind"] = json!(kind_of(name));
                    if self == Version::V1 {
                        update["sessionUpdate"] = json!("tool_call");
                    }
                }
                vec![update]
            }
            (_, SessionEvent::Waiting { told: true, .. }) => Vec::new(),
            (Version::V1, SessionEvent::TurnStarted | SessionEvent::Idle(_)) => Vec::new(),
            (Version::V2, SessionEvent::TurnStarted) => {
                vec![json!({ "sessionUpdate": "state_update", "state": "running" })]
            }
            (Version::V2, SessionEvent::Idle(outcome)) => {
                let mut update = json!({ "sessionUpdate": "state_update", "state": "idle" });
                update["stopReason"] = json!(match outcome {
                    Outcome::EndTurn => "end_turn",
                    Outcome::Cancelled => "cancelled",
                    Outcome::Failed(_) => "error",
                });
                if let Outcome::Failed(code) = outcome {
                    update["_meta"] = json!({ "failure": code });
                }
                vec![update]
            }
        }
    }
}

/// APS-FR-GZQB: the kind of a tool, from its name.
fn kind_of(name: &str) -> &'static str {
    let starts = |prefixes: &[&str]| prefixes.iter().any(|p| name.starts_with(p));
    if name.contains("web_fetch") {
        "fetch"
    } else if starts(&["search_", "list_", "recall"]) || name.contains("web_search") {
        "search"
    } else if starts(&["read_", "get_", "load_", "measure_"]) {
        "read"
    } else if starts(&["propose_", "decide_", "remember", "forget", "confirm_"]) {
        "edit"
    } else {
        "other"
    }
}
