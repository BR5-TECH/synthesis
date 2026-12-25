//! FTL-FR-ALIA, FTL-FR-HDGD: `read_factory_brief`, and `propose_focus`, which
//! records one focus proposal and appends one comment with its reason. The
//! author accepts or rejects it on its card (`FBR-factory-brief.md`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::queue::{portable, Turn};
use super::reads::{read_tool, Base};
use super::refusal::FactoryToolRefusal;
use super::*;
use crate::agent_conversations::{ConversationOrigin, OwnedRoots};
use crate::comments::Participant;
use crate::factory::brief::model::FactoryBrief;
use crate::factory::brief::ops::{get_brief_impl, record_focus_proposal};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::snapshot::Snapshot;
#[cfg(test)]
use crate::logging::LogBuffer;
use crate::logging::{LogSink, BUFFER};
use crate::project_settings::factory_settings::{focus_ok, Focus, MAX_FOCUS_ITEMS};

/// FTL contract surface: `read_factory_brief` arguments.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReadFactoryBriefArgs {
    #[serde(default)]
    pub since: Option<String>,
}

/// FTL-FR-ALIA: the brief of the author. A call never marks it as seen.
fn read_brief<R: Runtime>(
    app: &AppHandle<R>,
    args: ReadFactoryBriefArgs,
) -> Result<FactoryBrief, FactoryToolRefusal> {
    crate::factory::settings::project_root(app).map_err(|_| FactoryToolRefusal::no_project())?;
    let since = args.since.as_deref().map(str::trim).filter(|s| !s.is_empty());
    get_brief_impl(app, &BUFFER, &LiveEffects, since).map_err(|e| FactoryToolRefusal::failed(&e))
}

read_tool!(
    ReadFactoryBriefTool,
    READ_FACTORY_BRIEF,
    READ_FACTORY_BRIEF_DESCRIPTION,
    ReadFactoryBriefArgs,
    FactoryBrief,
    serde_json::json!({
        "type": "object",
        "properties": {
            "since": { "type": "string", "description": "A date as YYYY-MM-DD. The changes after it are returned. Leave it out for the last visit of the author." },
        },
    }),
    read_brief
);

/// FTL contract surface: `propose_focus` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct ProposeFocusArgs {
    pub reason: String,
    pub text: String,
    #[serde(default)]
    pub item_ids: Vec<String>,
}

/// FTL contract surface: `{ proposed: true, proposal_id }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProposeFocusOutput {
    pub proposed: bool,
    pub proposal_id: String,
}

/// `propose_focus` (FTL-FR-HDGD).
pub struct ProposeFocusTool<R: Runtime> {
    turn: Turn<R>,
    proposed: Arc<AtomicBool>,
}

impl<R: Runtime> ProposeFocusTool<R>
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
        ProposeFocusTool { turn, proposed }
    }

    pub fn run(&self, args: ProposeFocusArgs) -> Result<ProposeFocusOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.propose(args);
        log_outcome(&self.turn.app, self.turn.buffer, PROPOSE_FOCUS, started, &outcome);
        outcome
    }

    fn propose(&self, args: ProposeFocusArgs) -> Result<ProposeFocusOutput, FactoryToolRefusal> {
        let app = &self.turn.app;
        crate::factory::settings::project_root(app)
            .map_err(|_| FactoryToolRefusal::no_project())?;
        let reason = args.reason.trim();
        if reason.is_empty() {
            return Err(FactoryToolRefusal::blank_reason());
        }
        let mut item_ids: Vec<String> = Vec::new();
        for id in args.item_ids.iter().map(|id| id.trim().to_string()) {
            if !item_ids.contains(&id) {
                item_ids.push(id);
            }
        }
        let snapshot =
            Snapshot::take(app, &LiveEffects).map_err(|e| FactoryToolRefusal::failed(&e))?;
        let known = item_ids.iter().all(|id| snapshot.plan.item(id).is_some());
        if !known || item_ids.len() > MAX_FOCUS_ITEMS {
            return Err(FactoryToolRefusal::bad_focus_items());
        }
        let focus = Focus { text: args.text.trim().to_string(), item_ids };
        if !focus_ok(&focus) {
            return Err(FactoryToolRefusal::focus_too_long());
        }
        let unavailable =
            || FactoryToolRefusal::failed(&crate::factory::FactoryError::state_unavailable());
        // The comment comes first, so the card of the proposal always has one.
        let comment_id = crate::notes::new_note_id();
        self.turn
            .append_with(comment_id.clone(), reason.to_string(), Vec::new())
            .map_err(|_| unavailable())?;
        let proposal_id =
            record_focus_proposal(app, self.turn.buffer, focus, &self.turn.agent_id(), &comment_id)
                .map_err(|e| FactoryToolRefusal::failed(&e))?;
        self.proposed.store(true, Ordering::SeqCst);
        Ok(ProposeFocusOutput { proposed: true, proposal_id })
    }
}

portable!(
    ProposeFocusTool,
    PROPOSE_FOCUS,
    PROPOSE_FOCUS_DESCRIPTION,
    ProposeFocusArgs,
    ProposeFocusOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "reason": { "type": "string", "description": "Why this should be the focus now, in words the author can check." },
            "text": { "type": "string", "description": "The goals of the next days in one or two sentences, 500 characters at most." },
            "item_ids": {
                "type": "array",
                "items": { "type": "string" },
                "maxItems": MAX_FOCUS_ITEMS,
                "description": "The ids of the plan items that the focus is about.",
            },
        },
        "required": ["reason", "text"],
    })
);
