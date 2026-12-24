//! The calls of a Codex turn, read from its event stream
//! (`CDX-codex-cli-protocol.md` CDX-FR-RXWF, CDX-FR-VGBS, CDX-FR-BJOB,
//! CDX-FR-FSCK).

use serde_json::{Map, Value};

use super::super::call::{
    masked, without_leading_cd, ActivityPart, CallDetail, CallEvent, CallFacts, CallOutcome,
    CutText,
};
use super::{
    one_line, ActivityKind, TextFilter, EVENT_ITEM_COMPLETED, EVENT_ITEM_STARTED,
    ITEM_AGENT_MESSAGE, ITEM_COLLAB_TOOL_CALL, ITEM_COMMAND_EXECUTION, ITEM_FILE_CHANGE,
    ITEM_MCP_TOOL_CALL, ITEM_TOOL_CALL, ITEM_WEB_SEARCH, KEY_ITEM, KEY_ITEM_TEXT, KEY_ITEM_TYPE,
};

/// CDX-FR-FSCK: the tools of the milestone tool, and the server they are of.
const PROTOCOL_SERVER: &str = "synthesis";
const PROTOCOL_TOOLS: &[&str] = &["update_milestones", "read_milestones"];

/// EAC-FR-XVPD: the parts of one line, or `None` where it is read as it always
/// is. `item.updated` changes nothing of a call and gives no part.
pub fn parts(line: &str, mask: TextFilter<'_>) -> Option<Vec<ActivityPart>> {
    let event = serde_json::from_str::<Value>(line.trim()).ok()?;
    let Value::Object(event) = masked(event, mask) else { return None };
    let item = event.get(KEY_ITEM)?.as_object()?;
    let item_type = item.get(KEY_ITEM_TYPE)?.as_str()?;
    let completed = event.get("type")?.as_str()? == EVENT_ITEM_COMPLETED;
    if item_type == ITEM_AGENT_MESSAGE {
        // Only the completed item holds the whole message.
        let text = item.get(KEY_ITEM_TEXT).and_then(Value::as_str)?;
        return Some(completed.then(|| ActivityPart::message(text)).into_iter().collect());
    }
    if item_type == ITEM_TOOL_CALL {
        return Some(vec![ActivityPart::plain(ActivityKind::Diagnostic, summary_of(line))]);
    }
    let (call, detail) = call_of(item, item_type, completed, mask)?;
    if !completed && event.get("type")?.as_str()? != EVENT_ITEM_STARTED {
        return Some(Vec::new());
    }
    let read = super::activity(line);
    Some(vec![ActivityPart::plain(read.kind, read.summary).with_call(call, detail)])
}

fn summary_of(line: &str) -> String {
    super::activity(line).summary
}

fn text_at<'a>(item: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    item.get(key).and_then(Value::as_str).filter(|text| !text.is_empty())
}

