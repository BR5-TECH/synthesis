//! The ACP scenario engine (ACM-FR-PHBX, ACM-FR-ISWY, ACM-FR-UOIL).
//!
//! The engine plays a protocol scenario on one message channel. The channel
//! is a line stream for `acp-stdio`, and a bridge to a WebSocket connection or
//! to a streamable HTTP connection for the server modes. The engine is the
//! same for all three.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};

use super::{end_turn, ProtocolScenario, Step};
use crate::diagnostics::MismatchType;

/// The JSON-RPC error code of a request that a failed scenario cannot answer.
const SCENARIO_FAILED: i64 = -32603;

/// One channel of JSON-RPC messages between the client and the mock agent.
pub trait Channel {
    /// The next message of the client. `None` when the client closed.
    fn receive(&mut self) -> Option<Value>;
    /// The next message of the client where one is already here. It does not
    /// wait.
    fn try_receive(&mut self) -> Option<Value>;
    /// Send one message to the client.
    fn send(&mut self, message: Value);
}

/// Newline-delimited JSON-RPC on a reader and a writer (`acp-stdio`).
pub struct LineChannel<'a> {
    pub input: BufReader<&'a mut dyn Read>,
    pub output: &'a mut dyn Write,
}

impl LineChannel<'_> {
    fn read_line(&mut self) -> Option<Option<Value>> {
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(serde_json::from_str::<Value>(line.trim()).ok()),
        }
    }
}

impl Channel for LineChannel<'_> {
    fn receive(&mut self) -> Option<Value> {
        loop {
            if let Some(message) = self.read_line()? {
                return Some(message);
            }
        }
    }

    /// Only a whole line that the reader already holds counts. The mock
    /// never waits on stdin here.
    fn try_receive(&mut self) -> Option<Value> {
        while self.input.buffer().contains(&b'\n') {
            if let Some(message) = self.read_line()? {
                return Some(message);
            }
        }
        None
    }

    fn send(&mut self, message: Value) {
        let mut line = message.to_string();
        line.push('\n');
        let _ = self.output.write_all(line.as_bytes());
        let _ = self.output.flush();
    }
}

/// A channel that a server transport feeds: messages of the client come in on
/// a queue, and messages of the agent go out through a function.
pub struct BridgeChannel {
    pub input: std::sync::mpsc::Receiver<Value>,
    pub output: Box<dyn FnMut(Value) + Send>,
}

impl Channel for BridgeChannel {
    fn receive(&mut self) -> Option<Value> {
        self.input.recv().ok()
    }

    fn try_receive(&mut self) -> Option<Value> {
        self.input.try_recv().ok()
    }

    fn send(&mut self, message: Value) {
        (self.output)(message);
    }
}

/// ACM-FR-ISWY: the text content of a message of the client, which a `holds`
/// text must be part of. For a `session/prompt` it is the text of the content
/// blocks. For an answer it is every text value of the `result`, for example
/// the `optionId` and the `outcome` of a permission answer. For any other
/// message it is every text value of the `params`. Keys and JSON syntax are
/// never part of it.
pub fn text_content(message: &Value) -> String {
    let mut texts = Vec::new();
    if let Some(blocks) = message["params"]["prompt"].as_array() {
        texts.extend(blocks.iter().filter_map(|b| b["text"].as_str()).map(str::to_string));
    } else if message.get("method").is_none() {
        leaves(&message["result"], &mut texts);
    } else {
        leaves(&message["params"], &mut texts);
    }
    texts.join("\n")
}

fn leaves(value: &Value, texts: &mut Vec<String>) {
    match value {
        Value::String(text) => texts.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|v| leaves(v, texts)),
        Value::Object(map) => map.values().for_each(|v| leaves(v, texts)),
        _ => {}
    }
}

fn holds_text(message: &Value, holds: &Option<String>) -> bool {
    holds.as_ref().is_none_or(|h| text_content(message).contains(h.as_str()))
}

/// A step that did not get what it waits for: the step index and the
/// category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failed(pub usize, pub MismatchType);

