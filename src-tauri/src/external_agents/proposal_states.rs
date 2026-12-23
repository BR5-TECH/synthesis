//! What the author decided about each proposal of a comment (XDT-FR-PYXP,
//! XDT-FR-YMRU, XDT-FR-NJWT).

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::agent_conversations::OwnedRoots;
use crate::comments::{Attachment, Comment, Discussion};
use crate::factory::orchestrator::model::ItemStatus;
use crate::factory::orchestrator::{effects::LiveEffects, snapshot::Snapshot};
use crate::logging::LogSink;

/// XDT-FR-PYXP: where a proposal stands, over every kind of proposal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    Waiting,
    Accepted,
    Rejected,
    /// The author accepted a part of it.
    Mixed,
    /// It takes no decision more.
    Closed,
}

/// XDT contract surface: one proposal of a comment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProposalView {
    pub kind: &'static str,
    pub id: String,
    pub state: Standing,
}

/// The standing of a proposal that has parts: how many wait, and how many the
/// author accepted and rejected.
fn of_parts(waiting: usize, accepted: usize, rejected: usize) -> Standing {
    match (waiting, accepted, rejected) {
        (1.., _, _) => Standing::Waiting,
        (_, 1.., 0) => Standing::Accepted,
        (_, 0, 1..) => Standing::Rejected,
        (_, 0, 0) => Standing::Closed,
        _ => Standing::Mixed,
    }
}

/// The standing of a proposal that the author decides whole.
fn of_word(state: &str) -> Standing {
    match state {
        "pending" => Standing::Waiting,
        "accepted" | "started" => Standing::Accepted,
        "rejected" | "declined" => Standing::Rejected,
        _ => Standing::Closed,
    }
}

/// The proposals and the other attachments of the comments of one discussion.
/// The Factory state is read one time, and only where a comment needs it.
pub struct Standings<'a, R: Runtime> {
    app: &'a AppHandle<R>,
    roots: &'a OwnedRoots,
    discussion: &'a Discussion,
    factory: Option<Snapshot>,
}

