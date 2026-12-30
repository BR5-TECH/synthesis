//! FTL-FR-JMPA: `show_work_queue`. It appends one comment that opens the
//! implementation queue (`IMQ-implementation-queue.md`). It changes no item.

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
use crate::logging::{LogSink, BUFFER};

/// `show_work_queue` arguments (FTL-FR-JMPA).
#[derive(Debug, Clone, Deserialize)]
pub struct ShowWorkQueueArgs {
    pub reason: String,
}

/// `{ shown }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShowWorkQueueOutput {
    pub shown: bool,
}

/// `show_work_queue` (FTL-FR-JMPA).
pub struct ShowWorkQueueTool<R: Runtime> {
    turn: Turn<R>,
    proposed: Arc<AtomicBool>,
}

impl<R: Runtime> ShowWorkQueueTool<R>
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
        ShowWorkQueueTool { turn, proposed }
    }

    pub fn run(&self, args: ShowWorkQueueArgs) -> Result<ShowWorkQueueOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.show(args);
        log_outcome(&self.turn.app, self.turn.buffer, SHOW_WORK_QUEUE, started, &outcome);
        outcome
    }

    fn show(&self, args: ShowWorkQueueArgs) -> Result<ShowWorkQueueOutput, FactoryToolRefusal> {
        crate::factory::settings::project_root(&self.turn.app)
            .map_err(|_| FactoryToolRefusal::no_project())?;
        let reason = args.reason.trim();
        if reason.is_empty() {
            return Err(FactoryToolRefusal::blank_reason());
        }
        self.turn
            .append_with(
                crate::notes::new_note_id(),
                reason.to_string(),
                vec![Attachment::WorkQueue],
            )
            .map_err(|_| {
                FactoryToolRefusal::failed(&crate::factory::FactoryError::state_unavailable())
            })?;
        // CVL-FR-15, FTL-FR-JMPA: the turn ends on the call that posted it.
        self.proposed.store(true, Ordering::SeqCst);
        Ok(ShowWorkQueueOutput { shown: true })
    }
}

portable!(
    ShowWorkQueueTool,
    SHOW_WORK_QUEUE,
    SHOW_WORK_QUEUE_DESCRIPTION,
    ShowWorkQueueArgs,
    ShowWorkQueueOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "reason": { "type": "string", "description": "Your short answer to the author, which is shown with the queue." },
        },
        "required": ["reason"],
    })
);
