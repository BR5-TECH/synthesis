//! The calls of a Claude Code turn, read from its event stream
//! (`CCP-claude-code-cli-protocol.md` CCP-FR-TVTX, CCP-FR-TJHN, CCP-FR-JREQ,
//! CCP-FR-QEMZ, CCP-FR-JYEX).

use serde_json::{Map, Value};

use super::super::call::{
    line_counts, masked, replacement_lines, without_leading_cd, ActivityPart, CallDetail,
    CallEvent, CallFacts, CallOutcome, CallPatch, CutText, PatchLine, PatchLineKind,
};
use super::{
    one_line, tool_target, ActivityKind, TextFilter, BLOCK_TEXT, BLOCK_THINKING, BLOCK_TOOL_RESULT,
    BLOCK_TOOL_USE, EVENT_ASSISTANT, EVENT_SYSTEM, EVENT_USER, KEY_IS_ERROR, KEY_SUBTYPE, KEY_TYPE,
};

const KEY_PARENT: &str = "parent_tool_use_id";
const KEY_CALL_ID: &str = "tool_use_id";
const SUBTYPE_TASK_STARTED: &str = "task_started";
const SUBTYPE_TASK_NOTIFICATION: &str = "task_notification";
const TOOL_BASH: &str = "Bash";
/// CCP-FR-RATJ: what stands before the name of a tool of an MCP server.
const MCP_PREFIX: &str = "mcp__";
/// CCP-FR-JYEX: the calls that are no work of the task.
const PROTOCOL_TOOLS: &[&str] = &[
    "mcp__synthesis__update_milestones",
    "mcp__synthesis__read_milestones",
    "ToolSearch",
    "StructuredOutput",
];
/// CCP-FR-TVTX: where the target of a call stands, the first present one.
const TARGET_KEYS: &[&str] = &[
    "command",
    "file_path",
    "notebook_path",
    "pattern",
    "url",
    "query",
    "path",
    "skill",
    "subagent_type",
];

/// EAC-FR-XVPD: the parts of one line, or `None` where the line has no block
/// and names no call.
pub fn parts(line: &str, mask: TextFilter<'_>) -> Option<Vec<ActivityPart>> {
    let event = serde_json::from_str::<Value>(line.trim()).ok()?;
    let Value::Object(event) = masked(event, mask) else { return None };
    match text_at(&event, KEY_TYPE)? {
        EVENT_SYSTEM => background_part(&event).map(|part| vec![part]),
        kind @ (EVENT_ASSISTANT | EVENT_USER) => {
            let blocks = event.get("message")?.get("content")?.as_array()?;
            let parent = text_at(&event, KEY_PARENT).map(str::to_string);
            Some(
                blocks
                    .iter()
                    .filter_map(|block| block_part(&event, block.as_object()?, kind))
                    .map(|part| ActivityPart { parent_call_id: parent.clone(), ..part })
                    .collect(),
            )
        }
        _ => None,
    }
}

fn text_at<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str).filter(|text| !text.is_empty())
}

/// CCP-FR-JREQ: a call that moves to the background, or that settles there.
fn background_part(event: &Map<String, Value>) -> Option<ActivityPart> {
    let subtype = text_at(event, KEY_SUBTYPE)?;
    let id = text_at(event, KEY_CALL_ID)?;
    let mut call;
    match subtype {
        SUBTYPE_TASK_STARTED if event.get("is_backgrounded") == Some(&Value::Bool(true)) => {
            call = CallFacts::new(id, CallEvent::Backgrounded);
        }
        SUBTYPE_TASK_NOTIFICATION => {
            call = CallFacts::new(id, CallEvent::Settled);
            call.outcome = Some(match text_at(event, "status") {
                Some("failed") => CallOutcome::Failed,
                Some("stopped") => CallOutcome::Stopped,
                _ => CallOutcome::Ok,
            });
        }
        _ => return None,
    }
    let summary = format!("system · {subtype}");
    Some(
        ActivityPart::plain(ActivityKind::Diagnostic, summary)
            .with_call(call, CallDetail::default()),
    )
}

