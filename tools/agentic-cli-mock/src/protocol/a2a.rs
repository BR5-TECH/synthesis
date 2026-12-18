//! The `a2a` mode: A2A 1.0 over its JSON-RPC binding (ACM-FR-YPFX,
//! ACM-FR-ISWY, ACM-FR-UOIL).
//!
//! - `GET /.well-known/agent-card.json` gives the scenario's `card`, with each
//!   `{base_url}` text replaced by the mock's own base URL.
//! - A `POST` to any path is one JSON-RPC call. It needs `A2A-Version: 1.0`.
//! - `SendStreamingMessage` plays the next scripted turn as a stream of
//!   server-sent events. `SubscribeToTask`, `GetTask` and `CancelTask` act on
//!   the tasks that the turns made.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};

use super::a2a_task::{Event, Live, Task, TaskState};
use super::body::{self, Body, ChannelBody};
use super::server::{accept_until_stopped, lock, serve_http, Shared};
use crate::diagnostics::{FailureRecord, MismatchType};

pub const CARD_PATH: &str = "/.well-known/agent-card.json";

const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const PARSE_ERROR: i64 = -32700;
const TASK_NOT_FOUND: i64 = -32001;
const TASK_NOT_CANCELABLE: i64 = -32002;
const UNSUPPORTED_OPERATION: i64 = -32004;
const VERSION_NOT_SUPPORTED: i64 = -32009;

#[derive(Default)]
struct State {
    next_turn: usize,
    task_count: u64,
    tasks: BTreeMap<String, Task>,
}

struct A2a {
    shared: Arc<Shared>,
    state: Mutex<State>,
}

pub async fn serve(listener: TcpListener, shared: Arc<Shared>, stopped: oneshot::Receiver<()>) {
    let a2a = Arc::new(A2a { shared, state: Mutex::new(State::default()) });
    accept_until_stopped(listener, stopped, |stream| {
        let a2a = Arc::clone(&a2a);
        serve_http(stream, move |request| Arc::clone(&a2a).handle(request));
    })
    .await;
    a2a.finish();
}

/// Put `base_url` in place of each `{base_url}` text in `value`.
pub fn substitute(value: &Value, base_url: &str) -> Value {
    match value {
        Value::String(text) => Value::String(text.replace("{base_url}", base_url)),
        Value::Array(items) => {
            Value::Array(items.iter().map(|v| substitute(v, base_url)).collect())
        }
        Value::Object(map) => {
            Value::Object(map.iter().map(|(k, v)| (k.clone(), substitute(v, base_url))).collect())
        }
        other => other.clone(),
    }
}

fn error(id: &Value, code: i64, message: &str) -> Response<Body> {
    body::json(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    }))
}

