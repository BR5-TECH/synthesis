//! What one request asks for (AGS-FR-VRZA, AGS-FR-JKEC, AGS-FR-NFDQ to
//! AGS-FR-DZHF, AGS-FR-FNGI).

use serde::Deserialize;
use serde_json::Value;

/// AGS-FR-AUJY: the thread of the Dashboard conversation.
pub const PERMANENT: &str = "gerald";
/// AGS-FR-NDVT.
const MAX_EVENT_CHARS: usize = 2_000;

/// What starts the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    Message(String),
    History,
    Watch,
    Event(String),
    Dream,
}

impl Start {
    /// For the log.
    pub fn kind(&self) -> &'static str {
        match self {
            Start::Message(_) => "message",
            Start::History => "history",
            Start::Watch => "watch",
            Start::Event(_) => "event",
            Start::Dream => "dream",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunInput {
    pub thread_id: String,
    pub run_id: String,
    /// The conversation that the client holds.
    pub messages: Vec<Value>,
    pub project: Option<String>,
    pub surface: Option<String>,
    /// AGS-FR-TOKJ.
    pub live: bool,
    pub start: Start,
    /// AGS-FR-UIEP: the client sent `tools` or `context`.
    pub ignored: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    thread_id: String,
    run_id: String,
    protocol_version: Option<String>,
    messages: Vec<serde_json::Map<String, Value>>,
    state: Option<State>,
    forwarded_props: Option<Value>,
    tools: Option<Vec<Value>>,
    context: Option<Vec<Value>>,
    resume: Option<Vec<Resume>>,
}

#[derive(Default, Deserialize)]
struct State {
    project: Option<String>,
    surface: Option<String>,
    live: Option<bool>,
}

#[derive(Deserialize)]
struct Asked {
    start: String,
    text: Option<String>,
}

#[derive(Deserialize)]
struct Resume {
    status: String,
    payload: Option<Value>,
}

/// AGS-FR-XMBZ: the text of a message of the user.
fn text_of(message: &serde_json::Map<String, Value>) -> Result<String, String> {
    if message.get("role").and_then(Value::as_str) != Some("user") {
        return Err("The last message must be one of the user.".into());
    }
    match message.get("content") {
        Some(Value::String(text)) => Ok(text.clone()),
        Some(Value::Array(parts)) => {
            let text = |part: &Value| match part["type"].as_str() {
                Some("text") => part["text"].as_str().map(str::to_string),
                _ => None,
            };
            let parts: Option<Vec<String>> = parts.iter().map(text).collect();
            parts.map(|p| p.join("\n\n")).ok_or_else(|| "A message takes text alone.".into())
        }
        _ => Err("A message needs its `content`.".into()),
    }
}

/// AGS-FR-DZHF.
fn answer_of(entries: &[Resume]) -> Result<String, String> {
    let resolved = entries.iter().filter(|e| e.status == "resolved");
    let texts: Vec<String> = resolved
        .filter_map(|e| match e.payload.as_ref()? {
            Value::Null => None,
            Value::String(text) => Some(text.clone()),
            other => Some(other.to_string()),
        })
        .collect();
    match texts.is_empty() {
        true => Err("`resume` holds no resolved entry with a payload.".into()),
        false => Ok(texts.join("\n\n")),
    }
}

/// AGS-FR-FNGI.
fn work_of(asked: Asked) -> Result<Start, String> {
    match asked.start.as_str() {
        "history" => Ok(Start::History),
        "watch" => Ok(Start::Watch),
        "dream" => Ok(Start::Dream),
        "event" => {
            let text = asked.text.unwrap_or_default().trim().to_string();
            match text.chars().count() {
                1..=MAX_EVENT_CHARS => Ok(Start::Event(text)),
                _ => Err(format!("An event needs a `text` of 1 to {MAX_EVENT_CHARS} characters.")),
            }
        }
        _ => Err("`start` is history, watch, event, or dream.".into()),
    }
}

/// Read a request. The error is a sentence for the client.
pub fn parse(body: &[u8]) -> Result<RunInput, String> {
    let raw: Raw =
        serde_json::from_slice(body).map_err(|e| format!("This is no RunAgentInput: {e}"))?;
    if raw.thread_id.trim().is_empty() || raw.run_id.trim().is_empty() {
        return Err("`threadId` and `runId` must have a value.".into());
    }
    let major = raw.protocol_version.as_deref().map(|v| v.split('.').next().unwrap_or(v));
    if major.is_some_and(|major| major != "1") {
        return Err("The endpoint speaks AG-UI 1.".into());
    }
    let resume = raw.resume.filter(|entries| !entries.is_empty());
    let asked = raw.forwarded_props.as_ref().and_then(|props| props.get("synthesis"));
    let start = match (asked, &resume) {
        (Some(_), Some(_)) => return Err("A run with a `start` takes no `resume`.".into()),
        (Some(asked), None) => {
            if raw.thread_id != PERMANENT {
                return Err(format!("A run with a `start` needs the thread `{PERMANENT}`."));
            }
            let asked = Asked::deserialize(asked)
                .map_err(|e| format!("`forwardedProps.synthesis` is wrong: {e}"))?;
            work_of(asked)?
        }
        (None, Some(entries)) => Start::Message(answer_of(entries)?),
        (None, None) => {
            let last = raw.messages.last().ok_or("The input has no message.")?;
            Start::Message(text_of(last)?)
        }
    };
    if matches!(&start, Start::Message(text) if text.trim().is_empty()) {
        return Err("The message is empty.".into());
    }
    let state = raw.state.unwrap_or_default();
    let some = |list: Option<Vec<Value>>| list.is_some_and(|list| !list.is_empty());
    Ok(RunInput {
        thread_id: raw.thread_id,
        run_id: raw.run_id,
        messages: raw.messages.into_iter().map(Value::Object).collect(),
        project: state.project,
        surface: state.surface,
        live: state.live.unwrap_or(true),
        start,
        ignored: some(raw.tools) | some(raw.context),
    })
}
