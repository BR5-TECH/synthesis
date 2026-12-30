//! The turn of the agent after the author decided on one of its cards
//! (`DCC-decision-cards.md` DCC-FR-BFIX, `FTL-factory-tools.md` FTL-FR-CWDG).
//!
//! The application writes one line with the words of the decision into the
//! Dashboard conversation, and the slot agent answers that line. The author does
//! not see the line, because the card shows the decision.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, Runtime};

use super::decisions::{find_discussion, DecisionEntry, DecisionKind, DecisionOutcome, Place};
use super::notices;
use crate::comments::{self, Comment, Discussion, Participant};
use crate::logging::{log_warn, Domain, BUFFER};

/// The start of the line. `src/text/factoryEvent.ts` holds the same words.
pub const DECIDED_LEAD: &str = "The author decided on a card of this conversation.";

/// DRF-FR-HAVS: the start of the comment for the end of a drift check.
/// `src/text/factoryEvent.ts` holds the same words.
pub const DRIFT_LEAD: &str = "A drift check that you started ended.";

/// MPR-FR-VVSF: the start of the follow-up of a plan proposal.
/// `src/text/factoryEvent.ts` holds the same words.
pub const FOLLOW_UP_LEAD: &str = "The author decided every row of the proposal.";

/// MPR-FR-VVSF: the two ends of the request to prepare changes again.
/// `src/text/factoryEvent.ts` holds the same words.
pub const REPREPARE_ENDS: [&str; 2] =
    ["and propose the change again.", "and propose the changes again."];

/// DCC-FR-OURQ: how long the first decision waits for the next ones.
#[cfg(not(test))]
const TOGETHER: Duration = Duration::from_secs(3);
#[cfg(test)]
const TOGETHER: Duration = Duration::ZERO;

/// DCC-FR-OURQ: the words of the decisions that wait, by their conversation.
static WAITING: Mutex<Option<HashMap<String, Vec<String>>>> = Mutex::new(None);

/// Add the words of a decision. Answers whether it is the first one that waits there.
fn wait_with(discussion_id: &str, words: &str) -> bool {
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    let of_this = waiting.get_or_insert_default().entry(discussion_id.to_string()).or_default();
    of_this.push(words.to_string());
    of_this.len() == 1
}

/// DCC-FR-BFIX: the words of a decision, with the reason of the author.
fn told(entry: &DecisionEntry) -> String {
    match entry.reason_line() {
        Some(reason) => format!("{}. The reason of the author: \"{reason}\"", entry.words),
        None => entry.words.clone(),
    }
}

/// The words that waited there, which wait no more.
fn take_waiting(discussion_id: &str) -> Vec<String> {
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    waiting.as_mut().and_then(|all| all.remove(discussion_id)).unwrap_or_default()
}

/// The line that asks for the answer. The words of an entry speak to the author,
/// and the agent reads about the author.
pub fn request_body(decisions: &[String]) -> String {
    let said = |words: &String| match words.strip_prefix("You ") {
        Some(rest) => format!("- The author {rest}"),
        None => format!("- {words}"),
    };
    let lines: Vec<String> = decisions.iter().map(said).collect();
    format!("{DECIDED_LEAD}\n\n{}", lines.join("\n"))
}

/// CMT-FR-QEVB: whether a comment is a line that the application wrote for the agent
/// alone: the opening line of the discussion, the line of a decided card, the end of a
/// drift check, or one of the two requests of a plan proposal.
pub fn is_for_agent_alone(comment: &Comment) -> bool {
    let by_app = matches!(&comment.author, Participant::Agent { agent_id, .. }
        if agent_id == comments::SYNTHESIS_AGENT_ID);
    crate::factory::discussions::is_opening_line(comment)
        || (by_app
            && ([DECIDED_LEAD, DRIFT_LEAD, FOLLOW_UP_LEAD]
                .iter()
                .any(|lead| comment.body.starts_with(lead))
                || REPREPARE_ENDS.iter().any(|end| comment.body.ends_with(end))))
}

