//! Whether a comment still holds a decision that waits for the author
//! (TPL-FR-TLWQ). Each kind of proposal keeps its own state, and this module only
//! reads it.

use std::cell::OnceCell;
use std::collections::HashSet;

use tauri::{AppHandle, Runtime};

use super::decisions::{DecisionEntry, DecisionKind};
use crate::agent_conversations::Roots;
use crate::comments::{Attachment, Comment, DecisionCardItem, Discussion};

/// What the Factory holds for the author now. Each part is read one time, and only
/// where a comment needs it: a topic can have thousands of comments.
struct Factory<'a, R: Runtime> {
    app: &'a AppHandle<R>,
    inbox: OnceCell<HashSet<String>>,
    proposals: OnceCell<HashSet<String>>,
}

impl<R: Runtime> Factory<'_, R> {
    /// Whether an item is in the inbox.
    fn is_in_inbox(&self, id: &str) -> bool {
        let read = || {
            let effects = &crate::factory::orchestrator::effects::LiveEffects;
            crate::factory::inbox::ops::list_impl(self.app, &crate::logging::BUFFER, effects)
                .unwrap_or_default()
                .into_iter()
                .map(|item| item.id)
                .collect()
        };
        self.inbox.get_or_init(read).contains(id)
    }

    /// Whether a queue or a focus proposal of this comment waits.
    fn has_proposal_of(&self, comment_id: &str) -> bool {
        use crate::factory::orchestrator::store::{home, load};
        let read = || {
            let Ok(state) = home(self.app).and_then(|home| load(&home)) else {
                return HashSet::new();
            };
            let queue = state.queue_proposals.into_iter().map(|p| p.comment_ref);
            queue.chain(state.focus_proposal.map(|p| p.comment_ref)).collect()
        };
        self.proposals.get_or_init(read).contains(comment_id)
    }
}

/// Whether a decision card still waits: no entry decided its item, and the item
/// is in the inbox.
fn card_waits<R: Runtime>(
    factory: &Factory<'_, R>,
    items: &[DecisionCardItem],
    entries: &[DecisionEntry],
) -> bool {
    let decided = |id: &str| entries.iter().any(|e| e.inbox_id.as_deref() == Some(id));
    items.iter().any(|item| !decided(&item.inbox_id) && factory.is_in_inbox(&item.inbox_id))
}

fn attachment_waits<R: Runtime>(
    factory: &Factory<'_, R>,
    roots: Roots<'_>,
    discussion: &Discussion,
    comment: &Comment,
    attachment: &Attachment,
    entries: &[DecisionEntry],
) -> bool {
    match attachment {
        Attachment::DecisionCards { items } => card_waits(factory, items, entries),
        Attachment::PromptProposal { proposal_id, artifact_id, .. } => {
            crate::prompt_proposals::pending_for(roots.worktree, artifact_id)
                .is_some_and(|p| p.id == *proposal_id)
        }
        Attachment::Proposal { proposal_id, draft_id, .. } => {
            crate::draft_proposals::pending_for(roots.synthesis, draft_id)
                .is_some_and(|p| p.id == *proposal_id)
        }
        Attachment::ChangeProposal { proposal_id, stream_id, change, .. } => {
            crate::change_proposals::pending_change_proposal(roots.store, stream_id, change)
                .is_some_and(|p| p.id == *proposal_id)
        }
        Attachment::ChangeActionRequest { request_id, stream_id, change, .. } => {
            crate::change_action_requests::pending_request(roots.store, stream_id, change)
                .is_some_and(|r| r.id == *request_id)
        }
        Attachment::MapPlanProposal { proposal_id, .. } => {
            use crate::map_plan::RowState;
            crate::map_plan::proposals_in(roots.store, &discussion.id)
                .iter()
                .filter(|p| p.id == *proposal_id)
                .any(|p| p.rows.iter().any(|row| row.state == RowState::Waiting))
        }
        // The card holds no status, so the start that came after it answers it.
        Attachment::RunStartProposal { .. } => !entries.iter().any(|e| {
            matches!(e.kind, DecisionKind::Start | DecisionKind::Go) && e.at >= comment.created_at
        }),
        _ => false,
    }
}

/// TPL-FR-TLWQ: whether one of `comments` holds a decision that waits.
pub fn any_waits<R: Runtime>(
    app: &AppHandle<R>,
    roots: Roots<'_>,
    discussion: &Discussion,
    comments: &[&Comment],
    entries: &[DecisionEntry],
) -> bool {
    let factory = Factory { app, inbox: OnceCell::new(), proposals: OnceCell::new() };
    comments.iter().any(|comment| {
        let waits = |a| attachment_waits(&factory, roots, discussion, comment, a, entries);
        comment.attachments.iter().any(waits)
            || (crate::conversation::labels::labels_comments(&comment.author)
                && factory.has_proposal_of(&comment.id))
    })
}
