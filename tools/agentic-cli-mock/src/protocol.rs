//! The protocol modes (ACM-FR-TWVM, ACM-FR-TKDQ, ACM-FR-PHBX, ACM-FR-ISWY,
//! ACM-FR-UOIL).
//!
//! ```text
//! agentic-cli-mock --protocol <a2a|acp-stdio|acp-websocket|acp-http> --scenario <path>
//! ```
//!
//! `acp-stdio` speaks newline-delimited JSON-RPC on the mock's own stdin and
//! stdout. The server modes `a2a`, `acp-websocket` and `acp-http` listen on
//! the loopback interface (ACM-FR-TKDQ) and serve until stdin closes.

mod a2a;
mod a2a_task;
mod acp_http;
mod acp_ws;
mod body;
pub mod engine;
mod server;

use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::AtomicUsize;

use serde::Deserialize;
use serde_json::Value;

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

pub(crate) fn end_turn() -> String {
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
    /// The Agent Card of the `a2a` mode. The mock puts its own base URL in
    /// place of each `{base_url}` text.
    #[serde(default)]
    pub card: Option<Value>,
    /// The scripts of the `a2a` mode, one for each `SendStreamingMessage`
    /// in order (ACM-FR-YPFX).
    #[serde(default)]
    pub turns: Vec<a2a_task::Turn>,
    /// The bearer secret of the server modes. Where it is given, a request
    /// without `Authorization: Bearer <bearer>` gets HTTP 401.
    #[serde(default)]
    pub bearer: Option<String>,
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
    if mode == Mode::AcpStdio {
        let mut input = BufReader::new(&mut *env.stdin);
        return Some(serve_acp(&scenario, &mut input, env.stdout, env.stderr));
    }
    Some(server::serve(mode, scenario, env))
}

/// ACM-FR-PHBX: serve one ACP client on stdin and stdout until stdin ends.
/// The exit status is 0, or 65 where a step did not get what it waits for
/// (ACM-FR-UOIL).
pub fn serve_acp(
    scenario: &ProtocolScenario,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    let mut channel = engine::LineChannel { input, output };
    match engine::serve(scenario, &mut channel, &AtomicUsize::new(0)) {
        Ok(()) => 0,
        Err(engine::Failed(index, mismatch)) => {
            emit_failure(stderr, FailureRecord::protocol_mismatch(index, mismatch))
        }
    }
}

#[cfg(test)]
mod tests;
