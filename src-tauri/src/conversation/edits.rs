//! The entry of a decision about edits of a file (CTL-FR-JIAA `edits`), for each
//! store that holds such a proposal.

use tauri::{AppHandle, Runtime};

use super::decisions::{
    counted, record_author_decision, record_undo, Decided, DecisionKind, DecisionSubject,
};
use super::Place;

/// One act of the author on the edits of one proposal.
pub struct EditsDecided<'a> {
    pub subject: DecisionSubject,
    pub accepted: bool,
    /// How many edits the act decided, or `None` for all that waited.
    pub count: Option<usize>,
    /// The discussion and the comment that hold the proposal.
    pub asked_in: (&'a str, &'a str),
    pub place: Place,
}

/// CTL-FR-YXNG, CTL-FR-BIEO: one entry with the count of the edits that were
/// decided. An act that decided none writes no entry.
pub fn record_edits<R: Runtime>(app: &AppHandle<R>, edits: EditsDecided<'_>) {
    if edits.count == Some(0) {
        return;
    }
    let verb = if edits.accepted { "accepted" } else { "rejected" };
    let what = match edits.count {
        Some(count) => counted(count, "edit"),
        None => "the edits".to_string(),
    };
    let words = format!("You {verb} {what} in {}", edits.subject.name);
    let decided = Decided::new(DecisionKind::Edits, edits.subject, words, edits.place)
        .refused_if(!edits.accepted)
        .asked_in(edits.asked_in.0, edits.asked_in.1);
    record_author_decision(app, decided);
}

/// CTL-FR-AXKT: the author took the last acceptance of edits in a file back.
pub fn record_edits_undone<R: Runtime>(
    app: &AppHandle<R>,
    path: &str,
    count: usize,
    place: impl Into<Place>,
) {
    let file = DecisionSubject::file(path);
    let words = format!("You took back {} in {}", counted(count, "edit"), file.name);
    record_undo(app, DecisionKind::Edits, path, &words, place);
}

/// How many edits a batch accepted: the ones before the edit that stopped it.
pub fn accepted_in_batch(hunk_ids: &[String], stopped_at: Option<&str>) -> usize {
    let stopped = stopped_at.and_then(|at| hunk_ids.iter().position(|id| id == at));
    stopped.unwrap_or(hunk_ids.len())
}