fn block_part(
    event: &Map<String, Value>,
    block: &Map<String, Value>,
    event_type: &str,
) -> Option<ActivityPart> {
    match text_at(block, KEY_TYPE)? {
        BLOCK_TEXT => {
            let text = block.get("text").and_then(Value::as_str)?;
            // CCP-FR-JYEX: a text of a `user` event is not the agent's.
            Some(if event_type == EVENT_USER {
                ActivityPart::plain(ActivityKind::Diagnostic, one_line(text))
            } else {
                ActivityPart::message(text)
            })
        }
        BLOCK_THINKING => Some(ActivityPart::plain(ActivityKind::Reasoning, String::new())),
        BLOCK_TOOL_USE => Some(started(block)),
        BLOCK_TOOL_RESULT => Some(ended(event, block)),
        other => Some(ActivityPart::plain(ActivityKind::Unrecognized, one_line(other))),
    }
}

/// CCP-FR-TVTX: a `tool_use` block starts a call.
fn started(block: &Map<String, Value>) -> ActivityPart {
    let name = text_at(block, "name").unwrap_or("tool");
    let summary = format!("{name}({})", tool_target(block.get("input")));
    let part = ActivityPart::plain(ActivityKind::ToolCall, summary);
    let Some(id) = text_at(block, "id") else { return part };
    let empty = Map::new();
    let input = block.get("input").and_then(Value::as_object).unwrap_or(&empty);

    let mut call = CallFacts::new(id, CallEvent::Started);
    call.shell = name == TOOL_BASH;
    call.protocol = PROTOCOL_TOOLS.contains(&name);
    call.title = text_at(input, "description").map(one_line);
    match name.strip_prefix(MCP_PREFIX) {
        Some(served) => {
            call.tool = Some("MCP".to_string());
            call.target = Some(one_line(&served.replacen("__", ".", 1)));
        }
        None => {
            call.tool = Some(one_line(name));
            call.target = TARGET_KEYS
                .iter()
                .find_map(|key| text_at(input, key))
                .map(|text| one_line(without_leading_cd(text)));
        }
    }
    let lines = input_patch(name, input);
    // A `Write` can replace a file, so its input does not say what it removed.
    if name == "Edit" && input.get("replace_all") != Some(&Value::Bool(true)) {
        let (added, removed) = line_counts(&lines);
        (call.added, call.removed) = (Some(added), Some(removed));
    }
    let detail = CallDetail {
        input: input_text(name, input).map(|text| CutText::of(&text)),
        output: None,
        patch: CallPatch::of(lines),
    };
    part.with_call(call, detail)
}

/// The text of what a call was given: the command, the path of an edit, the
/// prompt of a subagent, and the arguments of any other tool.
fn input_text(name: &str, input: &Map<String, Value>) -> Option<String> {
    let key = match name {
        TOOL_BASH => "command",
        "Edit" | "Write" | "Read" => "file_path",
        "NotebookEdit" => "notebook_path",
        "Agent" | "Task" => "prompt",
        _ => "",
    };
    if let Some(text) = text_at(input, key) {
        return Some(text.to_string());
    }
    if input.is_empty() {
        return None;
    }
    serde_json::to_string_pretty(input).ok()
}

/// CCP-FR-QEMZ: the patch that the input of an edit states.
fn input_patch(name: &str, input: &Map<String, Value>) -> Vec<PatchLine> {
    let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or("");
    match name {
        "Edit" => replacement_lines(text("old_string"), text("new_string")),
        "Write" => replacement_lines("", text("content")),
        _ => Vec::new(),
    }
}

