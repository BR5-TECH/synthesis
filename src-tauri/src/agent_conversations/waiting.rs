//! APS-FR-QVWX: what waits for the author in a discussion, as the text that a
//! turn on it reads: the open proposal with its edits, the plan rows, and the
//! question set.

use super::*;

pub(crate) fn waiting_text(roots: Roots<'_>, discussion: &Discussion) -> String {
    let bound = DocumentBudget::default_window().history_bound_chars();
    let state = discussion_history_with_status(roots, discussion, "", bound).state;
    let mut text = state.map(|section| section.body).unwrap_or_default();
    if let Some(rows) = map_context::proposal_state_text(roots, discussion) {
        text.push_str(&rows);
    }
    text
}
