//! The protocol modes (ACM-FR-TWVM, ACM-FR-TKDQ, ACM-FR-PHBX, ACM-FR-ISWY,
//! ACM-FR-UOIL).
//!
//! ```text
//! agentic-cli-mock --protocol <a2a|acp-stdio|acp-websocket|acp-http> --scenario <path>
//! ```
//!
//! `acp-stdio` speaks newline-delimited JSON-RPC on the mock's own stdin and
//! stdout. The server modes are refused with `mode_unsupported` in this build.

use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Write};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::diagnostics::{FailureRecord, MismatchType};
use crate::{emit_failure, Environment};

const PROTOCOL: &str = "--protocol";
const SCENARIO: &str = "--scenario";
const TOOL: &str = "--tool";

/// ACM-FR-TWVM: the protocol modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    A2a,
    AcpStdio,
    AcpWebsocket,
    AcpHttp,
}

impl Mode {
    fn parse(text: &OsStr) -> Option<Mode> {
        match text.to_str()? {
            "a2a" => Some(Mode::A2a),
            "acp-stdio" => Some(Mode::AcpStdio),
            "acp-websocket" => Some(Mode::AcpWebsocket),
            "acp-http" => Some(Mode::AcpHttp),
            _ => None,
        }
    }
}

/// The capabilities the mock agent declares in its `initialize` answer.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentCapabilities {
    #[serde(default)]
    pub load_session: bool,
    #[serde(default)]
    pub resume: bool,
    #[serde(default)]
    pub close: bool,
    /// The protocol version the mock answers with. 1 where absent.
    #[serde(default)]
    pub protocol_version: Option<u64>,
}

/// ACM-FR-PHBX / ACM-FR-ISWY: one step of a prompt.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Step {
    /// A `session/update` notification with this `update` object.
    Update(Value),
    /// An `agent_message_chunk` update with this text.
    Say(String),
    /// A request to the client. The step waits for the answer, which must
    /// hold `holds` where it is given (ACM-FR-UOIL).
    Request {
        method: String,
        #[serde(default)]
        params: Value,
        #[serde(default)]
        holds: Option<String>,
    },
    /// Wait for a message of the client with `method` that holds `holds`
    /// (ACM-FR-ISWY).
    Expect {
        method: String,
        #[serde(default)]
        holds: Option<String>,
    },
}

/// The script of one `session/prompt`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromptScript {
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default = "end_turn")]
    pub stop_reason: String,
}

fn end_turn() -> String {
    "end_turn".to_string()
}

fn default_session() -> String {
    "mock-session".to_string()
}

/// The protocol scenario document.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProtocolScenario {
    pub version: u32,
    #[serde(default)]
    pub agent: AgentCapabilities,
    #[serde(default = "default_session")]
    pub session_id: String,
    /// The scripts of the prompts, in order. A prompt past the last one
    /// returns `end_turn` at once.
    #[serde(default)]
    pub prompts: Vec<PromptScript>,
    /// The Agent Card of the `a2a` mode.
    #[serde(default)]
    pub card: Option<Value>,
}

/// Parse a protocol scenario. The error is the configuration category.
pub fn parse_scenario(text: &str) -> Result<ProtocolScenario, MismatchType> {
    let value: Value = serde_json::from_str(text).map_err(|_| MismatchType::MalformedJson)?;
    let scenario: ProtocolScenario = serde_json::from_value(value).map_err(|error| {
        if error.to_string().contains("unknown field") {
            MismatchType::UnknownField
        } else {
            MismatchType::BadType
        }
    })?;
    if scenario.version != 1 {
        return Err(MismatchType::BadVersion);
    }
    Ok(scenario)
}

