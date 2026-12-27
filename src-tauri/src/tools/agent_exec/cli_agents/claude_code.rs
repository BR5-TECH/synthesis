//! Claude Code's wire protocol, transcribed from
//! `specifications/infra/CCP-claude-code-cli-protocol.md` and from nothing else.
//!
//! This module is the only place in the tree that knows how Claude Code is
//! invoked or how its answer is read. It names no flag, output format,
//! credential, or session term belonging to any other vendor, and it reads
//! nothing from the sibling module that transcribes one — which is what makes an
//! upgrade to either protocol a change to one file (EAC-FR-11, EAC-FR-12).

use std::borrow::Cow;

use serde_json::{Map, Value};

use super::{
    call, summary_line as one_line, ActivityKind, ArgvRequest, CliAbilities, CliAgent, CliFacts,
    ExtractContext, Extracted, FinalEvent, LaunchFile, SessionStateDir, TextFilter, TurnUsage,
    VendorActivity,
};
use crate::tools::agent_exec::protocol::{decode_envelope, EnvelopeInvalid, ResultContract};

mod calls;
mod usage;

pub use calls::parts;
pub use usage::reported_usage;

/// DVC-FR-SEXK: the Feature that installs this CLI in a dev container.
pub const DEVCONTAINER_FEATURE: &str = "ghcr.io/anthropics/devcontainer-features/claude-code";

/// IMA-FR-FHPO.
pub const FACTS: CliFacts = CliFacts {
    id: "claude_code",
    display_name: "Claude Code",
    executable: "claude",
    devcontainer_feature: Some(DEVCONTAINER_FEATURE),
};

/// The adapter of Claude Code (EAC-FR-11).
pub static CLAUDE_CODE: &dyn CliAgent = &ClaudeCode;

pub struct ClaudeCode;

impl CliAgent for ClaudeCode {
    fn facts(&self) -> &'static CliFacts {
        &FACTS
    }

    fn abilities(&self) -> CliAbilities {
        CliAbilities {
            resume: true,
            served_tools: true,
            // CCP-FR-WZJS: a `PostToolUse` hook through `--settings`.
            milestone_reminder: true,
            // CCP-FR-16: assigned before the run, asserted back afterwards.
            assigns_session: true,
        }
    }

    fn fresh_argv(&self, request: &ArgvRequest<'_>) -> Vec<String> {
        with_attachments(
            fresh_argv(
                request.model_id,
                request.effort_id,
                request.assigned_session_id,
                request.result_contract,
            ),
            request,
        )
    }

    fn resume_argv(&self, request: &ArgvRequest<'_>, session: &str) -> Vec<String> {
        with_attachments(
            resume_argv(request.model_id, request.effort_id, session, request.result_contract),
            request,
        )
    }

    /// CCP-FR-07: the schema rides on the vector. EAC-FR-AXJP: the reminder
    /// script is the one file.
    fn launch_files(&self) -> Vec<LaunchFile> {
        launch_files()
    }

    fn effort_supported(&self, effort_id: &str) -> bool {
        effort_supported(effort_id)
    }

    /// EAC-FR-WQNH: both Bash timeouts, except a variable that the launch
    /// environment names: the author's value then stands.
    fn extra_environment(&self, env_names: &[String]) -> Vec<(String, String)> {
        BASH_TIMEOUT_ENVS
            .iter()
            .filter(|name| !env_names.iter().any(|named| named == *name))
            .map(|name| (name.to_string(), BASH_TIMEOUT_MS.to_string()))
            .collect()
    }

    fn session_state(&self, _credential_is_mount: bool) -> Option<SessionStateDir> {
        Some(SessionStateDir { env: SESSION_STATE_ENV, target: SESSION_STATE_TARGET })
    }

    /// CCP-FR-RGVA: the `result` line.
    fn final_event(&self) -> Option<FinalEvent> {
        Some(is_final_event)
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
        reported_session(stdout)
    }

    fn reported_failure(
        &self,
        stdout: &str,
        _stderr: &str,
        _report: Option<&str>,
    ) -> Option<String> {
        reported_failure(stdout)
    }

    fn reported_usage(&self, stdout: &str, _report: Option<&str>) -> Option<TurnUsage> {
        reported_usage(stdout)
    }
}

