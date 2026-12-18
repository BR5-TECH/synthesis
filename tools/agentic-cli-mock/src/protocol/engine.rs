//! The ACP scenario engine (ACM-FR-PHBX, ACM-FR-ISWY, ACM-FR-UOIL).
//!
//! The engine plays a protocol scenario on one message channel. The channel
//! is a line stream for `acp-stdio`, and a bridge to a WebSocket connection or
//! to a streamable HTTP connection for the server modes. The engine is the
//! same for all three.

use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};

use super::{end_turn, ProtocolScenario, Step};
use crate::diagnostics::MismatchType;

/// One channel of JSON-RPC messages between the client and the mock agent.
pub trait Channel {
    /// The next message of the client. `None` when the client closed.
    fn receive(&mut self) -> Option<Value>;
    /// Send one message to the client.
    fn send(&mut self, message: Value);
}

/// Newline-delimited JSON-RPC on a reader and a writer (`acp-stdio`).
pub struct LineChannel<'a> {
    pub input: &'a mut dyn BufRead,
    pub output: &'a mut dyn Write,
}

impl Channel for LineChannel<'_> {
    fn receive(&mut self) -> Option<Value> {
        loop {
            let mut line = String::new();
            match self.input.read_line(&mut line) {
                Ok(0) | Err(_) => return None,
                Ok(_) => {}
            }
            if let Ok(message) = serde_json::from_str::<Value>(line.trim()) {
                return Some(message);
            }
        }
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

    fn send(&mut self, message: Value) {
        (self.output)(message);
    }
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

    /// ACM-FR-PHBX: play the next prompt's steps, then return its stop
    /// reason. A `session/cancel` ends the steps and the prompt returns
    /// `cancelled`.
    fn prompt(&mut self, id: &Value) -> Result<(), Failed> {
        let script = self.scenario.prompts.get(self.prompts.fetch_add(1, Ordering::SeqCst));
        let mut cancelled = false;
        if let Some(script) = script {
            for (index, step) in script.steps.iter().enumerate() {
                if self.step(index, step)? {
                    cancelled = true;
                    break;
                }
            }
        }
        let reason = match (cancelled, script) {
            (true, _) => "cancelled".to_string(),
            (false, Some(script)) => script.stop_reason.clone(),
            (false, None) => end_turn(),
        };
        self.respond(id, json!({ "stopReason": reason }));
        Ok(())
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
                        self.channel.receive().ok_or(Failed(index, MismatchType::ClientClosed))?;
                    if message.get("method").is_none() && message.get("id") == Some(&id) {
                        if holds.as_ref().is_some_and(|h| !message.to_string().contains(h.as_str()))
                        {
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
                    self.channel.receive().ok_or(Failed(index, MismatchType::ClientClosed))?;
                let matches = message["method"] == method.as_str()
                    && holds.as_ref().is_none_or(|h| message.to_string().contains(h.as_str()));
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
}

/// ACM-FR-PHBX: serve one ACP client until its channel closes. `Err` where a
/// step did not get what it waits for (ACM-FR-UOIL).
pub fn serve(
    scenario: &ProtocolScenario,
    channel: &mut dyn Channel,
    prompts: &AtomicUsize,
) -> Result<(), Failed> {
    let mut agent =
        Agent { scenario, channel, session: scenario.session_id.clone(), prompts, next_id: 0 };
    while let Some(message) = agent.channel.receive() {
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
            "session/prompt" => agent.prompt(&id)?,
            _ => agent.refuse(&id, -32601, "method not found"),
        }
    }
    Ok(())
}