/// ACM-FR-TWVM: run a protocol mode where the invocation names `--protocol`.
/// `None` where it does not, so the CLI mode runs.
pub fn run(argv: &[OsString], env: &mut Environment<'_>) -> Option<u8> {
    // A `--protocol` after the `--` terminator is a tool argument.
    if !argv.iter().take_while(|a| *a != "--").any(|a| a == PROTOCOL) {
        return None;
    }
    let mut config = |mismatch| {
        Some(emit_failure(env.stderr, FailureRecord::configuration_error(None, mismatch)))
    };
    let mut mode = None;
    let mut scenario = None;
    let mut index = 0;
    while index < argv.len() {
        let argument = argv[index].as_os_str();
        let value = argv.get(index + 1);
        if argument == TOOL {
            return config(MismatchType::BothModeOptions);
        }
        let slot = if argument == PROTOCOL {
            &mut mode
        } else if argument == SCENARIO {
            &mut scenario
        } else {
            return config(MismatchType::UnknownOption);
        };
        match value {
            Some(value) if slot.is_none() => *slot = Some(value.clone()),
            _ => return config(MismatchType::UnknownOption),
        }
        index += 2;
    }
    let Some(mode) = mode.as_deref().and_then(Mode::parse) else {
        return config(MismatchType::UnknownProtocol);
    };
    let Some(path) = scenario else {
        return config(MismatchType::MissingScenarioOption);
    };
    // ACM-FR-06: the scenario is the one file the mock opens, read-only.
    let Ok(text) = std::fs::read_to_string(path) else {
        return config(MismatchType::Unreadable);
    };
    let scenario = match parse_scenario(&text) {
        Ok(scenario) => scenario,
        Err(mismatch) => return config(mismatch),
    };
    if mode != Mode::AcpStdio {
        return config(MismatchType::ModeUnsupported);
    }
    let mut input = BufReader::new(&mut *env.stdin);
    Some(serve_acp(&scenario, &mut input, env.stdout, env.stderr))
}

/// One ACP agent on a line channel (ACM-FR-PHBX).
struct Agent<'a> {
    scenario: &'a ProtocolScenario,
    input: &'a mut dyn BufRead,
    output: &'a mut dyn Write,
    session: String,
    prompt: usize,
    next_id: u64,
}

/// A step that did not get what it waits for.
struct Failed(usize, MismatchType);

impl Agent<'_> {
    /// The next message of the client. `None` at the end of stdin.
    fn read(&mut self) -> Option<Value> {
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

    fn write(&mut self, message: Value) {
        let mut line = message.to_string();
        line.push('\n');
        let _ = self.output.write_all(line.as_bytes());
        let _ = self.output.flush();
    }

    fn respond(&mut self, id: &Value, result: Value) {
        self.write(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    fn refuse(&mut self, id: &Value, code: i64, message: &str) {
        self.write(
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
        );
    }

    fn update(&mut self, update: &Value) {
        let session = self.session.clone();
        self.write(json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": { "sessionId": session, "update": update },
        }));
    }

    fn initialize(&mut self, id: &Value) {
        let agent = &self.scenario.agent;
        let mut sessions = serde_json::Map::new();
        if agent.resume {
            sessions.insert("resume".into(), json!({}));
        }
        if agent.close {
            sessions.insert("close".into(), json!({}));
        }
        let result = json!({
            "protocolVersion": agent.protocol_version.unwrap_or(1),
            "agentCapabilities": {
                "loadSession": agent.load_session,
                "sessionCapabilities": sessions,
            },
            "agentInfo": { "name": "agentic-cli-mock", "version": env!("CARGO_PKG_VERSION") },
            "authMethods": [],
        });
        self.respond(id, result);
    }

    /// ACM-FR-PHBX: play the next prompt's steps, then return its stop
    /// reason. A `session/cancel` ends the steps and the prompt returns
    /// `cancelled`.
    fn prompt(&mut self, id: &Value) -> Result<(), Failed> {
        let script = self.scenario.prompts.get(self.prompt);
        self.prompt += 1;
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
                self.write(
                    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
                );
                // ACM-FR-UOIL: wait for the answer before the next step.
                loop {
                    let message = self.read().ok_or(Failed(index, MismatchType::ClientClosed))?;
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
                let message = self.read().ok_or(Failed(index, MismatchType::ClientClosed))?;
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

/// ACM-FR-PHBX: serve one ACP client until its stdin ends. The exit status is
/// 0, or 65 where a step did not get what it waits for (ACM-FR-UOIL).
pub fn serve_acp(
    scenario: &ProtocolScenario,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    let mut agent = Agent {
        scenario,
        input,
        output,
        session: scenario.session_id.clone(),
        prompt: 0,
        next_id: 0,
    };
    while let Some(message) = agent.read() {
        let Some(method) = message.get("method").and_then(Value::as_str).map(str::to_string) else {
            continue;
        };
        let Some(id) = message.get("id").cloned() else {
            // A notification outside a prompt, such as a late `session/cancel`.
            continue;
        };
        match method.as_str() {
            "initialize" => agent.initialize(&id),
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
            "session/prompt" => {
                if let Err(Failed(index, mismatch)) = agent.prompt(&id) {
                    return emit_failure(stderr, FailureRecord::protocol_mismatch(index, mismatch));
                }
            }
            _ => agent.refuse(&id, -32601, "method not found"),
        }
    }
    0
}

#[cfg(test)]
mod tests;