/// CCP-FR-GIKN / CCP-FR-WZJS: the MCP attachment and the reminder stand at the
/// end of the vector, in that order.
fn with_attachments(mut args: Vec<String>, request: &ArgvRequest<'_>) -> Vec<String> {
    if let Some(url) = request.served_tools_url {
        args.extend(served_tools_args_with(url, request.served_tool_timeout_ms));
    }
    if request.milestone_reminder {
        args.extend(milestone_reminder_args());
    }
    args
}

/// The environment variable Claude Code reads its OAuth token from (EAC-FR-15).
pub const TOKEN_ENV: &str = "CLAUDE_CODE_OAUTH_TOKEN";
/// EAC-FR-WQNH: the two Bash timeouts of the Claude Code CLI.
pub const BASH_TIMEOUT_ENVS: [&str; 2] = ["BASH_DEFAULT_TIMEOUT_MS", "BASH_MAX_TIMEOUT_MS"];
/// EAC-FR-WQNH: the value of each of [`BASH_TIMEOUT_ENVS`], 15 minutes.
pub const BASH_TIMEOUT_MS: &str = "900000";

/// The specification this module transcribes.
pub const SPEC: &str = "specifications/infra/CCP-claude-code-cli-protocol.md";

/// CCP-FR-19: session state lives on a mount addressed by this variable. The
/// CLI writes transcripts beneath `<config-dir>/projects/`, so without it every
/// session dies with the container that created it (CCP-FR-18).
pub const SESSION_STATE_ENV: &str = "CLAUDE_CONFIG_DIR";

/// Where that mount is attached inside the container. Under the image's own
/// non-root home rather than at an invented path, so the CLI's defaults and this
/// mount describe the same place.
pub const SESSION_STATE_TARGET: &str = "/home/agent/.claude";

/// CCP-FR-05: the efforts the pinned CLI's `--effort` accepts. An identifier
/// outside this set is refused rather than passed through, because the CLI would
/// reject it after the container had already been created.
pub const EFFORT_LEVELS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

/// CCP-FR-07 / CCP-FR-08: the executor's `AgentResponseEnvelope` schema, which
/// `--json-schema` carries. It is the executor's document rather than this
/// vendor's, so it lives with the envelope rules it states.
pub use crate::tools::agent_exec::protocol::ENVELOPE_SCHEMA;

/// CCP-FR-28: the `result` position of [`ENVELOPE_SCHEMA`], as the schema states
/// it where a task names no result contract.
///
/// `concat!` takes literals alone, so the position is spelled inside the schema
/// and named again here. The two are held together by a test asserting this text
/// occurs in the envelope schema exactly once — which is what makes the
/// replacement below a placement rather than a search.
const RESULT_FREE_FORM: &str = r#""result":{"type":["object","null"]},"#;

/// CCP-FR-07 / CCP-FR-28: the schema this turn's `--json-schema` carries.
///
/// The envelope schema where the task names no result contract, and the same
/// schema with that contract's document at the `result` position where it names
/// one. Both halves are fixed text compiled into the binary: nothing here is
/// derived from the task, composed from its `input`, or varied by anything but
/// the identifier (CCP-FR-08).
pub fn schema_argument(result_contract: Option<ResultContract>) -> Cow<'static, str> {
    match result_contract {
        None => Cow::Borrowed(ENVELOPE_SCHEMA),
        // The null the position already admits stays admitted. It is the
        // envelope's own rule rather than the contract's — an outcome other
        // than `success` carries no result (EAC-FR-18) — and a schema that
        // dropped it would refuse a correctly reported failure inside the run,
        // leaving the agent no shape to move to but an invented verdict.
        Some(contract) => Cow::Owned(ENVELOPE_SCHEMA.replacen(
            RESULT_FREE_FORM,
            &format!(r#""result":{{"oneOf":[{{"type":"null"}},{}]}},"#, contract.schema_text()),
            1,
        )),
    }
}