impl<'a, R: Runtime> Standings<'a, R>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    pub fn of(app: &'a AppHandle<R>, roots: &'a OwnedRoots, discussion: &'a Discussion) -> Self {
        let factory =
            discussion.target.factory_owner().and_then(|_| Snapshot::take(app, &LiveEffects).ok());
        Standings { app, roots, discussion, factory }
    }

    /// XDT-FR-IECV, XDT-FR-NJWT: the proposals of a comment, and the kinds of
    /// its other attachments.
    pub fn read(&self, comment: &Comment) -> (Vec<ProposalView>, Vec<String>) {
        let mut proposals = Vec::new();
        let mut others = Vec::new();
        for attachment in &comment.attachments {
            match self.proposal(comment, attachment) {
                Some(view) => proposals.push(view),
                None => others.push(kind_of(attachment)),
            }
        }
        // XDT-FR-YMRU: a queue proposal names its comment, and not the reverse.
        let store = self.factory.as_ref().map(|snapshot| &snapshot.store);
        let queue = |id: &str, state| ProposalView { kind: "queue_change", id: id.into(), state };
        let waiting = store.iter().flat_map(|s| &s.queue_proposals);
        proposals.extend(
            waiting
                .filter(|p| p.comment_ref == comment.id)
                .map(|p| queue(&p.id, Standing::Waiting)),
        );
        let decided = store.iter().flat_map(|s| &s.decided_proposals);
        proposals.extend(decided.filter(|p| p.comment_ref == comment.id).map(|p| {
            queue(&p.id, if p.accepted { Standing::Accepted } else { Standing::Rejected })
        }));
        (proposals, others)
    }

    fn proposal(&self, comment: &Comment, attachment: &Attachment) -> Option<ProposalView> {
        let OwnedRoots { synthesis, store, .. } = self.roots;
        let view = |kind, id: &str, state: Option<Standing>| {
            Some(ProposalView {
                kind,
                id: id.to_string(),
                state: state.unwrap_or(Standing::Closed),
            })
        };
        match attachment {
            Attachment::Proposal { proposal_id: id, .. } => {
                let found = crate::draft_proposals::find_proposal(synthesis, id);
                let state = found.map(|(_, p)| {
                    of_counts(p.state.as_str(), p.counts.accepted, p.counts.rejected)
                });
                view("change_edits", id, state)
            }
            Attachment::PromptProposal { proposal_id: id, .. } => {
                let found = crate::prompt_proposals::read_proposal(synthesis, id).ok();
                let state = found
                    .map(|p| of_counts(p.state.as_str(), p.counts.accepted, p.counts.rejected));
                view("file_edits", id, state)
            }
            Attachment::ChangeProposal { proposal_id: id, .. } => {
                let found = crate::change_proposals::read_change_proposal(store, id);
                let state = found
                    .map(|p| of_counts(p.state.as_str(), p.counts.accepted, p.counts.rejected));
                view("openspec_change_edits", id, state)
            }
            Attachment::NewDraftProposal { proposal_id: id, .. } => {
                let found = crate::new_draft_proposals::find(synthesis, id);
                view("new_change", id, found.map(|p| of_word(p.state.as_str())))
            }
            Attachment::NewChangeProposal { proposal_id: id, stream_id, change, .. } => {
                let all =
                    crate::new_change_proposals::list_proposals_impl(store, stream_id, change);
                let found = all.into_iter().find(|p| p.id == *id);
                view("new_openspec_change", id, found.map(|p| of_word(p.state.as_str())))
            }
            Attachment::ChangeActionRequest { request_id: id, stream_id, change, .. } => {
                let all =
                    crate::change_action_requests::list_requests_impl(store, stream_id, change);
                let found = all.into_iter().find(|r| r.id == *id);
                view("change_action", id, found.map(|r| of_word(r.state.as_str())))
            }
            Attachment::MapPlanProposal { proposal_id: id, .. } => {
                view("plan_changes", id, self.plan_state(id))
            }
            Attachment::RunStartProposal { item_ids } => {
                view("run_start", &comment.id, Some(self.start_state(item_ids)))
            }
            _ => None,
        }
    }

    fn plan_state(&self, id: &str) -> Option<Standing> {
        use crate::map_plan::RowState;
        let proposals = crate::map_plan::list_proposals(self.app, &self.discussion.id).ok()?;
        let proposal = proposals.into_iter().find(|p| p.id == id)?;
        let count = |state| proposal.rows.iter().filter(|row| row.state == state).count();
        let failed = count(RowState::Failed);
        Some(
            match of_parts(
                count(RowState::Waiting),
                count(RowState::Accepted),
                count(RowState::Rejected),
            ) {
                // An accepted row that the tracker refused is a part that is not done.
                Standing::Accepted if failed > 0 => Standing::Mixed,
                state => state,
            },
        )
    }

    /// XDT-FR-YMRU.
    fn start_state(&self, item_ids: &[String]) -> Standing {
        let state = self.factory.as_ref().map(|s| s.state(s.roles(self.app)));
        let items: Vec<_> = state.map(|state| state.items).unwrap_or_default();
        let ready = |id: &String| {
            items.iter().any(|item| item.item_id == *id && item.status == ItemStatus::Ready)
        };
        match item_ids.iter().all(ready) {
            true => Standing::Waiting,
            false => Standing::Closed,
        }
    }
}

/// The standing of a proposal with hunks: the state of its record, and what the
/// author accepted and rejected.
fn of_counts(state: &str, accepted: u32, rejected: u32) -> Standing {
    match of_word(state) {
        Standing::Waiting => Standing::Waiting,
        _ => of_parts(0, accepted as usize, rejected as usize),
    }
}

/// The kind of an attachment, as its record names it.
fn kind_of(attachment: &Attachment) -> String {
    serde_json::to_value(attachment)
        .ok()
        .and_then(|value| value.get("kind").and_then(|kind| kind.as_str()).map(str::to_string))
        .unwrap_or_else(|| "attachment".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // XDT-FR-NJWT: another attachment shows as its kind alone.
    #[test]
    fn another_attachment_shows_as_its_kind() {
        let picture = Attachment::Url {
            url: "https://example.com/a.png".into(),
            media_type: "image/png".into(),
            label: Some("A picture".into()),
        };
        assert_eq!(kind_of(&picture), "url");
        assert_eq!(kind_of(&Attachment::Synthesis), "synthesis");
    }

    // XDT-FR-PYXP: the state of a proposal from its parts and its record.
    #[test]
    fn a_proposal_stands_where_its_parts_stand() {
        use Standing::*;
        for (state, accepted, rejected, expected) in [
            ("pending", 1, 1, Waiting),
            ("accepted", 2, 0, Accepted),
            ("rejected", 0, 2, Rejected),
            ("accepted", 1, 1, Mixed),
            ("rejected", 0, 0, Closed),
        ] {
            assert_eq!(
                of_counts(state, accepted, rejected),
                expected,
                "{state} {accepted} {rejected}"
            );
        }
        for (word, expected) in [
            ("pending", Waiting),
            ("started", Accepted),
            ("declined", Rejected),
            ("withdrawn", Closed),
            ("failed", Closed),
        ] {
            assert_eq!(of_word(word), expected, "{word}");
        }
    }
}