/// DCC-FR-BFIX: whether the agent answers this decision. It is a decision on a card
/// that a comment of an agent holds in the Dashboard conversation: an inbox item, or
/// a proposal of the comment itself. The decision comment of edits and the answers
/// to a question set start their own turn.
pub fn wants_answer(entry: &DecisionEntry, discussion: &Discussion) -> bool {
    let on_card = entry.inbox_id.is_some()
        || matches!(entry.kind, DecisionKind::Queue | DecisionKind::Focus | DecisionKind::Resume);
    let has_own_turn = matches!(entry.kind, DecisionKind::Edits | DecisionKind::Topic);
    entry.discussion_id.as_deref() == Some(discussion.id.as_str())
        && entry.outcome != DecisionOutcome::Undone
        && on_card
        && !has_own_turn
        && holds_card(discussion, entry.comment_id.as_deref())
}

/// Whether this comment of the Dashboard conversation is one of an agent.
fn holds_card(discussion: &Discussion, comment_id: Option<&str>) -> bool {
    let is = |c: &Comment| {
        Some(c.id.as_str()) == comment_id && matches!(c.author, Participant::Agent { .. })
    };
    discussion.target.is_floor() && discussion.comments.iter().any(is)
}

/// DCC-FR-BFIX, MPR-FR-GOKE: whether the agent answers a Go at this place, so that
/// the rows that the Go accepts ask for no other answer.
pub fn answers_go<R: Runtime>(app: &AppHandle<R>, place: &Place) -> bool {
    let (Some(id), Some(_)) = (&place.discussion_id, &place.inbox_id) else { return false };
    let discussion = notices::roots_of(app).and_then(|r| find_discussion(r.borrowed(), id));
    discussion.is_some_and(|d| holds_card(&d, place.comment_id.as_deref()))
}

/// DCC-FR-BFIX, DCC-FR-OURQ: write the line and start the turn. It runs beside the
/// decision, so it never delays or refuses it (CTL-FR-LZIM).
pub fn answer_later<R: Runtime>(
    app: &AppHandle<R>,
    entry: &DecisionEntry,
    discussion: &Discussion,
) {
    if !wants_answer(entry, discussion) {
        return;
    }
    if !wait_with(&discussion.id, &told(entry)) {
        return;
    }
    let (app, id) = (app.clone(), discussion.id.clone());
    let work = move || {
        std::thread::sleep(TOGETHER);
        let body = request_body(&take_waiting(&id));
        let Some((thread, comment_id)) = write_request(&app, &id, body) else {
            log_warn(
                &app,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "the agent was not told about a decision",
                crate::log_fields! { "code" => "line_not_written" },
            );
            return;
        };
        // The outcome is logged by the dispatch.
        let _ =
            crate::factory::discussions::routing::dispatch_slot_turn(&app, &thread, &comment_id);
    };
    // A test reads the conversation right after the decision, so it runs in line there.
    #[cfg(test)]
    work();
    #[cfg(not(test))]
    drop(crate::project_scope::context::thread_spawn(work));
}

/// The line in the conversation, with the id of its comment.
pub fn write_request<R: Runtime>(
    app: &AppHandle<R>,
    discussion_id: &str,
    body: String,
) -> Option<(Discussion, String)> {
    let roots = notices::roots_of(app)?;
    let by = Participant::synthesis();
    let at = crate::notes::now_rfc3339();
    let comment_id = crate::notes::new_note_id();
    let thread = comments::append_agent_comment_with(
        &roots.store,
        comments::ThreadRef::factory_discussion(comments::FactorySurface::Floor, None),
        discussion_id,
        comment_id.clone(),
        body,
        Vec::new(),
        comments::Stamp { by: &by, at: &at },
    )
    .ok()?;
    comments::emit_discussion_changed(app, &thread);
    Some((thread, comment_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    // DCC-FR-OURQ: the decisions of one conversation wait together, and the first one
    // alone starts the turn. Another conversation has its own.
    #[test]
    fn decisions_wait_together_for_one_turn() {
        assert!(wait_with("together-1", "You approved A"));
        assert!(!wait_with("together-1", "You merged B"));
        assert!(wait_with("together-2", "Go"));
        let taken = take_waiting("together-1");
        assert_eq!(
            request_body(&taken),
            format!("{DECIDED_LEAD}\n\n- The author approved A\n- The author merged B")
        );
        assert!(wait_with("together-1", "You held C"), "the next one starts again");
        assert_eq!(take_waiting("together-1").len(), 1);
        assert_eq!(take_waiting("together-2"), ["Go"]);
    }
}