// ---------------------------------------------------------------------------
// The argument vector (CCP-FR-02)
// ---------------------------------------------------------------------------

/// Everything before the session argument, which is the only part a fresh turn
/// and a resumed one share.
fn leading(
    model_id: Option<&str>,
    effort_id: Option<&str>,
    result_contract: Option<ResultContract>,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        // CCP-FR-03: non-interactive, and machine-readable events rather than
        // prose.
        "-p".into(),
        // CCP-FR-25: one JSON event per line, written as the turn happens. The
        // single-document format answers only at exit, so a turn that takes a
        // quarter of an hour says nothing for a quarter of an hour and a turn
        // that never returns says nothing at all — and what the agent is doing
        // in that time is the whole of what a reader wants (EAC-FR-32). The
        // final event of the stream is the same result document the single
        // format would have printed, so nothing is given up for it.
        "--output-format".into(),
        "stream-json".into(),
        // CCP-FR-26: the CLI refuses `--print` with `--output-format
        // stream-json` unless this is present — verified against the pinned
        // version, which answers `When using --print,
        // --output-format=stream-json requires --verbose` and exits without
        // running. It is a precondition of the format rather than a request for
        // more output.
        "--verbose".into(),
        // CCP-FR-07: the CLI validates the final response against this and
        // re-prompts the agent on a mismatch, so a malformed envelope is
        // corrected inside the run rather than surfacing as a parse failure
        // outside it.
        "--json-schema".into(),
        schema_argument(result_contract).into_owned(),
        // CCP-FR-04: the container is already the isolation boundary. A weaker
        // mode leaves arbitrary shell commands needing an allow rule, which a
        // turn that has to build or test cannot complete under.
        "--permission-mode".into(),
        "bypassPermissions".into(),
    ];

    if let Some(model) = model_id.filter(|m| !m.is_empty()) {
        args.push("--model".into());
        args.push(model.to_string());
    }
    // CCP-FR-05: this CLI *does* have a reasoning-effort argument, so a resolved
    // effort reaches the command line instead of being discarded.
    if let Some(effort) = effort_id.filter(|e| !e.is_empty()) {
        args.push("--effort".into());
        args.push(effort.to_string());
    }
    args
}

/// CCP-FR-16: a fresh turn carries the identifier the executor generated, so the
/// session's identity is known before the CLI runs rather than recovered from
/// its output afterwards.
pub fn fresh_argv(
    model_id: Option<&str>,
    effort_id: Option<&str>,
    session_id: &str,
    result_contract: Option<ResultContract>,
) -> Vec<String> {
    let mut args = leading(model_id, effort_id, result_contract);
    args.push("--session-id".into());
    args.push(session_id.to_string());
    args
}

/// CCP-FR-17: a resumed turn carries `--resume` and no `--session-id`.
pub fn resume_argv(
    model_id: Option<&str>,
    effort_id: Option<&str>,
    resume_session_id: &str,
    result_contract: Option<ResultContract>,
) -> Vec<String> {
    let mut args = leading(model_id, effort_id, result_contract);
    args.push("--resume".into());
    args.push(resume_session_id.to_string());
    args
}

/// CCP-FR-WZJS / EAC-FR-WBIF: `--settings` with one `PostToolUse` hook for every
/// tool, whose command runs the reminder script (EAC-FR-AXJP).
pub fn milestone_reminder_args() -> Vec<String> {
    let settings = serde_json::json!({
        "hooks": {
            "PostToolUse": [{
                "matcher": "*",
                "hooks": [{
                    "type": "command",
                    "command": super::super::milestone::reminder_command("PostToolUse"),
                }],
            }]
        }
    })
    .to_string();
    vec!["--settings".into(), settings]
}