/// The `initialize` result that the scenario's capabilities give.
pub fn initialize_result(scenario: &ProtocolScenario) -> Value {
    let agent = &scenario.agent;
    let mut sessions = serde_json::Map::new();
    if agent.resume {
        sessions.insert("resume".into(), json!({}));
    }
    if agent.close {
        sessions.insert("close".into(), json!({}));
    }
    json!({
        "protocolVersion": agent.protocol_version.unwrap_or(1),
        "agentCapabilities": {
            "loadSession": agent.load_session,
            "sessionCapabilities": sessions,
        },
        "agentInfo": { "name": "agentic-cli-mock", "version": env!("CARGO_PKG_VERSION") },
        "authMethods": [],
    })
}

/// One ACP agent on one channel.
struct Agent<'a> {
    scenario: &'a ProtocolScenario,
    channel: &'a mut dyn Channel,
    session: String,
    /// The next prompt script. The server modes share it between their
    /// connections, so the prompts play in order across connections.
    prompts: &'a AtomicUsize,
    next_id: u64,
    /// Messages of the client that the agent took from the channel before a
    /// step or the main loop reads them, in the order they came.
    backlog: VecDeque<Value>,
}

impl Agent<'_> {
    fn respond(&mut self, id: &Value, result: Value) {
        self.channel.send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    fn refuse(&mut self, id: &Value, code: i64, message: &str) {
        self.channel.send(
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
        );
    }

    fn update(&mut self, update: &Value) {
        let session = self.session.clone();
        self.channel.send(json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": { "sessionId": session, "update": update },
        }));
    }

    /// The next message of the client: the oldest of the backlog, else the
    /// next one of the channel.
    fn next_message(&mut self) -> Option<Value> {
        self.backlog.pop_front().or_else(|| self.channel.receive())
    }

    /// ACM-FR-PHBX: true where the client cancelled the live prompt while
    /// the agent played steps that do not wait. The agent takes every message
    /// that is already here into the backlog, and removes the first
    /// `session/cancel` that comes before a new `session/prompt`.
    fn cancel_queued(&mut self) -> bool {
        while let Some(message) = self.channel.try_receive() {
            self.backlog.push_back(message);
        }
        let mut at = None;
        for (index, message) in self.backlog.iter().enumerate() {
            match message["method"].as_str() {
                Some("session/prompt") => break,
                Some("session/cancel") => {
                    at = Some(index);
                    break;
                }
                _ => {}
            }
        }
        at.and_then(|index| self.backlog.remove(index)).is_some()
    }

    /// ACM-FR-PHBX: play the next prompt's steps, then return its stop
    /// reason. A `session/cancel` ends the steps and the prompt returns
    /// `cancelled`. ACM-FR-UOIL: a failed step ends the prompt with a JSON-RPC
    /// error, and every request that is already here gets one too.
    fn prompt(&mut self, request: &Value) -> Result<(), Failed> {
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        match self.play(request) {
            Ok(reason) => {
                self.respond(&id, json!({ "stopReason": reason }));
                Ok(())
            }
            Err((failed, refused)) => {
                if !refused {
                    self.refuse(&id, SCENARIO_FAILED, "scenario failed");
                }
                self.refuse_pending();
                Err(failed)
            }
        }
    }

    /// Play the steps of the next prompt script and give the stop reason.
    /// `Err` holds the failure and true where the prompt request has its
    /// error already. ACM-FR-ISWY: an `expect` step of `session/prompt` that
    /// is the first step of the script is matched against `request`, the
    /// `session/prompt` that began the prompt.
    fn play(&mut self, request: &Value) -> Result<String, (Failed, bool)> {
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let script = self.scenario.prompts.get(self.prompts.fetch_add(1, Ordering::SeqCst));
        let mut cancelled = false;
        if let Some(script) = script {
            let mut steps = script.steps.iter().enumerate().peekable();
            if let Some((_, Step::Expect { method, holds })) = steps.peek() {
                if method == "session/prompt" {
                    if !holds_text(request, holds) {
                        self.refuse(&id, -32600, "expectation mismatch");
                        return Err((Failed(0, MismatchType::UnexpectedRequest), true));
                    }
                    steps.next();
                }
            }
            for (index, step) in steps {
                if self.cancel_queued() || self.step(index, step).map_err(|f| (f, false))? {
                    cancelled = true;
                    break;
                }
            }
        }
        cancelled = cancelled || self.cancel_queued();
        Ok(match (cancelled, script) {
            (true, _) => "cancelled".to_string(),
            (false, Some(script)) => script.stop_reason.clone(),
            (false, None) => end_turn(),
        })
    }

    /// Play one step. `Ok(true)` where the client cancelled the prompt.
    fn step(&mut self, index: usize, step: &Step) -> Result<bool, Failed> {
        match step {
            Step::Update(update) => self.update(update),
            Step::Say(text) => {
                let update = json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": text },
                });
                self.update(&update);
            }
            Step::Request { method, params, holds } => {
                self.next_id += 1;
                let id = json!(format!("mock-{}", self.next_id));
                let mut params = params.clone();
                if let Some(object) = params.as_object_mut() {
                    object.entry("sessionId").or_insert_with(|| json!(self.session.clone()));
                }
                self.channel.send(
                    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
                );
                // ACM-FR-UOIL: wait for the answer before the next step.
                loop {
                    let message =
                        self.next_message().ok_or(Failed(index, MismatchType::ClientClosed))?;
                    if message.get("method").is_none() && message.get("id") == Some(&id) {
                        if !holds_text(&message, holds) {
                            return Err(Failed(index, MismatchType::AnswerContent));
                        }
                        return Ok(false);
                    }
                    if message["method"] == "session/cancel" {
                        return Ok(true);
                    }
                }
            }
            Step::Expect { method, holds } => {
                // ACM-FR-ISWY: wait for the client's message.
                let message =
                    self.next_message().ok_or(Failed(index, MismatchType::ClientClosed))?;
                let matches = message["method"] == method.as_str() && holds_text(&message, holds);
                if !matches {
                    if let Some(id) = message.get("id").cloned() {
                        self.refuse(&id, -32600, "expectation mismatch");
                    }
                    return Err(Failed(index, MismatchType::UnexpectedRequest));
                }
                if let Some(id) = message.get("id").cloned() {
                    self.respond(&id, json!({}));
                }
                if method == "session/cancel" {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// ACM-FR-UOIL: after a failed step, answer every request of the client
    /// that is already here with a JSON-RPC error, so no client waits for an
    /// answer that cannot come.
    fn refuse_pending(&mut self) {
        while let Some(message) = self.channel.try_receive() {
            self.backlog.push_back(message);
        }
        while let Some(message) = self.backlog.pop_front() {
            if let (Some(id), Some(_)) = (message.get("id").cloned(), message.get("method")) {
                self.refuse(&id, SCENARIO_FAILED, "scenario failed");
            }
        }
    }
}

/// ACM-FR-PHBX: serve one ACP client until its channel closes. `Err` where a
/// step did not get what it waits for (ACM-FR-UOIL).
pub fn serve(
    scenario: &ProtocolScenario,
    channel: &mut dyn Channel,
    prompts: &AtomicUsize,
) -> Result<(), Failed> {
    let mut agent = Agent {
        scenario,
        channel,
        session: scenario.session_id.clone(),
        prompts,
        next_id: 0,
        backlog: VecDeque::new(),
    };
    while let Some(message) = agent.next_message() {
        let Some(method) = message.get("method").and_then(Value::as_str).map(str::to_string) else {
            continue;
        };
        let Some(id) = message.get("id").cloned() else {
            // A notification outside a prompt, such as a late `session/cancel`.
            continue;
        };
        match method.as_str() {
            "initialize" => {
                let result = initialize_result(agent.scenario);
                agent.respond(&id, result);
            }
            "session/new" => {
                let session = agent.session.clone();
                agent.respond(&id, json!({ "sessionId": session }));
            }
            "session/resume" | "session/load" => {
                if let Some(session) = message["params"]["sessionId"].as_str() {
                    agent.session = session.to_string();
                }
                agent.respond(&id, json!({}));
            }
            "session/close" => agent.respond(&id, json!({})),
            "session/prompt" => agent.prompt(&message)?,
            _ => agent.refuse(&id, -32601, "method not found"),
        }
    }
    Ok(())
}
