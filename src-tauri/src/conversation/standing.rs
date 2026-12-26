//! Whether a comment still holds a decision that waits for the author
//! (TPL-FR-TLWQ). Each kind of proposal keeps its own state, and this module only
//! reads it.

use tauri::{AppHandle, Runtime};

use super::decisions::{DecisionEntry, DecisionKind};
use crate::agent_conversations::Roots;
use crate::comments::{Attachment, Comment, DecisionCardItem, Discussion};

/// Whether a decision card still waits: no entry decided its item, and the item
/// is in the inbox.
fn card_waits<R: Runtime>(
    app: &AppHandle<R>,
    items: &[DecisionCardItem],
    entries: &[DecisionEntry],
) -> bool {
    let decided = |id: &str| entries.iter().any(|e| e.inbox_id.as_deref() == Some(id));
    let left: Vec<&str> =
        items.iter().map(|i| i.inbox_id.as_str()).filter(|id| !decided(id)).collect();
    if left.is_empty() {
        return false;
    }
    let effects = &crate::factory::orchestrator::effects::LiveEffects;
    let inbox = crate::factory::inbox::ops::list_impl(app, &crate::logging::BUFFER, effects)
        .unwrap_or_default();
    inbox.iter().any(|item| left.contains(&item.id.as_str()))
}

/// Whether a queue or a focus proposal of this comment waits.
fn factory_proposal_waits<R: Runtime>(app: &AppHandle<R>, comment_id: &str) -> bool {
    use crate::factory::orchestrator::store::{home, load};
    home(app).and_then(|home| load(&home)).is_ok_and(|state| {
        state.queue_proposals.iter().any(|p| p.comment_ref == comment_id)
            || state.focus_proposal.is_some_and(|p| p.comment_ref == comment_id)
    })
}

fn attachment_waits<R: Runtime>(
    app: &AppHandle<R>,
    roots: Roots<'_>,
    discussion: &Discussion,
    comment: &Comment,
    attachment: &Attachment,
    entries: &[DecisionEntry],
) -> bool {
    match attachment {
        Attachment::DecisionCards { items } => card_waits(app, items, entries),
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
    comments.iter().any(|comment| {
        let waits = |a| attachment_waits(app, roots, discussion, comment, a, entries);
        comment.attachments.iter().any(waits)
            || (crate::conversation::labels::labels_comments(&comment.author)
                && factory_proposal_waits(app, &comment.id))
    })
}