/// CCP-FR-GIKN: `--mcp-config` naming the served tools at `url`. The token
/// stands as `${SYNTHESIS_MCP_TOKEN}`, which the CLI expands from its own
/// environment, so the vector carries no secret (AME-FR-TPCE).
pub fn served_tools_args(url: &str) -> Vec<String> {
    served_tools_args_with(url, None)
}

/// CCP-FR-GIKN / CCP-FR-XWPN: the same, with the per-server tool timeout of
/// a launch that attaches the author tools.
pub fn served_tools_args_with(url: &str, timeout_ms: Option<u64>) -> Vec<String> {
    let mut server = serde_json::json!({
        "type": "http",
        "url": url,
        "headers": {
            "Authorization": format!("Bearer ${{{}}}", crate::agent_mcp::TOKEN_ENV),
        },
    });
    if let (Some(timeout_ms), Some(object)) = (timeout_ms, server.as_object_mut()) {
        object.insert("timeout".into(), serde_json::Value::from(timeout_ms));
    }
    let config = serde_json::json!({
        "mcpServers": { crate::agent_mcp::SERVER_NAME: server }
    })
    .to_string();
    vec!["--mcp-config".into(), config]
}

/// EAC-FR-BOXF / EAC-FR-AXJP: the one launch file, the reminder script.
pub fn launch_files() -> Vec<LaunchFile> {
    vec![super::super::milestone::reminder_launch_file()]
}

/// CCP-FR-05: an effort the pinned CLI would reject, refused before launch.
pub fn effort_supported(effort_id: &str) -> bool {
    EFFORT_LEVELS.contains(&effort_id)
}

// ---------------------------------------------------------------------------
// Extraction (CCP-FR-09 through CCP-FR-13)
// ---------------------------------------------------------------------------

/// The result document's own field names, read and no others.
const KEY_TYPE: &str = "type";
const EVENT_RESULT: &str = "result";
const KEY_SUBTYPE: &str = "subtype";
const KEY_IS_ERROR: &str = "is_error";
const KEY_SESSION_ID: &str = "session_id";
/// CCP-FR-09's first extraction position: the schema-validated object.
const KEY_STRUCTURED_OUTPUT: &str = "structured_output";
/// CCP-FR-09's second: the same document as text.
const KEY_RESULT: &str = "result";
const SUBTYPE_SUCCESS: &str = "success";

/// CCP-FR-RGVA: the final event of this CLI is a stdout line whose `type` is
/// `result`. A line that is not a JSON object is not one.
pub fn is_final_event(line: &[u8]) -> bool {
    let Ok(Value::Object(event)) = serde_json::from_slice::<Value>(line.trim_ascii()) else {
        return false;
    };
    event.get(KEY_TYPE).and_then(Value::as_str) == Some(EVENT_RESULT)
}

