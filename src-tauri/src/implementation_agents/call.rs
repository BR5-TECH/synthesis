//! The facts and the detail of one call of an agent (EAC-FR-XVPD, EAC-FR-CNAK).
//!
//! The shapes are shared. What each vendor's events mean is read in that
//! vendor's own module (EAC-FR-11, EAC-FR-12), and every text here has been
//! through the executor's masking before it is read (EAC-FR-FKCN).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::activity::ActivityKind;

/// EAC-FR-CNAK: the most bytes one text of a detail keeps.
pub const LIMIT_DETAIL_TEXT: usize = 64 * 1024;
/// How much of a longer text its start keeps. The end keeps the rest, because
/// a failed test run says there what failed.
const DETAIL_HEAD: usize = 24 * 1024;
/// EAC-FR-CNAK: the most lines a patch keeps. It keeps its start.
const LIMIT_PATCH_LINES: usize = 2000;
/// EAC-FR-BAQS: the most characters the text of a message keeps.
pub const LIMIT_MESSAGE_TEXT: usize = 4096;

/// EAC-FR-XVPD: what an event says about its call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallEvent {
    Started,
    Ended,
    /// The call goes on after its first answer.
    Backgrounded,
    /// The work of a call in the background is over.
    Settled,
}

/// EAC contract surface: how a call ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallOutcome {
    Ok,
    Failed,
    Stopped,
}

/// EAC contract surface: `CallFacts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallFacts {
    pub id: String,
    pub event: CallEvent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The description the agent gave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// One line: the command, the path, or the query.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<CallOutcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed: Option<u32>,
    /// A shell command. A pipe can hide its failure, so a reader is not told
    /// that it is ok.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shell: bool,
    /// A call that is no work of the task, such as one of the milestone tool.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub protocol: bool,
}

impl CallFacts {
    pub fn new(id: &str, event: CallEvent) -> Self {
        Self {
            id: id.to_string(),
            event,
            tool: None,
            title: None,
            target: None,
            outcome: None,
            exit_code: None,
            added: None,
            removed: None,
            shell: false,
            protocol: false,
        }
    }
}

/// A text of a detail, and whether its middle was left out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutText {
    pub text: String,
    pub cut: bool,
}

impl CutText {
    /// EAC-FR-CNAK: `text`, or its start and its end where it is too long.
    pub fn of(text: &str) -> Self {
        if text.len() <= LIMIT_DETAIL_TEXT {
            return Self { text: text.to_string(), cut: false };
        }
        let head = (0..=DETAIL_HEAD).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
        let from = text.len() - (LIMIT_DETAIL_TEXT - DETAIL_HEAD);
        let tail = (from..=text.len()).find(|i| text.is_char_boundary(*i)).unwrap_or(text.len());
        Self { text: format!("{}\n[…]\n{}", &text[..head], &text[tail..]), cut: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchLineKind {
    Hunk,
    Context,
    Add,
    Del,
}

/// One line of a patch. A line number is absent where the vendor gave none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchLine {
    pub kind: PatchLineKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
}

/// EAC contract surface: `CallPatch`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallPatch {
    pub lines: Vec<PatchLine>,
    pub cut: bool,
}

impl CallPatch {
    /// The patch of `lines`, bounded in lines and in bytes, or `None` where it
    /// holds no change.
    pub fn of(lines: Vec<PatchLine>) -> Option<Self> {
        if !lines.iter().any(|l| matches!(l.kind, PatchLineKind::Add | PatchLineKind::Del)) {
            return None;
        }
        let first = lines.first().cloned();
        let mut held = 0;
        let mut kept = Vec::new();
        let total = lines.len();
        for line in lines {
            held += line.text.len() + 1;
            if held > LIMIT_DETAIL_TEXT || kept.len() == LIMIT_PATCH_LINES {
                break;
            }
            kept.push(line);
        }
        let cut = kept.len() < total;
        if kept.is_empty() {
            // One line that is longer than the whole bound.
            return first.map(|line| {
                let text = CutText::of(&line.text).text;
                Self { lines: vec![PatchLine { text, ..line }], cut: true }
            });
        }
        Some(Self { lines: kept, cut })
    }

    /// The patch that replaces `old` by `new`, with no line numbers. The lines
    /// both share at the start and at the end are context.
    pub fn replacing(old: &str, new: &str) -> Option<Self> {
        Self::of(replacement_lines(old, new))
    }
}

/// How many lines a list of patch lines adds and removes.
pub fn line_counts(lines: &[PatchLine]) -> (u32, u32) {
    let of = |kind| lines.iter().filter(|line| line.kind == kind).count() as u32;
    (of(PatchLineKind::Add), of(PatchLineKind::Del))
}

/// The lines of [`CallPatch::replacing`], before any bound.
pub fn replacement_lines(old: &str, new: &str) -> Vec<PatchLine> {
    let before: Vec<&str> = old.lines().collect();
    let after: Vec<&str> = new.lines().collect();
    let head = before.iter().zip(&after).take_while(|(a, b)| a == b).count();
    let room = before.len().min(after.len()) - head;
    let tail =
        before.iter().rev().zip(after.iter().rev()).take(room).take_while(|(a, b)| a == b).count();
    let line = |kind, text: &&str| PatchLine { kind, old: None, new: None, text: text.to_string() };
    let mut out = Vec::new();
    out.extend(before[..head].iter().map(|t| line(PatchLineKind::Context, t)));
    out.extend(before[head..before.len() - tail].iter().map(|t| line(PatchLineKind::Del, t)));
    out.extend(after[head..after.len() - tail].iter().map(|t| line(PatchLineKind::Add, t)));
    out.extend(before[before.len() - tail..].iter().map(|t| line(PatchLineKind::Context, t)));
    out
}

/// EAC contract surface: `CallDetail`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallDetail {
    pub input: Option<CutText>,
    pub output: Option<CutText>,
    pub patch: Option<CallPatch>,
}

