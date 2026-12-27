//! FIN-FR-VEAF: the state of a request, from facts alone.

use super::model::{RequestState, Work};

/// What the state of a request rests on.
#[derive(Clone, Debug, Default)]
pub struct Facts<'a> {
    /// An input waits, or a turn runs in the thread.
    pub in_work: bool,
    pub failed: bool,
    pub questions: bool,
    /// A row of a plan proposal is waiting or failed.
    pub open_rows: bool,
    /// How many rows the author accepted and rejected.
    pub accepted: usize,
    pub rejected: usize,
    /// The author resolved the thread.
    pub resolved: bool,
    /// `None` where the plan cannot be read now.
    pub work: Option<&'a [Work]>,
}

pub fn state_of(facts: &Facts<'_>) -> RequestState {
    let work = facts.work.unwrap_or_default();
    // An accepted row whose work cannot be read now is not finished.
    let unread = facts.work.is_none() && facts.accepted > 0;
    let live = !facts.resolved;
    if facts.in_work {
        RequestState::InWork
    } else if facts.failed && live {
        RequestState::Failed
    } else if facts.questions && live {
        RequestState::NeedsAnswers
    } else if facts.open_rows && live || work.iter().any(|w| w.needs_go) {
        RequestState::WaitsForGo
    } else if unread || work.iter().any(|w| !w.finished) {
        RequestState::Planned
    } else if !work.is_empty() || facts.accepted > 0 {
        RequestState::Done
    } else if facts.resolved || facts.rejected > 0 {
        RequestState::Declined
    } else {
        RequestState::Answered
    }
}