pub fn extract(context: &ExtractContext<'_>) -> Result<Extracted, EnvelopeInvalid> {
    // CCP-FR-13: stdout is one JSON object per line, and exactly one of them is
    // the result document. Every other line is progress — what the agent said,
    // which tool it reached for, what came back — and is read by the observer
    // rather than here.
    //
    // The *last* result event, so that a stream carrying more than one is read
    // as the turn ending rather than as the turn that ended first. A line that
    // is not JSON is skipped rather than failing extraction: the CLI writes its
    // own notices into this stream, and one of them appearing beside a
    // well-formed result is not a reason to discard the result.
    let mut document: Option<Value> = None;
    for line in context.stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(Value::Object(event)) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if event.get(KEY_TYPE).and_then(Value::as_str) == Some(EVENT_RESULT) {
            document = Some(Value::Object(event));
        }
    }
    // A stream carrying no result event is a turn that never reported one: the
    // CLI was killed, or it wrote something else entirely. What separates that
    // from an empty stream, for a reader, is the activity recorded beside it.
    let document = document.ok_or(EnvelopeInvalid::NotFound)?;
    let object = document.as_object().ok_or(EnvelopeInvalid::Malformed)?;

    // CCP-FR-12: a failed run, whatever the exit status. This is checked before
    // anything is extracted, because a failure arising inside the run — a
    // missing credential being the documented case — is printed as the result on
    // stdout under exit 0, so the exit status alone never establishes success.
    let subtype = object.get(KEY_SUBTYPE).and_then(Value::as_str);
    if subtype != Some(SUBTYPE_SUCCESS) {
        return Err(EnvelopeInvalid::VendorRunFailed);
    }
    if object.get(KEY_IS_ERROR).and_then(Value::as_bool) == Some(true) {
        return Err(EnvelopeInvalid::VendorRunFailed);
    }

    // CCP-FR-16: the identity the executor assigned is asserted back. A run that
    // reports a different one is not the session the caller will later resume,
    // so accepting it would hand back a reference that resumes the wrong
    // conversation.
    //
    // A *missing* identifier is the same failure rather than a lenient case: the
    // pinned CLI always reports one, so its absence means this is not the
    // document this protocol describes, and accepting it would leave the caller
    // with no resumable reference for a session the executor had already named.
    let reported = object
        .get(KEY_SESSION_ID)
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string);
    if let Some(assigned) = context.assigned_session_id {
        if reported.as_deref() != Some(assigned) {
            return Err(EnvelopeInvalid::SessionMismatch);
        }
    }

    // CCP-FR-09: the ordered positions. The first that yields a document wins,
    // and a later one is never consulted once an earlier has produced one.
    let envelope = match object.get(KEY_STRUCTURED_OUTPUT) {
        Some(Value::Object(_)) => {
            let text = serde_json::to_string(&object[KEY_STRUCTURED_OUTPUT])
                .map_err(|_| EnvelopeInvalid::Malformed)?;
            decode_envelope(&text)?
        }
        // A present-but-wrong-typed `structured_output` is this position
        // failing, not this position being absent: falling through to the text
        // would accept a document the schema path had already rejected.
        Some(Value::Null) | None => match object.get(KEY_RESULT) {
            Some(Value::String(text)) => decode_envelope(text)?,
            Some(_) => return Err(EnvelopeInvalid::Malformed),
            None => return Err(EnvelopeInvalid::NotFound),
        },
        Some(_) => return Err(EnvelopeInvalid::Malformed),
    };

    Ok(Extracted { envelope, session_id: reported })
}

/// EAC-FR-21: the session the last result event reports.
pub fn reported_session(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .find(|event| event.get(KEY_TYPE).and_then(Value::as_str) == Some(EVENT_RESULT))
        .and_then(|event| event.get(KEY_SESSION_ID)?.as_str().map(str::to_string))
        .filter(|id| !id.is_empty())
}

/// CCP-FR-NJKA: the failure message of a failed run. It is the `result` text
/// of the last result event where `is_error` is `true` and that text is not
/// blank; otherwise it is the `subtype`. A result event that reports no
/// failure (CCP-FR-12) gives no message, because the caller reads it whatever
/// the exit status.
pub fn reported_failure(stdout: &str) -> Option<String> {
    let event = stdout
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .find(|event| event.get(KEY_TYPE).and_then(Value::as_str) == Some(EVENT_RESULT))?;
    let is_error = event.get(KEY_IS_ERROR).and_then(Value::as_bool) == Some(true);
    let subtype = event.get(KEY_SUBTYPE).and_then(Value::as_str);
    if !is_error && subtype == Some(SUBTYPE_SUCCESS) {
        return None;
    }
    let result = event.get(KEY_RESULT).and_then(Value::as_str).filter(|t| !t.trim().is_empty());
    match result {
        Some(text) if is_error => Some(text.to_string()),
        _ => event.get(KEY_SUBTYPE).and_then(Value::as_str).map(str::to_string),
    }
}

// ---------------------------------------------------------------------------
// Observed activity (CCP-FR-27)
// ---------------------------------------------------------------------------

