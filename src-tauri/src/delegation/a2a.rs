//! The A2A 1.0 JSON-RPC shapes of a delegation (DLG-FR-DYQI). The transport is in
//! process (DLG-FR-IHKJ): a client hands a [`Request`] to an [`A2aServer`] and
//! reads its [`Response`]. No socket is opened.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SEND_MESSAGE: &str = "SendMessage";
pub const GET_TASK: &str = "GetTask";
pub const CANCEL_TASK: &str = "CancelTask";

pub const ROLE_USER: &str = "ROLE_USER";

/// A2A `TaskNotFoundError`.
pub const CODE_TASK_NOT_FOUND: i64 = -32001;
/// JSON-RPC invalid params.
pub const CODE_INVALID_PARAMS: i64 = -32602;
/// JSON-RPC method not found.
pub const CODE_METHOD_NOT_FOUND: i64 = -32601;

/// DLG-FR-FDIF: the states of a task.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum A2aTaskState {
    #[serde(rename = "TASK_STATE_SUBMITTED")]
    Submitted,
    #[serde(rename = "TASK_STATE_WORKING")]
    Working,
    #[serde(rename = "TASK_STATE_COMPLETED")]
    Completed,
    #[serde(rename = "TASK_STATE_FAILED")]
    Failed,
    #[serde(rename = "TASK_STATE_CANCELED")]
    Canceled,
}

impl A2aTaskState {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Canceled)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Part {
    pub text: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub message_id: String,
    pub role: String,
    pub parts: Vec<Part>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub metadata: Value,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct A2aTaskStatus {
    pub state: A2aTaskState,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub artifact_id: String,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub context_id: String,
    pub status: A2aTaskStatus,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
}

impl Task {
    /// DLG-FR-KWAH: the text of the result of a completed task.
    pub fn result_text(&self) -> Option<&str> {
        self.artifacts.first().and_then(|a| a.parts.first()).map(|p| p.text.as_str())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Request {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    pub params: Value,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Response {
    pub jsonrpc: String,
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl Response {
    pub fn result(id: u64, result: Value) -> Self {
        Self { jsonrpc: "2.0".into(), id, result: Some(result), error: None }
    }

    pub fn error(id: u64, code: i64, message: &str) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            id,
            result: None,
            error: Some(RpcError { code, message: message.into() }),
        }
    }
}

/// The side that runs the sub-agents.
pub trait A2aServer {
    fn handle(&self, request: Request) -> Response;
}

/// The side that gives out tasks: the delegating turn.
pub struct Client<'a> {
    server: &'a dyn A2aServer,
    next_id: std::cell::Cell<u64>,
}

impl<'a> Client<'a> {
    pub fn new(server: &'a dyn A2aServer) -> Self {
        Self { server, next_id: std::cell::Cell::new(1) }
    }

    fn call(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        let response = self.server.handle(Request {
            jsonrpc: "2.0".into(),
            id,
            method: method.into(),
            params,
        });
        match (response.result, response.error) {
            (Some(result), None) => Ok(result),
            (_, Some(error)) => Err(error),
            (None, None) => Err(RpcError { code: CODE_INVALID_PARAMS, message: "empty".into() }),
        }
    }

    fn task(value: Value) -> Result<Task, RpcError> {
        serde_json::from_value(value)
            .map_err(|_| RpcError { code: CODE_INVALID_PARAMS, message: "not a task".into() })
    }

    /// `SendMessage`: a new task for the agent the message names.
    pub fn send_message(&self, message: Message) -> Result<Task, RpcError> {
        let result = self.call(SEND_MESSAGE, serde_json::json!({ "message": message }))?;
        Self::task(result.get("task").cloned().unwrap_or(Value::Null))
    }

    pub fn get_task(&self, id: &str) -> Result<Task, RpcError> {
        Self::task(self.call(GET_TASK, serde_json::json!({ "id": id }))?)
    }

    pub fn cancel_task(&self, id: &str) -> Result<Task, RpcError> {
        Self::task(self.call(CANCEL_TASK, serde_json::json!({ "id": id }))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // DLG-FR-DYQI, DLG-FR-FDIF, DLG-FR-KWAH: the wire names of the message, the
    // states, and the artifact are those of A2A 1.0.
    #[test]
    fn the_shapes_use_the_a2a_names() {
        let message = Message {
            message_id: "m1".into(),
            role: ROLE_USER.into(),
            parts: vec![Part { text: "brief".into() }],
            metadata: serde_json::json!({ "agent": "arch" }),
        };
        let wire = serde_json::to_value(&message).unwrap();
        assert_eq!(wire["messageId"], "m1");
        assert_eq!(wire["role"], "ROLE_USER");
        assert_eq!(wire["parts"][0]["text"], "brief");
        let task = Task {
            id: "t".into(),
            context_id: "c".into(),
            status: A2aTaskStatus { state: A2aTaskState::Canceled },
            artifacts: vec![Artifact {
                artifact_id: "a".into(),
                parts: vec![Part { text: "result".into() }],
            }],
        };
        let wire = serde_json::to_value(&task).unwrap();
        assert_eq!(wire["status"]["state"], "TASK_STATE_CANCELED");
        assert_eq!(wire["artifacts"][0]["artifactId"], "a");
        assert_eq!(wire["contextId"], "c");
        assert_eq!(task.result_text(), Some("result"));
    }
}