/// CCP-FR-TVTX, CCP-FR-TJHN: a `tool_result` block ends its call.
fn ended(event: &Map<String, Value>, block: &Map<String, Value>) -> ActivityPart {
    let failed = block.get(KEY_IS_ERROR).and_then(Value::as_bool) == Some(true);
    let marker = if failed { "failed" } else { "ok" };
    let part = ActivityPart::plain(ActivityKind::ToolResult, format!("← {marker}"));
    let Some(id) = text_at(block, KEY_CALL_ID) else { return part };

    let output = result_text(block.get("content"));
    let result = event.get("tool_use_result").and_then(Value::as_object);
    // CCP-FR-JREQ: an answer that names a background task ends no work.
    let goes_on = result.is_some_and(|result| {
        result.get("isAsync") == Some(&Value::Bool(true)) || result.contains_key("backgroundTaskId")
    });
    let mut call = CallFacts::new(
        id,
        if goes_on && !failed { CallEvent::Backgrounded } else { CallEvent::Ended },
    );
    if call.event == CallEvent::Ended {
        call.outcome = Some(if failed { CallOutcome::Failed } else { CallOutcome::Ok });
    }
    if failed {
        call.exit_code = exit_code(&output);
    }
    let lines = result.map(result_patch).unwrap_or_default();
    if !lines.is_empty() {
        let (added, removed) = line_counts(&lines);
        (call.added, call.removed) = (Some(added), Some(removed));
    }
    let detail =
        CallDetail { input: None, output: Some(CutText::of(&output)), patch: CallPatch::of(lines) };
    part.with_call(call, detail)
}

/// CCP-FR-TJHN: the exit status that the first line of a failed result names.
fn exit_code(output: &str) -> Option<i64> {
    output.lines().next()?.trim().strip_prefix("Exit code ")?.parse().ok()
}

/// The text of a result: a string, or a list of blocks.
fn result_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(Value::as_object)
            .map(|block| match (text_at(block, "text"), text_at(block, KEY_TYPE)) {
                (Some(text), _) => text.to_string(),
                (None, Some(kind)) => format!("[{kind}]"),
                (None, None) => String::new(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// CCP-FR-QEMZ: the hunks of `structuredPatch`, or a new file as added lines.
fn result_patch(result: &Map<String, Value>) -> Vec<PatchLine> {
    let hunks = result.get("structuredPatch").and_then(Value::as_array);
    let mut out = Vec::new();
    for hunk in hunks.into_iter().flatten().filter_map(Value::as_object) {
        let number = |key: &str| hunk.get(key).and_then(Value::as_u64).unwrap_or(0) as u32;
        let (mut old, mut new) = (number("oldStart"), number("newStart"));
        out.push(PatchLine {
            kind: PatchLineKind::Hunk,
            old: None,
            new: None,
            text: format!("@@ -{old},{} +{new},{} @@", number("oldLines"), number("newLines")),
        });
        for line in hunk.get("lines").and_then(Value::as_array).into_iter().flatten() {
            let Some(line) = line.as_str() else { continue };
            let (kind, text) = match line.chars().next() {
                Some('+') => (PatchLineKind::Add, &line[1..]),
                Some('-') => (PatchLineKind::Del, &line[1..]),
                // `\ No newline at end of file` is a remark and no line.
                Some('\\') => continue,
                Some(' ') => (PatchLineKind::Context, &line[1..]),
                _ => (PatchLineKind::Context, line),
            };
            let on_old = kind != PatchLineKind::Add;
            let on_new = kind != PatchLineKind::Del;
            out.push(PatchLine {
                kind,
                old: on_old.then_some(old),
                new: on_new.then_some(new),
                text: text.to_string(),
            });
            old += u32::from(on_old);
            new += u32::from(on_new);
        }
    }
    if out.is_empty() && text_at(result, KEY_TYPE) == Some("create") {
        return replacement_lines("", result.get("content").and_then(Value::as_str).unwrap_or(""));
    }
    out
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