fn result(id: &Value, result: Value) -> Response<Body> {
    body::json(&json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// The task id of a `GetTask`, `CancelTask` or `SubscribeToTask` call: `id`,
/// or a `name` of the form `tasks/<id>`.
fn task_id(params: &Value) -> Option<String> {
    if let Some(id) = params["id"].as_str() {
        return Some(id.to_string());
    }
    params["name"].as_str().map(|name| name.strip_prefix("tasks/").unwrap_or(name).to_string())
}

/// The text parts of a message, joined with a line break.
fn text_of(message: &Value) -> String {
    let parts = message["parts"].as_array().map(Vec::as_slice).unwrap_or_default();
    parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n")
}

impl A2a {
    async fn handle(self: Arc<Self>, request: Request<Incoming>) -> Response<Body> {
        if request.method() == Method::GET && request.uri().path() == CARD_PATH {
            return match &self.shared.scenario.card {
                Some(card) => body::json(&substitute(card, &self.shared.base_url())),
                None => body::status(StatusCode::NOT_FOUND),
            };
        }
        if request.method() != Method::POST {
            return body::status(StatusCode::METHOD_NOT_ALLOWED);
        }
        if !self.shared.authorized(request.headers()) {
            return body::status(StatusCode::UNAUTHORIZED);
        }
        let version = request.headers().get("a2a-version").and_then(|v| v.to_str().ok());
        let version_ok = version.map(str::trim) == Some("1.0");
        let Ok(collected) = request.into_body().collect().await else {
            return body::status(StatusCode::BAD_REQUEST);
        };
        let Ok(call) = serde_json::from_slice::<Value>(&collected.to_bytes()) else {
            return error(&Value::Null, PARSE_ERROR, "parse error");
        };
        let id = call.get("id").cloned().unwrap_or(Value::Null);
        if !version_ok {
            return error(&id, VERSION_NOT_SUPPORTED, "VersionNotSupportedError");
        }
        let params = call.get("params").cloned().unwrap_or(Value::Null);
        match call["method"].as_str().unwrap_or_default() {
            "SendStreamingMessage" => self.send_streaming(&id, &params),
            "SubscribeToTask" => self.subscribe(&id, &params),
            "GetTask" => self.with_task(&id, &params, |task| Ok(task.snapshot())),
            "CancelTask" => self.with_task(&id, &params, |task| {
                if task.state.terminal() {
                    return Err((TASK_NOT_CANCELABLE, "TaskNotCancelableError"));
                }
                task.cancel();
                Ok(task.snapshot())
            }),
            _ => error(&id, METHOD_NOT_FOUND, "method not found"),
        }
    }

    /// ACM-FR-YPFX: play the next turn on a new task, or on the task that the
    /// message names.
    fn send_streaming(&self, id: &Value, params: &Value) -> Response<Body> {
        let message = &params["message"];
        if !message.is_object() {
            return error(id, INVALID_PARAMS, "params.message is required");
        }
        let mut state = lock(&self.state);
        // A message can continue a task that is not settled. An unknown task
        // gets `TaskNotFoundError`, and a task in a terminal state gets
        // `UnsupportedOperationError`. Neither takes a turn.
        let named = message["taskId"].as_str().map(str::to_string);
        if let Some(task_id) = &named {
            match state.tasks.get(task_id) {
                None => return error(id, TASK_NOT_FOUND, "TaskNotFoundError"),
                Some(task) if task.state.terminal() => {
                    return error(id, UNSUPPORTED_OPERATION, "UnsupportedOperationError");
                }
                Some(_) => {}
            }
        }
        let index = state.next_turn;
        let turn = self.shared.scenario.turns.get(index);
        // ACM-FR-ISWY: the message must hold the text that the turn waits for.
        if let Some(holds) = turn.and_then(|t| t.holds.as_deref()) {
            if !text_of(message).contains(holds) {
                self.shared
                    .fail(FailureRecord::protocol_mismatch(index, MismatchType::UnexpectedRequest));
                return error(id, INVALID_REQUEST, "expectation mismatch");
            }
        }
        let task_id = match named {
            Some(task_id) => task_id,
            None => {
                state.task_count += 1;
                let number = state.task_count;
                let task_id = format!("task-{number}");
                let context = message["contextId"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("context-{number}"));
                state.tasks.insert(task_id.clone(), Task::new(task_id.clone(), context, index));
                task_id
            }
        };
        state.next_turn += 1;
        let task = state.tasks.get_mut(&task_id).expect("task");
        task.turn = index;
        task.live = None;
        task.receive(message.clone());
        let completed = [Event::Status { state: TaskState::Completed, text: None, data: None }];
        let events = turn.map(|t| t.events.as_slice()).unwrap_or(&completed);
        let (sender, receiver) = mpsc::unbounded_channel();
        task.play(events, Live { sender, request_id: id.clone(), awaits_cancel: false });
        body::stream(ChannelBody(receiver))
    }

    /// Stream the task as it is now, then the events that wait after a
    /// `close`. A held task that is not settled keeps the new stream open for
    /// `CancelTask`, in place of the stream before it. Any other task gives
    /// its snapshot and the stream ends, so a client sees a stream that
    /// closes before the task settles.
    fn subscribe(&self, id: &Value, params: &Value) -> Response<Body> {
        let mut state = lock(&self.state);
        let Some(task) = task_id(params).and_then(|t| state.tasks.get_mut(&t)) else {
            return error(id, TASK_NOT_FOUND, "TaskNotFoundError");
        };
        let (sender, receiver) = mpsc::unbounded_channel();
        let live = Live { sender, request_id: id.clone(), awaits_cancel: false };
        live.send(json!({ "task": task.snapshot() }));
        if !task.pending.is_empty() {
            let pending = std::mem::take(&mut task.pending);
            task.play(&pending, live);
        } else if let Some(held) = task.live.take() {
            // Only a `hold` keeps a stream on the task, so `held` waits for
            // `CancelTask`. A settled task has no stream to take over.
            if !task.state.terminal() {
                task.live = Some(Live { awaits_cancel: held.awaits_cancel, ..live });
            }
        }
        body::stream(ChannelBody(receiver))
    }

    fn with_task(
        &self,
        id: &Value,
        params: &Value,
        act: impl FnOnce(&mut Task) -> Result<Value, (i64, &'static str)>,
    ) -> Response<Body> {
        let mut state = lock(&self.state);
        let Some(task) = task_id(params).and_then(|t| state.tasks.get_mut(&t)) else {
            return error(id, TASK_NOT_FOUND, "TaskNotFoundError");
        };
        match act(task) {
            Ok(value) => result(id, value),
            Err((code, message)) => error(id, code, message),
        }
    }

    /// ACM-FR-UOIL: at the end, a stream that still waits for `CancelTask`,
    /// or a turn that waits for a text that did not arrive, is a failure.
    fn finish(&self) {
        let state = lock(&self.state);
        for task in state.tasks.values() {
            if task.live.as_ref().is_some_and(|l| l.awaits_cancel) && !task.state.terminal() {
                self.shared
                    .fail(FailureRecord::protocol_mismatch(task.turn, MismatchType::ClientClosed));
            }
        }
        let next = state.next_turn;
        if self.shared.scenario.turns.get(next).is_some_and(|t| t.holds.is_some()) {
            self.shared.fail(FailureRecord::protocol_mismatch(next, MismatchType::ClientClosed));
        }
    }
}
