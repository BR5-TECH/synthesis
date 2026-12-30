//! Mistral Vibe's wire protocol, transcribed from
//! `specifications/infra/MVC-mistral-vibe-cli-protocol.md` and from nothing else.
//!
//! This module is the only place that knows how Mistral Vibe is invoked and how
//! its answer is read (EAC-FR-MEEC). It names no term of another vendor.

use serde_json::{json, Map, Value};

use super::{
    call, summary_line as one_line, ActivityKind, ArgvRequest, CliAbilities, CliAgent, CliFacts,
    ExtractContext, Extracted, SessionStateDir, TextFilter, TurnUsage, VendorActivity,
};
use crate::tools::agent_exec::protocol::{read_answer, EnvelopeInvalid};

mod calls;
mod report;

pub use calls::parts;

/// IMA-FR-FHPO.
pub const FACTS: CliFacts = CliFacts {
    id: "mistral_vibe",
    display_name: "Mistral Vibe",
    executable: "vibe",
    devcontainer_feature: None,
};

/// The adapter of Mistral Vibe (EAC-FR-MEEC).
pub static MISTRAL_VIBE: &dyn CliAgent = &MistralVibe;

pub struct MistralVibe;

/// MVC-FR-UFRT: the variable that carries the API key.
pub const API_KEY_ENV: &str = "MISTRAL_API_KEY";
/// MVC-FR-WTTI: the variable of the session-state directory, and its place.
pub const SESSION_STATE_ENV: &str = "VIBE_HOME";
pub const SESSION_STATE_TARGET: &str = "/home/agent/.vibe";

/// MVC-FR-KVLG: the folder of the reports below the session-state directory, and
/// the file that the CLI writes in the folder of one launch.
const REPORTS_DIRNAME: &str = "synthesis-reports";
const REPORT_FILE: &str = "export.json";

/// MVC-FR-RBQJ: no telemetry, no update check, no connector of the author's Mistral
/// account, and no model call for a title that nobody reads.
const FIXED_ENVIRONMENT: [(&str, &str); 4] = [
    ("VIBE_ENABLE_TELEMETRY", "false"),
    ("VIBE_ENABLE_UPDATE_CHECKS", "false"),
    ("VIBE_ENABLE_CONNECTORS", "false"),
    ("VIBE_SESSION_LOGGING__GENERATE_TITLES", "false"),
];

/// MVC-FR-WASU.
const MODELS_ENV: &str = "VIBE_MODELS";
/// MVC-FR-SNIN.
const MCP_SERVERS_ENV: &str = "VIBE_MCP_SERVERS";
/// MVC-FR-SNIN: what the CLI tells the model when a tool search finds the server.
const SERVER_PURPOSE: &str =
    "Tools of Synthesis, the application that runs this turn: milestones, \
messages and questions to the author, decisions, and pull requests.";

/// MVC-FR-MZOK: the served tools are in no list that the model gets, so the turn says
/// that they are there and how to call them.
const SERVED_TOOLS_TEXT: &str = "\
## How to call the tools of Synthesis

The tools of the `synthesis` server are in your tool set, although the list of your direct tools \
does not show them. Call each one from `run_typescript`, as `tools.mcp_synthesis.<name>`. For \
example:

async function main() { return await tools.mcp_synthesis.read_milestones({}); }

`search_tool_functions` with the mode `details` and the function `mcp_synthesis.<name>` gives the \
arguments of a tool. Report your milestones with `update_milestones`, not with your own `todo` \
tool. The author sees only the first one.";

/// MVC-FR-IDBL: the CLI cancels a tool call after this time, and no setting changes it.
const LONGEST_SERVED_CALL_MS: u64 = 60_000;

/// MVC-FR-WASU: the models that `--model` takes, with their labels.
pub const MODELS: &[(&str, &str)] =
    &[("mistral-large-4-0", "Mistral Large 4"), ("mistral-5-flash", "Mistral 5 Flash")];

/// MVC-FR-EPOU: the thinking levels, with their labels.
pub const EFFORT_LEVELS: &[(&str, &str)] =
    &[("low", "Low"), ("medium", "Medium"), ("high", "High"), ("max", "Max")];

