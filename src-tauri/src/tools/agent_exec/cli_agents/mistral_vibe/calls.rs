//! The calls of a Mistral Vibe turn, read from its `effect` entries (MVC-FR-FIUS,
//! MVC-FR-IRSG, MVC-FR-YKSE, MVC-FR-GVII).

use serde_json::{Map, Value};

use super::super::call::{
    line_counts, masked, replacement_lines, without_leading_cd, ActivityPart, CallDetail,
    CallEvent, CallFacts, CallOutcome, CallPatch, CutText, PatchLine, PatchLineKind,
};
use super::{
    agent_message, one_line, text_at, ActivityKind, TextFilter, VendorActivity, TYPE_EFFECT,
};

/// MVC-FR-GVII: what stands before the name of a served tool.
const SERVED_PREFIX: &str = "mcp_";
/// MVC-FR-YKSE: the calls that are no work of the task.
const PROTOCOL_TOOLS: &[&str] =
    &["mcp_synthesis.update_milestones", "mcp_synthesis.read_milestones", "search_tool_functions"];

/// One `effect` entry, with what every reading of it needs.
struct Effect<'a> {
    kind: &'a str,
    tool: &'a str,
    input: Option<&'a Map<String, Value>>,
    state: Option<&'a Map<String, Value>>,
}

impl<'a> Effect<'a> {
    fn of(entry: &'a Map<String, Value>) -> Self {
        let detail = entry.get("detail").and_then(Value::as_object);
        let text = |key: &str| detail.and_then(|detail| text_at(detail, key));
        Self {
            kind: text("kind").unwrap_or("tool"),
            tool: text("toolName").or_else(|| text_at(entry, "title")).unwrap_or("tool"),
            input: detail.and_then(|detail| detail.get("input")).and_then(Value::as_object),
            state: entry.get("state").and_then(Value::as_object),
        }
    }

