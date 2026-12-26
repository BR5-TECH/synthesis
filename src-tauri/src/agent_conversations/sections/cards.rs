//! The attachments of the Dashboard conversation as the agent reads them: the
//! step of a diagram that a comment is about (AGC-FR-WWPC), and the decision cards
//! that a comment shows (CMS-FR-LHGM).

use super::*;

/// AGC-FR-WWPC: the line of a proposed edit with the step that the comment names.
pub(in crate::agent_conversations) fn with_step(
    line: String,
    step: Option<&comments::HunkStep>,
) -> String {
    let Some(step) = step else { return line };
    let line = line.strip_suffix(']').unwrap_or(&line);
    format!("{line} — about its step {}: \"{}\"]", step.id, step.label)
}

/// CMS-FR-LHGM: the inbox items of the cards. What the author decided about them is
/// in the topics and in the inbox.
pub(in crate::agent_conversations) fn decision_cards_line(
    items: &[comments::DecisionCardItem],
) -> String {
    let named: Vec<String> =
        items.iter().map(|i| format!("\"{}\" (inbox item {})", i.title, i.inbox_id)).collect();
    format!("[showed the author the decision cards: {}]", named.join(", "))
}