impl CliAgent for MistralVibe {
    fn facts(&self) -> &'static CliFacts {
        &FACTS
    }

    fn abilities(&self) -> CliAbilities {
        CliAbilities {
            resume: true,
            served_tools: true,
            // MVC-FR-ZGCL: the CLI takes a hook from a file alone.
            milestone_reminder: false,
            // MVC-FR-NARI.
            assigns_session: true,
        }
    }

    /// MVC-FR-DGXC.
    fn fresh_argv(&self, request: &ArgvRequest<'_>) -> Vec<String> {
        let mut args = argv(request, "--session-id", request.assigned_session_id);
        // MVC-FR-OQSV / MVC-FR-YDOA.
        for (flag, value) in [("--model", request.model_id), ("--thinking", request.effort_id)] {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                args.extend([flag.to_string(), value.to_string()]);
            }
        }
        args
    }

    /// MVC-FR-FDGQ: the session keeps its model and its level, and the CLI
    /// refuses both options here.
    fn resume_argv(&self, request: &ArgvRequest<'_>, session: &str) -> Vec<String> {
        argv(request, "--resume", session)
    }

    fn effort_supported(&self, effort_id: &str) -> bool {
        EFFORT_LEVELS.iter().any(|(id, _)| *id == effort_id)
    }

    /// MVC-FR-RBQJ / MVC-FR-WASU.
    fn extra_environment(&self, _env_names: &[String]) -> Vec<(String, String)> {
        FIXED_ENVIRONMENT
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .chain([(MODELS_ENV.to_string(), models_document())])
            .collect()
    }

    /// MVC-FR-SNIN.
    fn request_environment(&self, request: &ArgvRequest<'_>) -> Vec<(String, String)> {
        request
            .served_tools_url
            .map(|url| (MCP_SERVERS_ENV.to_string(), served_tools_document(url, request)))
            .into_iter()
            .collect()
    }

    /// MVC-FR-KVLG.
    fn report_file(&self, request: &ArgvRequest<'_>) -> Option<String> {
        Some(format!("{REPORTS_DIRNAME}/{}/{REPORT_FILE}", request.assigned_session_id))
    }

    /// MVC-FR-IDBL.
    fn longest_served_call(&self) -> Option<u64> {
        Some(LONGEST_SERVED_CALL_MS)
    }

    /// MVC-FR-MZOK.
    fn served_tools_text(&self) -> Option<&'static str> {
        Some(SERVED_TOOLS_TEXT)
    }

    fn session_state(&self, _credential_is_mount: bool) -> Option<SessionStateDir> {
        Some(SessionStateDir { env: SESSION_STATE_ENV, target: SESSION_STATE_TARGET })
    }

    fn read_answer(&self, output: &ExtractContext<'_>) -> Result<Extracted, EnvelopeInvalid> {
        extract(output)
    }

    fn activity_filtered(&self, line: &str, filter: TextFilter<'_>) -> VendorActivity {
        activity_filtered(line, filter)
    }

    fn call_parts(&self, line: &str, mask: TextFilter<'_>) -> Option<Vec<call::ActivityPart>> {
        parts(line, mask)
    }

    fn reported_session(&self, stdout: &str) -> Option<String> {
        entries(stdout).find_map(|entry| session_of(&entry))
    }

    /// MVC-FR-VPPY: the stream holds no failure message.
    fn reported_failure(
        &self,
        _stdout: &str,
        stderr: &str,
        report: Option<&str>,
    ) -> Option<String> {
        match report {
            Some(report) => report::failure(report),
            None => stderr
                .lines()
                .rev()
                .find_map(|line| line.strip_prefix("Error: "))
                .map(str::to_string),
        }
    }

    /// MVC-FR-PKER: the stream holds no usage.
    fn reported_usage(&self, _stdout: &str, report: Option<&str>) -> Option<TurnUsage> {
        report::usage(report?)
    }
}

// ---------------------------------------------------------------------------
// The invocation
// ---------------------------------------------------------------------------

/// The elements that both vectors have, in the order of the contract surface.
fn argv(request: &ArgvRequest<'_>, session_flag: &str, session: &str) -> Vec<String> {
    let report_dir =
        format!("{SESSION_STATE_TARGET}/{REPORTS_DIRNAME}/{}", request.assigned_session_id);
    [
        // MVC-FR-XOTW: no value, so the prompt comes from stdin.
        "-p",
        // MVC-FR-HRTX.
        "--output",
        "streaming",
        // MVC-FR-LOQX.
        "--auto-approve",
        // MVC-FR-ABEA.
        "--trust",
        session_flag,
        session,
        // MVC-FR-KVLG.
        "--output-dir",
        &report_dir,
    ]
    .map(str::to_string)
    .to_vec()
}

/// MVC-FR-WASU: each model by its own name.
fn models_document() -> String {
    let models: Vec<Value> = MODELS
        .iter()
        .map(|(id, _)| json!({ "name": id, "provider": "mistral", "alias": id }))
        .collect();
    Value::Array(models).to_string()
}

/// MVC-FR-SNIN: the served tools, with the name of the token variable and never the
/// token.
fn served_tools_document(url: &str, request: &ArgvRequest<'_>) -> String {
    // MVC-FR-EIOZ: the CLI keeps the tool list of a URL for hours, and two turns of a
    // project can have different tools.
    let url = match request.served_tools_digest {
        Some(digest) => format!("{url}?tools={digest}"),
        None => url.to_string(),
    };
    let mut server = json!({
        "name": "synthesis",
        "transport": "http",
        "url": url,
        "api_key_env": crate::agent_mcp::TOKEN_ENV,
        "api_key_header": "Authorization",
        "api_key_format": "Bearer {token}",
        "prompt": SERVER_PURPOSE,
    });
    if let Some(timeout_ms) = request.served_tool_timeout_ms {
        server["tool_timeout_sec"] = json!(timeout_ms.div_ceil(1000));
    }
    Value::Array(vec![server]).to_string()
}