/// The event types this vendor writes on stdout under `stream-json`, and the
/// content-block types an assistant event carries. Read for a reader's benefit
/// alone: nothing here decides an outcome, and an event outside this vocabulary
/// is reported rather than dropped.
const EVENT_SYSTEM: &str = "system";
const EVENT_ASSISTANT: &str = "assistant";
const EVENT_USER: &str = "user";
const SUBTYPE_INIT: &str = "init";
const SUBTYPE_API_RETRY: &str = "api_retry";
const BLOCK_TEXT: &str = "text";
const BLOCK_THINKING: &str = "thinking";
const BLOCK_TOOL_USE: &str = "tool_use";
const BLOCK_TOOL_RESULT: &str = "tool_result";

/// CCP-FR-27: one line of the event stream, read as an activity.
pub fn activity(line: &str) -> VendorActivity {
    activity_filtered(line, &|text| text.to_string())
}

/// CCP-FR-27: the same reading, with every text block of an assistant event
/// passed through `filter` first (EAC-FR-33).
pub fn activity_filtered(line: &str, filter: TextFilter<'_>) -> VendorActivity {
    let Ok(Value::Object(event)) = serde_json::from_str::<Value>(line.trim()) else {
        return unrecognized(line);
    };
    let Some(event_type) = event.get(KEY_TYPE).and_then(Value::as_str) else {
        return unrecognized(line);
    };

    match event_type {
        EVENT_SYSTEM => system_activity(&event),
        EVENT_ASSISTANT | EVENT_USER => message_activity(&event, event_type, filter),
        EVENT_RESULT => result_activity(&event),
        _ => unrecognized(line),
    }
}

fn system_activity(event: &Map<String, Value>) -> VendorActivity {
    match event.get(KEY_SUBTYPE).and_then(Value::as_str) {
        Some(SUBTYPE_INIT) => {
            let model = event.get("model").and_then(Value::as_str).unwrap_or("?");
            let tools = event.get("tools").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
            VendorActivity {
                kind: ActivityKind::Started,
                summary: format!("session started · model {model} · {tools} tools"),
            }
        }
        // The single most useful line this CLI writes when a run is going
        // nowhere: a wrong or expired credential is ten of these and then a
        // failure, and without them the whole delay looks like thinking.
        Some(SUBTYPE_API_RETRY) => {
            let attempt = number(event.get("attempt"));
            let max = number(event.get("max_retries"));
            let status = number(event.get("error_status"));
            let error = event.get("error").and_then(Value::as_str).unwrap_or("");
            VendorActivity {
                kind: ActivityKind::Retry,
                summary: format!("API retry {attempt}/{max} · {status} {error}")
                    .trim_end()
                    .to_string(),
            }
        }
        Some(other) => {
            VendorActivity { kind: ActivityKind::Diagnostic, summary: format!("system · {other}") }
        }
        None => VendorActivity { kind: ActivityKind::Diagnostic, summary: "system".to_string() },
    }
}

