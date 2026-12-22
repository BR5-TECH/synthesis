//! FTL-FR-ESQL to FTL-FR-YRLM: `propose_run_start`. It names ready items in one
//! comment, and the card of that comment opens the batch decision, where the
//! author starts them. It starts nothing and writes no Factory state.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::queue::{portable, Turn};
use super::refusal::FactoryToolRefusal;
use super::*;
use crate::agent_conversations::{ConversationOrigin, OwnedRoots};
use crate::comments::{Attachment, Participant};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::model::ItemStatus;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::logging::{LogSink, BUFFER};

/// FTL-FR-PPBB: the most items of one call.
const MAX_ITEMS: usize = 20;

/// FTL contract surface: `propose_run_start` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct ProposeRunStartArgs {
    pub reason: String,
    pub item_ids: Vec<String>,
}

/// FTL contract surface: `{ proposed: true, item_ids }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProposeRunStartOutput {
    pub proposed: bool,
    pub item_ids: Vec<String>,
}

/// `propose_run_start` (FTL-FR-ESQL to FTL-FR-YRLM).
pub struct ProposeRunStartTool<R: Runtime> {
    turn: Turn<R>,
    proposed: Arc<AtomicBool>,
}

/// FTL-FR-PPBB, FTL-FR-OPKS: the named items in queue order, each one `ready`.
fn ready_items(snapshot: &Snapshot, named: &[String]) -> Result<Vec<String>, FactoryToolRefusal> {
    let wanted: HashSet<&str> = named.iter().map(|id| id.trim()).collect();
    if wanted.is_empty() || wanted.len() > MAX_ITEMS {
        return Err(FactoryToolRefusal::bad_items());
    }
    for id in named.iter().map(|id| id.trim()) {
        match snapshot.view.status(id) {
            Some(ItemStatus::Ready) => {}
            Some(status) => return Err(FactoryToolRefusal::not_ready(id, status.as_str())),
            None => return Err(FactoryToolRefusal::not_ready(id, "unknown")),
        }
    }
    let ready: Vec<String> =
        snapshot.view.order.iter().filter(|id| wanted.contains(id.as_str())).cloned().collect();
    // A feature has a status and is never `ready`, so each ready item has a
    // place in the queue order.
    Ok(ready)
}

impl<R: Runtime> ProposeRunStartTool<R>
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
        ProposeRunStartTool { turn, proposed }
    }

    pub fn run(
        &self,
        args: ProposeRunStartArgs,
    ) -> Result<ProposeRunStartOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.propose(args);
        log_outcome(&self.turn.app, self.turn.buffer, PROPOSE_RUN_START, started, &outcome);
        outcome
    }

    fn propose(
        &self,
        args: ProposeRunStartArgs,
    ) -> Result<ProposeRunStartOutput, FactoryToolRefusal> {
        let app = &self.turn.app;
        crate::factory::settings::project_root(app)
            .map_err(|_| FactoryToolRefusal::no_project())?;
        let reason = args.reason.trim();
        if reason.is_empty() {
            return Err(FactoryToolRefusal::blank_reason());
        }
        let snapshot =
            Snapshot::take(app, &LiveEffects).map_err(|e| FactoryToolRefusal::failed(&e))?;
        let item_ids = ready_items(&snapshot, &args.item_ids)?;
        let card = Attachment::RunStartProposal { item_ids: item_ids.clone() };
        self.turn
            .append_with(crate::notes::new_note_id(), reason.to_string(), vec![card])
            .map_err(|_| {
                FactoryToolRefusal::failed(&crate::factory::FactoryError::state_unavailable())
            })?;
        // CVL-FR-15, FTL-FR-YRLM: the turn ends on the call that posted it.
        self.proposed.store(true, Ordering::SeqCst);
        Ok(ProposeRunStartOutput { proposed: true, item_ids })
    }
}

portable!(
    ProposeRunStartTool,
    PROPOSE_RUN_START,
    PROPOSE_RUN_START_DESCRIPTION,
    ProposeRunStartArgs,
    ProposeRunStartOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "reason": { "type": "string", "description": "Why these items should start now, in words the author can check." },
            "item_ids": {
                "type": "array",
                "items": { "type": "string" },
                "minItems": 1,
                "maxItems": MAX_ITEMS,
                "description": "The ids of the items to start, each with the status `ready` in the Factory state.",
            },
        },
        "required": ["reason", "item_ids"],
    })
);