    fn input(&self, key: &str) -> Option<&'a str> {
        self.input.and_then(|input| text_at(input, key))
    }

    fn state(&self, key: &str) -> Option<&'a Value> {
        self.state.and_then(|state| state.get(key))
    }

    /// MVC-FR-IRSG: the CLI calls a command with a non-zero status completed, and
    /// says in `display` that it had no success.
    fn outcome(&self) -> CallOutcome {
        let success = self.state("display").and_then(|display| display.get("success"));
        match self.state("status").and_then(Value::as_str) {
            Some("cancelled" | "skipped") => CallOutcome::Stopped,
            Some("failed") => CallOutcome::Failed,
            _ if success == Some(&Value::Bool(false)) => CallOutcome::Failed,
            _ => CallOutcome::Ok,
        }
    }

    /// The name of the call, and the one line that says what it was about.
    fn name_and_target(&self) -> (String, Option<String>) {
        let named = |name: &str, target: Option<&str>| (name.to_string(), target.map(one_line));
        match self.kind {
            "shell" => named("Shell", self.input("command").map(without_leading_cd)),
            "file_edit" => named("Edit", self.input("filePath")),
            "file_write" => named("Write", self.input("filePath")),
            "file_read" => named("Read", self.input("filePath")),
            "file_search" => named("Search", self.input("pattern")),
            "web_search" => named("WebSearch", self.input("query")),
            "web_fetch" => named("WebFetch", self.input("url")),
            "subagent" => named("Agent", self.input("task")),
            "skill" => named("Skill", self.input("name")),
            "process" => named("Process", self.input("command").or(Some(self.tool))),
            _ => match self.tool.strip_prefix(SERVED_PREFIX) {
                Some(served) => named("MCP", Some(served)),
                None => named(self.tool, None),
            },
        }
    }

    /// What the call was given: its one text, or all its arguments.
    fn input_text(&self) -> Option<String> {
        let key = match self.kind {
            "shell" => "command",
            "file_edit" | "file_write" | "file_read" => "filePath",
            "subagent" => "task",
            _ => "",
        };
        self.input(key).map(str::to_string).or_else(|| {
            let input = self.input.filter(|input| !input.is_empty())?;
            serde_json::to_string_pretty(input).ok()
        })
    }

    /// What the call gave back: why it failed, its text, or its whole output.
    fn output_text(&self) -> Option<String> {
        let text = |value: &Value| value.as_str().filter(|t| !t.is_empty()).map(str::to_string);
        let stream = |key: &str| {
            self.state("output").and_then(|output| output.get(key)).and_then(Value::as_str)
        };
        if self.kind == "shell" {
            let both = [stream("stdout"), stream("stderr")];
            let both: Vec<&str> = both.into_iter().flatten().filter(|t| !t.is_empty()).collect();
            if !both.is_empty() {
                return Some(both.join("\n"));
            }
        }
        if let Some(message) = self.state("error").and_then(|error| error.get("message")) {
            return text(message);
        }
        self.state("outputText").and_then(text).or_else(|| match self.state("output")? {
            Value::Null => None,
            Value::String(output) => Some(output.clone()),
            output => serde_json::to_string_pretty(output).ok(),
        })
    }

    /// The change of an edit or of a written file.
    fn patch(&self) -> Vec<PatchLine> {
        match self.kind {
            "file_write" => replacement_lines("", self.input("content").unwrap_or("")),
            "file_edit" => {
                let places = self
                    .state("output")
                    .and_then(|output| output.get("occurrences"))
                    .and_then(Value::as_array);
                let places: Vec<_> =
                    places.into_iter().flatten().filter_map(Value::as_object).collect();
                let several = places.len() > 1;
                places.into_iter().flat_map(|place| change_at(place, several)).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// One place of an edit, with its line numbers where the CLI gave them. A head
/// line keeps several places apart.
fn change_at(place: &Map<String, Value>, several: bool) -> Vec<PatchLine> {
    let text = |key: &str| place.get(key).and_then(Value::as_str).unwrap_or("");
    let line =
        |key: &str| place.get(key).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let (mut old, mut new) = (line("startLine"), line("newStartLine"));
    let mut out = Vec::new();
    if several {
        let number = |at: Option<u32>| at.map_or("?".to_string(), |at| at.to_string());
        out.push(PatchLine {
            kind: PatchLineKind::Hunk,
            old: None,
            new: None,
            text: format!("@@ -{} +{} @@", number(old), number(new)),
        });
    }
    for mut changed in replacement_lines(text("oldText"), text("newText")) {
        if changed.kind != PatchLineKind::Add {
            changed.old = old;
            old = old.map(|at| at + 1);
        }
        if changed.kind != PatchLineKind::Del {
            changed.new = new;
            new = new.map(|at| at + 1);
        }
        out.push(changed);
    }
    out
}

/// MVC-FR-BFCD: an `effect` entry as one row.
pub(super) fn activity(entry: &Map<String, Value>) -> VendorActivity {
    let effect = Effect::of(entry);
    let (name, target) = effect.name_and_target();
    let kind = match (effect.kind, effect.outcome()) {
        ("shell", _) => ActivityKind::Command,
        (_, CallOutcome::Failed) => ActivityKind::Error,
        ("file_edit" | "file_write", _) => ActivityKind::FileChange,
        _ => ActivityKind::ToolCall,
    };
    let mark = match effect.outcome() {
        CallOutcome::Ok => "",
        CallOutcome::Failed => " · failed",
        CallOutcome::Stopped => " · stopped",
    };
    let target = target.unwrap_or_default();
    let summary = match effect.kind {
        "shell" => format!("$ {target}{mark}"),
        _ => format!("{} {}{mark}", name, target).trim_end().to_string(),
    };
    VendorActivity { kind, summary }
}

/// EAC-FR-XVPD: the parts of one line, or `None` where the line is one plain
/// row.
pub fn parts(line: &str, mask: TextFilter<'_>) -> Option<Vec<ActivityPart>> {
    let entry = serde_json::from_str::<Value>(line.trim()).ok()?;
    let Value::Object(entry) = masked(entry, mask) else { return None };
    if let Some(message) = agent_message(&entry) {
        return Some(vec![ActivityPart::message(&message)]);
    }
    if text_at(&entry, "type")? != TYPE_EFFECT {
        return None;
    }
    let read = activity(&entry);
    let part = ActivityPart::plain(read.kind, read.summary);
    let Some(id) = text_at(&entry, "id") else { return Some(vec![part]) };

    let effect = Effect::of(&entry);
    // MVC-FR-FIUS: the CLI writes a call one time, when it is over.
    let mut call = CallFacts::new(id, CallEvent::Ended);
    let (name, target) = effect.name_and_target();
    (call.tool, call.target) = (Some(name), target);
    call.title = effect.input("description").filter(|_| effect.kind == "shell").map(one_line);
    call.shell = effect.kind == "shell";
    call.protocol = PROTOCOL_TOOLS.contains(&effect.tool);
    call.outcome = Some(effect.outcome());
    let lines = effect.patch();
    // A written file can replace one, so its content does not say what it removed.
    if effect.kind == "file_edit" && !lines.is_empty() {
        let (added, removed) = line_counts(&lines);
        (call.added, call.removed) = (Some(added), Some(removed));
    }
    let detail = CallDetail {
        input: effect.input_text().map(|text| CutText::of(&text)),
        output: effect.output_text().map(|text| CutText::of(&text)),
        patch: CallPatch::of(lines),
    };
    Some(vec![part.with_call(call, detail)])
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