/// An assistant or user event, read through its content blocks.
///
/// One event carries several blocks — prose and a tool call together, most
/// commonly — and the summary names each in order, because a turn where the
/// agent explained itself *and* reached for a file is two different things a
/// reader is watching for.
fn message_activity(
    event: &Map<String, Value>,
    event_type: &str,
    filter: TextFilter<'_>,
) -> VendorActivity {
    let blocks = event
        .get("message")
        .and_then(Value::as_object)
        .and_then(|message| message.get("content"))
        .and_then(Value::as_array);
    let Some(blocks) = blocks else {
        return VendorActivity { kind: ActivityKind::Message, summary: event_type.to_string() };
    };

    let mut kind = ActivityKind::Message;
    let mut parts: Vec<String> = Vec::new();
    // EAC-FR-33 / CCP-FR-27: a block outside the vocabulary is named, never
    // dropped.
    let mut unread = false;
    for block in blocks {
        let Some(block) = block.as_object() else {
            unread = true;
            parts.push(format!("unread block {}", one_line(&block.to_string())));
            continue;
        };
        match block.get(KEY_TYPE).and_then(Value::as_str) {
            Some(BLOCK_TEXT) => {
                if let Some(text) = block.get("text").and_then(Value::as_str) {
                    let filtered = filter(text);
                    let line = one_line(&filtered);
                    // EAC-FR-33: a block the filter emptied leaves no part. A
                    // block that was empty to begin with is read as it always was.
                    if !(line.is_empty() && filtered != text) {
                        parts.push(line);
                    }
                }
            }
            Some(BLOCK_THINKING) => {
                kind = ActivityKind::Reasoning;
                if let Some(text) = block.get(BLOCK_THINKING).and_then(Value::as_str) {
                    parts.push(one_line(text));
                }
            }
            Some(BLOCK_TOOL_USE) => {
                kind = ActivityKind::ToolCall;
                let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
                parts.push(format!("{name}({})", tool_target(block.get("input"))));
            }
            Some(BLOCK_TOOL_RESULT) => {
                kind = ActivityKind::ToolResult;
                let failed = block.get("is_error").and_then(Value::as_bool) == Some(true);
                let marker = if failed { "failed" } else { "ok" };
                parts.push(format!("← {marker}"));
            }
            Some(other) => {
                unread = true;
                parts.push(format!("unread block {}", one_line(other)));
            }
            None => {
                unread = true;
                parts.push("unread block without a type".to_string());
            }
        }
    }

    if parts.is_empty() {
        parts.push(event_type.to_string());
    }
    // A tool call, a tool result, or reasoning keeps its kind beside an unread
    // block, because that is what the reader is following. An event with
    // nothing more than text and an unread block is unrecognized.
    if unread && kind == ActivityKind::Message {
        kind = ActivityKind::Unrecognized;
    }
    VendorActivity { kind, summary: parts.join(" · ") }
}

/// The turn's own ending, which is also the document extraction reads.
fn result_activity(event: &Map<String, Value>) -> VendorActivity {
    let subtype = event.get(KEY_SUBTYPE).and_then(Value::as_str).unwrap_or("?");
    let failed = event.get(KEY_IS_ERROR).and_then(Value::as_bool) == Some(true);
    let turns = number(event.get("num_turns"));
    let duration = number(event.get("duration_ms"));
    let mut summary = format!("turn ended · {subtype} · {turns} turns · {duration} ms");
    // CCP-FR-12: a failure inside the run is printed as the result under exit
    // zero, so the flag that says so is the only thing that separates this from
    // a turn that worked.
    if failed {
        summary.push_str(" · is_error");
        if let Some(status) = event.get("api_error_status").and_then(Value::as_i64) {
            summary.push_str(&format!(" · API {status}"));
        }
    }
    VendorActivity {
        kind: if failed { ActivityKind::Error } else { ActivityKind::Finished },
        summary,
    }
}

/// What a tool call is *about*, which is the part a reader is following.
///
/// The named field where the vendor's own tools carry one, and otherwise
/// nothing: an arbitrary tool's whole argument object belongs in the verbatim
/// line beside this rather than in a one-line summary.
fn tool_target(input: Option<&Value>) -> String {
    let Some(input) = input.and_then(Value::as_object) else {
        return String::new();
    };
    for key in ["file_path", "path", "command", "pattern", "url", "query", "prompt"] {
        if let Some(value) = input.get(key).and_then(Value::as_str) {
            return one_line(value);
        }
    }
    String::new()
}

fn unrecognized(line: &str) -> VendorActivity {
    VendorActivity { kind: ActivityKind::Unrecognized, summary: one_line(line) }
}

/// A number as text, whatever JSON shape it arrived in.
fn number(value: Option<&Value>) -> String {
    match value {
        Some(Value::Number(number)) => number.to_string(),
        _ => "?".to_string(),
    }
}
