//! FTL-FR-NQVI, FTL-FR-UOWA: `revise_follow_up`, which replaces the text of a
//! follow-up that waits for the author. The author reads the new text and
//! decides, so the tool accepts nothing.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::queue::portable;
use super::refusal::FactoryToolRefusal;
use super::*;
use crate::factory::maintainer::model::ActionCause;
use crate::logging::{LogSink, BUFFER};
use crate::tools::author_tools::FOLLOW_UP_TITLE_LIMIT;
use crate::tools::follow_up_text::{checked_text, with_parts, FollowUpParts};

#[derive(Debug, Clone, Deserialize)]
pub struct ReviseFollowUpArgs {
    pub run_id: String,
    pub follow_up_id: String,
    pub title: String,
    #[serde(flatten)]
    pub parts: FollowUpParts,
}

/// FTL contract surface: `{ revised: true }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReviseFollowUpOutput {
    pub revised: bool,
}

pub struct ReviseFollowUpTool<R: Runtime> {
    app: AppHandle<R>,
    cause: Option<ActionCause>,
}

impl<R: Runtime> ReviseFollowUpTool<R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    /// TLC-FR-15: bound to the cause of one turn.
    pub fn new(app: AppHandle<R>, cause: Option<ActionCause>) -> Self {
        Self { app, cause }
    }

    pub fn run(
        &self,
        args: ReviseFollowUpArgs,
    ) -> Result<ReviseFollowUpOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.revise(args);
        log_outcome(&self.app, &BUFFER, REVISE_FOLLOW_UP, started, &outcome);
        outcome
    }

    fn revise(&self, args: ReviseFollowUpArgs) -> Result<ReviseFollowUpOutput, FactoryToolRefusal> {
        let app = &self.app;
        // FTL-FR-NQVI: only a message of the author asks for another text.
        if self.cause != Some(ActionCause::Author) {
            return Err(FactoryToolRefusal::not_asked());
        }
        crate::factory::settings::project_root(app)
            .map_err(|_| FactoryToolRefusal::no_project())?;
        let title = checked_text("title", &args.title, FOLLOW_UP_TITLE_LIMIT, false);
        let text = args.parts.task_text();
        let (title, text) =
            title.and_then(|t| Ok((t, text?))).map_err(FactoryToolRefusal::bad_follow_up)?;
        let (run_id, id) = (args.run_id.trim(), args.follow_up_id.trim());
        crate::graduation::revise_follow_up(app, run_id, id, title, text)
            .map_err(|code| FactoryToolRefusal::of_follow_up(&code))?;
        Ok(ReviseFollowUpOutput { revised: true })
    }
}

portable!(
    ReviseFollowUpTool,
    REVISE_FOLLOW_UP,
    REVISE_FOLLOW_UP_DESCRIPTION,
    ReviseFollowUpArgs,
    ReviseFollowUpOutput,
    serde_json::json!({
        "type": "object",
        "properties": with_parts(serde_json::json!({
            "run_id": { "type": "string", "description": "The id of the run that proposed the follow-up." },
            "follow_up_id": { "type": "string", "description": "The id of the follow-up, for example `f1`." },
            "title": { "type": "string", "maxLength": FOLLOW_UP_TITLE_LIMIT, "description": "The name of the result, starting with a verb." },
        })),
        "required": ["run_id", "follow_up_id", "title", "deliverable", "context", "requirements", "acceptance_checks"],
    })
);