impl CallDetail {
    pub fn is_empty(&self) -> bool {
        self.input.is_none() && self.output.is_none() && self.patch.is_none()
    }
}

/// EAC-FR-XVPD: one block of a vendor event, as the durable sink receives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityPart {
    pub kind: ActivityKind,
    pub summary: String,
    pub text: Option<String>,
    pub parent_call_id: Option<String>,
    pub call: Option<CallFacts>,
    pub detail: Option<CallDetail>,
}

impl ActivityPart {
    pub fn plain(kind: ActivityKind, summary: String) -> Self {
        Self { kind, summary, text: None, parent_call_id: None, call: None, detail: None }
    }

    /// EAC-FR-BAQS: a message, with its text where the summary does not hold
    /// all of it.
    pub fn message(text: &str) -> Self {
        let summary = super::activity::summary_line(text);
        let whole = text.trim();
        let text = (whole != summary).then(|| {
            if whole.chars().count() <= LIMIT_MESSAGE_TEXT {
                return whole.to_string();
            }
            let kept: String = whole.chars().take(LIMIT_MESSAGE_TEXT - 1).collect();
            format!("{kept}…")
        });
        Self { text, ..Self::plain(ActivityKind::Message, summary) }
    }

    pub fn with_call(mut self, call: CallFacts, detail: CallDetail) -> Self {
        self.call = Some(call);
        self.detail = (!detail.is_empty()).then_some(detail);
        self
    }
}

/// EAC-FR-29: every text of a decoded event through `mask`.
///
/// The line was masked before it was decoded. A text inside it can hold a
/// spelling of a secret that only shows once the escapes of JSON are gone, so
/// the decoded texts are masked too, before anything reads or cuts them.
pub fn masked(value: Value, mask: super::activity::TextFilter<'_>) -> Value {
    match value {
        Value::String(text) => Value::String(mask(&text)),
        Value::Array(items) => {
            Value::Array(items.into_iter().map(|item| masked(item, mask)).collect())
        }
        Value::Object(fields) => {
            Value::Object(fields.into_iter().map(|(key, item)| (key, masked(item, mask))).collect())
        }
        other => other,
    }
}

/// EAC-FR-MMBY: `text` with each path inside `directory` relative to it, and
/// the directory itself as `.`.
///
/// A place counts only where a path starts there. The same characters inside a
/// longer path name another directory.
pub fn relative_to(text: &str, directory: &str) -> String {
    let directory = directory.trim_end_matches('/');
    if directory.is_empty() {
        return text.to_string();
    }
    let in_a_path = |c: char| c.is_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '~' | '}');
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(directory) {
        let (before, found) = rest.split_at(at);
        let after = &found[directory.len()..];
        let last = before.chars().last().or_else(|| out.chars().last());
        out.push_str(before);
        let inside = after.strip_prefix('/');
        let whole = after.chars().next().is_none_or(|c| !in_a_path(c));
        rest = if last.is_some_and(in_a_path) || (inside.is_none() && !whole) {
            out.push_str(directory);
            after
        } else {
            match inside.filter(|inside| inside.chars().next().is_some_and(in_a_path)) {
                Some(inside) => inside,
                None => {
                    out.push('.');
                    after
                }
            }
        };
    }
    out.push_str(rest);
    out
}

/// The command without a `cd <directory> &&` at its start. The directory of a
/// call says little to a reader, and it hides the command in a narrow row.
pub fn without_leading_cd(command: &str) -> &str {
    let trimmed = command.trim_start();
    let Some(rest) = trimmed.strip_prefix("cd ") else { return trimmed };
    // A quoted directory can hold the separator, so it is passed over first.
    let from = match rest.chars().next() {
        Some(quote @ ('"' | '\'')) => match rest[1..].find(quote) {
            Some(end) => end + 2,
            None => return trimmed,
        },
        _ => 0,
    };
    let Some(at) = rest[from..].find(['&', ';', '\n', '|']).map(|at| at + from) else {
        return trimmed;
    };
    let after = match rest[at..].strip_prefix("&&") {
        Some(after) => after,
        None if rest[at..].starts_with([';', '\n']) => &rest[at + 1..],
        // `cd a || b` and `cd a & b` are no change of directory before a command.
        None => return trimmed,
    };
    let after = after.trim_start();
    if after.is_empty() {
        trimmed
    } else {
        after
    }
}

#[cfg(test)]
#[path = "call_tests.rs"]
mod tests;