/// CDX-FR-RXWF: the call that an item is, or `None` for an item that is none.
/// A completed item states all of its call, because it can have no start.
fn call_of(
    item: &Map<String, Value>,
    item_type: &str,
    completed: bool,
    mask: TextFilter<'_>,
) -> Option<(CallFacts, CallDetail)> {
    let id = text_at(item, "id")?;
    let event = if completed { CallEvent::Ended } else { CallEvent::Started };
    let mut call = CallFacts::new(id, event);
    let failed = matches!(text_at(item, "status"), Some("failed" | "declined"))
        || item.get("error").is_some_and(|error| !error.is_null());
    let mut input = None;
    let mut output = None;
    match item_type {
        ITEM_COMMAND_EXECUTION => {
            // The quotes of the shell can split a secret, which shows whole here.
            let command = mask(&unwrapped(text_at(item, "command").unwrap_or("")));
            call.tool = Some("Shell".to_string());
            call.target = Some(one_line(without_leading_cd(&command)));
            // CDX-FR-VGBS: the exit status is the item's own.
            call.exit_code = item.get("exit_code").and_then(Value::as_i64).filter(|_| completed);
            call.shell = true;
            input = Some(command);
            output = item.get("aggregated_output").and_then(Value::as_str).map(str::to_string);
        }
        ITEM_FILE_CHANGE => {
            let changes = changes_of(item);
            call.tool = Some("Edit".to_string());
            call.target = match changes.as_slice() {
                [] => None,
                [(path, _)] => Some(one_line(path)),
                [(path, _), rest @ ..] => {
                    Some(format!("{} and {} more", one_line(path), rest.len()))
                }
            };
            // CDX-FR-BJOB: the CLI gives no patch, so the detail is the paths.
            input = (!changes.is_empty()).then(|| {
                changes
                    .iter()
                    .map(|(path, kind)| format!("{kind} {path}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            });
        }
        ITEM_MCP_TOOL_CALL => {
            let server = text_at(item, "server").unwrap_or("?");
            let tool = text_at(item, "tool").unwrap_or("?");
            call.tool = Some("MCP".to_string());
            call.target = Some(one_line(&format!("{server}.{tool}")));
            call.protocol = server == PROTOCOL_SERVER && PROTOCOL_TOOLS.contains(&tool);
            input = pretty(item.get("arguments"));
            output = pretty(item.get("error")).or_else(|| result_text(item.get("result")));
        }
        ITEM_WEB_SEARCH => {
            call.tool = Some("WebSearch".to_string());
            call.target = text_at(item, "query").map(one_line);
            input = text_at(item, "query").map(str::to_string);
        }
        ITEM_COLLAB_TOOL_CALL => {
            call.tool = Some("Agent".to_string());
            call.target = text_at(item, "tool").map(one_line);
        }
        _ => return None,
    }
    if completed {
        let failed = failed || call.exit_code.is_some_and(|code| code != 0);
        call.outcome = Some(if failed { CallOutcome::Failed } else { CallOutcome::Ok });
    }
    let detail = CallDetail {
        input: input.map(|text| CutText::of(&text)),
        output: output.filter(|_| completed).map(|text| CutText::of(&text)),
        patch: None,
    };
    Some((call, detail))
}

/// CDX-FR-BJOB: each path of a change, and how it changed.
fn changes_of(item: &Map<String, Value>) -> Vec<(String, String)> {
    item.get("changes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter_map(|change| {
            let kind = text_at(change, "kind").unwrap_or("change");
            Some((text_at(change, "path")?.to_string(), kind.to_string()))
        })
        .collect()
}

fn pretty(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => serde_json::to_string_pretty(other).ok(),
    }
}

/// The text of an MCP result: its text blocks, or the whole value.
fn result_text(value: Option<&Value>) -> Option<String> {
    let blocks = value.and_then(|v| v.get("content")).and_then(Value::as_array);
    let texts: Vec<&str> = blocks
        .into_iter()
        .flatten()
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect();
    if texts.is_empty() {
        pretty(value)
    } else {
        Some(texts.join("\n"))
    }
}

/// CDX-FR-VGBS: the command inside `<shell> -lc '…'`. A command that is not of
/// that form is returned as it is.
fn unwrapped(command: &str) -> String {
    let Some((shell, rest)) = command.split_once(" -lc ") else { return command.to_string() };
    let name = shell.rsplit('/').next().unwrap_or(shell);
    if !matches!(name, "sh" | "bash" | "zsh" | "dash") {
        return command.to_string();
    }
    let rest = rest.trim();
    let quoted = |quote: char| {
        (rest.len() >= 2).then(|| rest.strip_prefix(quote)?.strip_suffix(quote)).flatten()
    };
    if let Some(inner) = quoted('\'') {
        // The two ways a shell writes one single quote inside single quotes.
        return inner.replace("'\"'\"'", "'").replace("'\\''", "'");
    }
    if let Some(inner) = quoted('"') {
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars().peekable();
        while let Some(c) = chars.next() {
            match chars.peek() {
                Some(next @ ('"' | '\\' | '$' | '`')) if c == '\\' => {
                    out.push(*next);
                    chars.next();
                }
                _ => out.push(c),
            }
        }
        return out;
    }
    rest.to_string()
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
