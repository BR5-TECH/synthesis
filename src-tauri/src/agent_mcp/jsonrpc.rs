//! The JSON-RPC methods of the agent MCP endpoint (AME-FR-DTWY, AME-FR-RQPI,
//! AME-FR-VCVJ, AME-FR-QVGE, AME-FR-WIPR).

use serde_json::{json, Value};

use super::{ServedTools, ToolAnswer, ToolCall, WaitingAnswer, SERVER_NAME};
use crate::log_fields;
use crate::logging::{self, Domain, Unpublished, BUFFER};

/// The protocol version answered where the client names none.
const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// One HTTP answer: a status and, for `200`, a JSON body.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: Option<Value>,
}

impl Reply {
    pub fn status(status: u16) -> Reply {
        Reply { status, body: None }
    }

    fn json(body: Value) -> Reply {
        Reply { status: 200, body: Some(body) }
    }
}

fn error(id: Value, code: i64, message: &str) -> Reply {
    Reply::json(
        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    )
}

fn result(id: Value, result: Value) -> Reply {
    Reply::json(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// One request applied: the reply now, or a call that waits (AME-FR-WAOV).
pub enum Answered {
    Now(Reply),
    /// The reply comes when `answer` gives the tool's answer.
    Later {
        id: Value,
        tool: String,
        answer: WaitingAnswer,
        /// AME-FR-GMVJ: the end of the grant the call belongs to.
        grant_end: Option<std::sync::Arc<super::GrantEnd>>,
    },
}

impl From<Reply> for Answered {
    fn from(reply: Reply) -> Self {
        Answered::Now(reply)
    }
}

impl Answered {
    /// The reply, waiting for it where the call waits. Test code and callers
    /// that hold no runtime of their own use the HTTP layer instead.
    pub fn now(self) -> Option<Reply> {
        match self {
            Answered::Now(reply) => Some(reply),
            Answered::Later { .. } => None,
        }
    }
}

/// One JSON-RPC message of a live grant, answered.
pub fn answer(tools: &dyn ServedTools, body: &[u8]) -> Answered {
    let Ok(message) = serde_json::from_slice::<Value>(body) else {
        super::refused("malformed");
        return error(Value::Null, PARSE_ERROR, "Parse error").into();
    };
    let Some(object) = message.as_object() else {
        super::refused("malformed");
        return error(Value::Null, INVALID_REQUEST, "Invalid request: one JSON-RPC message").into();
    };
    let id = object.get("id").cloned();
    let method = object.get("method").and_then(Value::as_str);
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        super::refused("malformed");
        return error(id.unwrap_or(Value::Null), INVALID_REQUEST, "Invalid request").into();
    }
    let Some(method) = method else {
        // A response from the client, which the endpoint never asks for.
        return Reply::status(202).into();
    };
    // AME-FR-DTWY: a notification gets `202` and no body.
    let Some(id) = id else {
        return Reply::status(202).into();
    };
    let params = object.get("params").cloned().unwrap_or(Value::Null);
    match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PROTOCOL_VERSION);
            result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                }),
            )
            .into()
        }
        "ping" => result(id, json!({})).into(),
        "tools/list" => result(id, json!({ "tools": tools.definitions() })).into(),
        "tools/call" => call(tools, id, &params),
        _ => {
            super::refused("unknown_method");
            error(id, METHOD_NOT_FOUND, "Method not found").into()
        }
    }
}

/// AME-FR-VCVJ: one `tools/call`.
fn call(tools: &dyn ServedTools, id: Value, params: &Value) -> Answered {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        super::refused("malformed");
        return error(id, INVALID_PARAMS, "Invalid params: `name` is required").into();
    };
    let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let answer = match tools.call(name, arguments) {
        None => {
            super::refused("unknown_tool");
            return error(id, INVALID_PARAMS, "Unknown tool").into();
        }
        // AME-FR-WAOV: the reply comes when the tool answers.
        Some(ToolCall::Waiting(answer)) => {
            logging::log_debug(
                &Unpublished,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent MCP tool call waits",
                log_fields! { "tool" => name },
            );
            return Answered::Later { id, tool: name.to_string(), answer, grant_end: None };
        }
        Some(ToolCall::Ready(answer)) => answer,
    };
    tool_result(id, name, answer).into()
}

/// AME-FR-VCVJ: the JSON-RPC reply of a tool answer, logged with the tool
/// name and whether the tool accepted the call.
pub(super) fn tool_result(id: Value, name: &str, answer: ToolAnswer) -> Reply {
    let accepted = matches!(answer, ToolAnswer::Data(_));
    // AME-FR-NWWL: the tool name and whether it was accepted, never the
    // arguments.
    logging::log_debug(
        &Unpublished,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "agent MCP tool call",
        log_fields! { "tool" => name, "accepted" => accepted },
    );
    match answer {
        ToolAnswer::Data(data) => result(
            id,
            json!({
                "content": [{ "type": "text", "text": data.to_string() }],
                "structuredContent": data,
                "isError": false,
            }),
        ),
        ToolAnswer::Refused(message) => {
            result(id, json!({ "content": [{ "type": "text", "text": message }], "isError": true }))
        }
    }
}