// ---------------------------------------------------------------------------
// The answer
// ---------------------------------------------------------------------------

const TYPE_MESSAGE: &str = "message";
const TYPE_REASONING: &str = "reasoning";
const TYPE_EFFECT: &str = "effect";
const TYPE_NOTICE: &str = "notice";
const TYPE_CHECKPOINT: &str = "checkpoint";
const TYPE_CALLBACK: &str = "callback";
const TYPE_AGENT_RESULT: &str = "agent_result";

fn text_at<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str).filter(|text| !text.is_empty())
}

/// MVC-FR-UFGL: each line that is a JSON object.
fn entries(stdout: &str) -> impl Iterator<Item = Map<String, Value>> + '_ {
    stdout.lines().filter_map(|line| serde_json::from_str(line.trim()).ok())
}

/// MVC-FR-CKFB.
fn session_of(entry: &Map<String, Value>) -> Option<String> {
    text_at(entry, "sessionId").map(str::to_string)
}

/// The text of a message that the agent wrote and that the CLI kept (MVC-FR-UKQP).
fn agent_message(entry: &Map<String, Value>) -> Option<String> {
    let discarded = entry.get("outcome").and_then(|outcome| outcome.get("type"))
        == Some(&Value::from("discarded"));
    if text_at(entry, "type") != Some(TYPE_MESSAGE)
        || text_at(entry, "role") != Some("assistant")
        || discarded
    {
        return None;
    }
    let texts: Vec<&str> = entry
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect();
    Some(texts.join("\n\n"))
}

fn extract(context: &ExtractContext<'_>) -> Result<Extracted, EnvelopeInvalid> {
    let mut session_id: Option<String> = None;
    let mut answer: Option<String> = None;
    for entry in entries(context.stdout) {
        let session = session_of(&entry);
        if session_id.is_none() {
            session_id = session.clone();
        }
        // MVC-FR-JSBD: an entry of another session is not the answer of this one.
        if session == session_id {
            // An empty message says nothing, so it does not hide the answer.
            answer = agent_message(&entry).filter(|text| !text.trim().is_empty()).or(answer);
        }
    }
    // MVC-FR-IWES, EAC-FR-PWXD.
    let envelope = read_answer(&answer.ok_or(EnvelopeInvalid::NotFound)?, None)?;
    // MVC-FR-NARI: the session is the one that the executor assigned.
    if let (Some(assigned), Some(reported)) = (context.assigned_session_id, session_id.as_deref()) {
        if assigned != reported {
            return Err(EnvelopeInvalid::SessionMismatch);
        }
    }
    Ok(Extracted { envelope, session_id })
}

// ---------------------------------------------------------------------------
// The activity (MVC-FR-BFCD)
// ---------------------------------------------------------------------------

fn activity_filtered(line: &str, filter: TextFilter<'_>) -> VendorActivity {
    let read = |kind, summary: String| VendorActivity { kind, summary };
    let unread = || read(ActivityKind::Unrecognized, one_line(line));
    let Ok(Value::Object(entry)) = serde_json::from_str::<Value>(line.trim()) else {
        return unread();
    };
    let text = |key: &str| text_at(&entry, key).map(one_line).unwrap_or_default();
    match text_at(&entry, "type") {
        Some(TYPE_MESSAGE) => match (agent_message(&entry), text_at(&entry, "role")) {
            (Some(message), _) => read(ActivityKind::Message, one_line(&filter(&message))),
            // The prompt is the task document, which is shown already.
            (None, Some("user")) => read(ActivityKind::Started, "turn started".to_string()),
            _ => read(ActivityKind::Diagnostic, "message discarded".to_string()),
        },
        Some(TYPE_REASONING) => read(ActivityKind::Reasoning, text("text")),
        Some(TYPE_EFFECT) => calls::activity(&entry),
        Some(TYPE_NOTICE) => {
            let error = text_at(&entry, "level") == Some("error");
            let kind = if error { ActivityKind::Error } else { ActivityKind::Diagnostic };
            read(kind, text("message"))
        }
        Some(TYPE_CHECKPOINT) => {
            read(ActivityKind::Diagnostic, format!("{} {}", text("kind"), text("message")))
        }
        Some(TYPE_CALLBACK) => read(ActivityKind::Diagnostic, text("title")),
        Some(TYPE_AGENT_RESULT) => {
            let ended = format!("{} · {} {}", text("agentPath"), text("outcome"), text("message"));
            read(ActivityKind::ToolResult, ended.trim_end().to_string())
        }
        _ => unread(),
    }
}
