//! The JSON-RPC methods of the agent MCP endpoint (AME-FR-DTWY, AME-FR-RQPI,
//! AME-FR-VCVJ, AME-FR-QVGE, AME-FR-WIPR).

use serde_json::{json, Value};

use super::{ServedTools, ToolAnswer, SERVER_NAME};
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

/// One JSON-RPC message of a live grant, answered.
pub fn answer(tools: &dyn ServedTools, body: &[u8]) -> Reply {
    let Ok(message) = serde_json::from_slice::<Value>(body) else {
        super::refused("malformed");
        return error(Value::Null, PARSE_ERROR, "Parse error");
    };
    let Some(object) = message.as_object() else {
        super::refused("malformed");
        return error(Value::Null, INVALID_REQUEST, "Invalid request: one JSON-RPC message");
    };
    let id = object.get("id").cloned();
    let method = object.get("method").and_then(Value::as_str);
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        super::refused("malformed");
        return error(id.unwrap_or(Value::Null), INVALID_REQUEST, "Invalid request");
    }
    let Some(method) = method else {
        // A response from the client, which the endpoint never asks for.
        return Reply::status(202);
    };
    // AME-FR-DTWY: a notification gets `202` and no body.
    let Some(id) = id else {
        return Reply::status(202);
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
        }
        "ping" => result(id, json!({})),
        "tools/list" => result(id, json!({ "tools": tools.definitions() })),
        "tools/call" => call(tools, id, &params),
        _ => {
            super::refused("unknown_method");
            error(id, METHOD_NOT_FOUND, "Method not found")
        }
    }
}

/// AME-FR-VCVJ: one `tools/call`.
fn call(tools: &dyn ServedTools, id: Value, params: &Value) -> Reply {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        super::refused("malformed");
        return error(id, INVALID_PARAMS, "Invalid params: `name` is required");
    };
    let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let Some(answer) = tools.call(name, arguments) else {
        super::refused("unknown_tool");
        return error(id, INVALID_PARAMS, "Unknown tool");
    };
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
