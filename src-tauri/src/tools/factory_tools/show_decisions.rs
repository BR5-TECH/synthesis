//! FTL-FR-BXFR to FTL-FR-CWDG: `show_decisions`. It shows items of the decision
//! inbox to the author as cards in one comment. It decides nothing, and it
//! changes no item.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::queue::{portable, Turn};
use super::refusal::FactoryToolRefusal;
use super::*;
use crate::agent_conversations::{ConversationOrigin, OwnedRoots};
use crate::comments::{Attachment, Comment, DecisionCardItem, Participant};
use crate::factory::inbox::model::InboxItem;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::go::model::GoScope;
use crate::logging::{LogSink, BUFFER};

/// FTL-FR-BXFR: the most items of one call.
const MAX_CARDS: usize = 3;

/// `show_decisions` arguments (FTL-FR-BXFR).
#[derive(Debug, Clone, Deserialize)]
pub struct ShowDecisionsArgs {
    pub reason: String,
    pub inbox_ids: Vec<String>,
}

/// `{ shown, inbox_ids, already_shown }`. `shown` is false where no item got a card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShowDecisionsOutput {
    pub shown: bool,
    pub inbox_ids: Vec<String>,
    /// FTL-FR-XSUR: the items whose card the author sees already.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub already_shown: Vec<String>,
}

/// `show_decisions` (FTL-FR-BXFR to FTL-FR-CWDG).
pub struct ShowDecisionsTool<R: Runtime> {
    turn: Turn<R>,
    proposed: Arc<AtomicBool>,
}

/// FTL-FR-PIQM: the named items in the given order, each with its title now.
/// An id that is named twice gives one card.
fn cards(
    inbox: &[InboxItem],
    named: &[String],
) -> Result<Vec<DecisionCardItem>, FactoryToolRefusal> {
    let mut ids: Vec<&str> = Vec::new();
    for id in named.iter().map(|id| id.trim()).filter(|id| !id.is_empty()) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() || ids.len() > MAX_CARDS {
        return Err(FactoryToolRefusal::bad_inbox_ids());
    }
    ids.into_iter()
        .map(|id| {
            let item = inbox.iter().find(|item| item.id == id);
            item.map(|item| DecisionCardItem {
                inbox_id: item.id.clone(),
                title: item.title.clone(),
            })
            .ok_or_else(|| FactoryToolRefusal::unknown_decision(id))
        })
        .collect()
}

/// FTL-FR-XSUR: whether a comment after the last message of the author holds the
/// card of this item: the card that the tool shows, or the proposal itself.
pub(super) fn is_shown(comments: &[Comment], item: &InboxItem) -> bool {
    let package = match item.go.as_ref().map(|go| &go.scope) {
        Some(GoScope::Package { proposal_id, .. }) => Some(proposal_id.as_str()),
        _ => None,
    };
    let proposal = package.or(item.proposal_ref.as_ref().map(|r| r.id.as_str()));
    comments
        .iter()
        .rev()
        .take_while(|c| matches!(c.author, Participant::Agent { .. }))
        .flat_map(|c| c.attachments.iter())
        .any(|a| match a {
            Attachment::DecisionCards { items } => items.iter().any(|i| i.inbox_id == item.id),
            Attachment::PromptProposal { proposal_id, .. }
            | Attachment::MapPlanProposal { proposal_id, .. } => proposal == Some(proposal_id),
            Attachment::DriftCheck { check_id, .. } => proposal == Some(check_id),
            _ => false,
        })
}

impl<R: Runtime> ShowDecisionsTool<R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    /// TLC-FR-15: bound to the conversation and the agent of one turn.
    pub fn new(
        app: AppHandle<R>,
        roots: OwnedRoots,
        origin: ConversationOrigin,
        author: Participant,
        proposed: Arc<AtomicBool>,
    ) -> Self {
        let turn = Turn { app, roots, origin, author, buffer: &BUFFER };
        ShowDecisionsTool { turn, proposed }
    }

    pub fn run(&self, args: ShowDecisionsArgs) -> Result<ShowDecisionsOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.show(args);
        log_outcome(&self.turn.app, self.turn.buffer, SHOW_DECISIONS, started, &outcome);
        outcome
    }

    fn show(&self, args: ShowDecisionsArgs) -> Result<ShowDecisionsOutput, FactoryToolRefusal> {
        let app = &self.turn.app;
        crate::factory::settings::project_root(app)
            .map_err(|_| FactoryToolRefusal::no_project())?;
        let reason = args.reason.trim();
        if reason.is_empty() {
            return Err(FactoryToolRefusal::blank_reason());
        }
        let inbox = crate::factory::inbox::ops::list_impl(app, self.turn.buffer, &LiveEffects)
            .map_err(|e| FactoryToolRefusal::failed(&e))?;
        let named = cards(&inbox, &args.inbox_ids)?;
        let comments = self.turn.comments();
        let (already, items): (Vec<_>, Vec<_>) = named.into_iter().partition(|card| {
            inbox.iter().any(|item| item.id == card.inbox_id && is_shown(&comments, item))
        });
        let ids = |cards: &[DecisionCardItem]| cards.iter().map(|c| c.inbox_id.clone()).collect();
        let (inbox_ids, already_shown): (Vec<String>, _) = (ids(&items), ids(&already));
        let attachments = match items.is_empty() {
            true => Vec::new(),
            false => vec![Attachment::DecisionCards { items }],
        };
        self.turn
            .append_with(crate::notes::new_note_id(), reason.to_string(), attachments)
            .map_err(|_| {
                FactoryToolRefusal::failed(&crate::factory::FactoryError::state_unavailable())
            })?;
        // CVL-FR-15, FTL-FR-PIQM: the turn ends on the call that posted it.
        self.proposed.store(true, Ordering::SeqCst);
        Ok(ShowDecisionsOutput { shown: !inbox_ids.is_empty(), inbox_ids, already_shown })
    }
}

portable!(
    ShowDecisionsTool,
    SHOW_DECISIONS,
    SHOW_DECISIONS_DESCRIPTION,
    ShowDecisionsArgs,
    ShowDecisionsOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "reason": { "type": "string", "description": "What the author decides and what you recommend, in words the author can check." },
            "inbox_ids": {
                "type": "array",
                "items": { "type": "string" },
                "minItems": 1,
                "maxItems": MAX_CARDS,
                "description": "The ids of the items to show, as `read_factory_inbox` returns them.",
            },
        },
        "required": ["reason", "inbox_ids"],
    })
);
