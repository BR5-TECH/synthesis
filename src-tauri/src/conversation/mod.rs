//! The Dashboard conversation: its topics (`TPL-conversation-topics.md`), and the
//! record of the author's decisions with the timeline
//! (`CTL-conversation-timeline.md`).
//!
//! A topic and a decision entry are lines of two append-only logs beside the
//! comments, in the repository machine store. They are help and no gate: a line
//! that can not be written never delays or refuses an answer or a decision.

pub mod answering;
pub mod commands;
pub mod decisions;
pub mod digest;
pub mod edits;
pub mod groups;
pub mod labels;
pub mod notices;
pub mod pages;
pub mod standing;
mod subjects;
pub mod timeline;
pub mod topics;
pub mod turn_topics;
pub mod work;

#[cfg(test)]
mod tests;

pub use decisions::{
    record_author_decision, record_undo, Decided, DecisionContext, DecisionKind, DecisionOutcome,
    DecisionSubject, Place, SubjectKind,
};

/// Append one line to a log of this module.
fn append_line(
    root: &crate::fs::RootFs,
    log: &str,
    line: &impl serde::Serialize,
) -> Result<(), String> {
    let path = log_path(root, log)?;
    let line = serde_json::to_string(line).map_err(|e| format!("could not encode a line: {e}"))?;
    root.append_lines(&path, &[line]).map_err(|e| e.to_string())
}

fn log_path(root: &crate::fs::RootFs, log: &str) -> Result<std::path::PathBuf, String> {
    crate::fs::resolve_under(root, format!("{}/{log}", crate::repository_store::COMMENTS_DIRNAME))
        .map_err(|e| e.to_string())
}

/// The lines of a log. A line that can not be read is skipped.
fn read_lines<T: serde::de::DeserializeOwned>(root: &crate::fs::RootFs, log: &str) -> Vec<T> {
    let text = log_path(root, log).ok().and_then(|path| root.read_text(&path).ok());
    text.unwrap_or_default().lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}
