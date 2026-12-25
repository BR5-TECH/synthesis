//! FTL-FR-HPOX to FTL-FR-RLUN: the tools of the Maintainer: the read of what a
//! run does now, and its actions. The limits of an action stand in
//! `crate::factory::maintainer::ops`, not in these tools.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::queue::portable;
use super::refusal::FactoryToolRefusal;
use super::*;
use crate::factory::maintainer::model::{ActionCause, ActionOutcome, MAX_ACTION_TEXT};
use crate::factory::maintainer::ops::{self, Done};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::ops_holds::MAX_HOLD_ITEMS;
use crate::factory::FactoryError;
use crate::graduation::RunActivity;
use crate::implementation_agents::SteeringMode;
use crate::logging::{LogSink, BUFFER};

/// FTL-FR-HPOX: how many rows a read answers.
const MAX_ROWS: usize = 100;

#[derive(Debug, Clone, Deserialize)]
pub struct ReadRunActivityArgs {
    pub run_id: String,
    #[serde(default)]
    pub pass: Option<u32>,
}

/// FTL-FR-HPOX, FTL-FR-UWSG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadRunActivityOutput {
    #[serde(flatten)]
    pub activity: RunActivity,
    /// How many older rows of the pass the answer leaves out.
    pub rows_left_out: usize,
    /// The tokens of the ended turns of the run.
    pub tokens: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MessageRunArgs {
    pub run_id: String,
    pub text: String,
    pub mode: SteeringMode,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RestartRunTurnArgs {
    pub run_id: String,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HoldItemArgs {
    pub item_id: String,
    pub until: Vec<String>,
    pub reason: String,
}

/// FTL contract surface: `{ done, actions_left }`. `done` is false for a
/// restart that stopped the turn and could not start it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActionOutput {
    pub done: bool,
    pub actions_left: Option<usize>,
}

impl From<Done> for ActionOutput {
    fn from(done: Done) -> Self {
        ActionOutput {
            done: done.action.outcome == ActionOutcome::Done,
            actions_left: done.actions_left,
        }
    }
}

/// `read_run_activity`.
pub struct ReadRunActivityTool<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> ReadRunActivityTool<R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    pub fn new(app: AppHandle<R>) -> Self {
        Self { app }
    }

    pub fn run(
        &self,
        args: ReadRunActivityArgs,
    ) -> Result<ReadRunActivityOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.read(args);
        log_outcome(&self.app, &BUFFER, READ_RUN_ACTIVITY, started, &outcome);
        outcome
    }

    fn read(&self, args: ReadRunActivityArgs) -> Result<ReadRunActivityOutput, FactoryToolRefusal> {
        let app = &self.app;
        let home = crate::factory::orchestrator::store::home(app)
            .map_err(|_| FactoryToolRefusal::no_project())?;
        let run = crate::graduation::load_run(app, args.run_id.trim())
            .map_err(|_| FactoryToolRefusal::unknown_run())?;
        let mut activity = crate::graduation::run_activity(app, &run, args.pass)
            .map_err(|_| FactoryToolRefusal::failed(&FactoryError::state_unavailable()))?;
        let rows_left_out = activity.rows.len().saturating_sub(MAX_ROWS);
        activity.rows.drain(..rows_left_out);
        let tokens = crate::factory::spend::ledger::read_records(&home)
            .iter()
            .filter(|r| r.run_id.as_deref() == Some(run.id.as_str()))
            .map(|r| r.input + r.output)
            .sum();
        Ok(ReadRunActivityOutput { activity, rows_left_out, tokens })
    }
}

/// The three actions share one form: the application, and the cause of the turn
/// (MNT-FR-CKVS).
macro_rules! action_tool {
    ($tool:ident, $name:expr, $args:ty, |$app:ident, $cause:ident, $given:ident| $act:expr) => {
        pub struct $tool<R: Runtime> {
            app: AppHandle<R>,
            cause: Option<ActionCause>,
        }

        impl<R: Runtime> $tool<R>
        where
            AppHandle<R>: LogSink + Clone + Send + 'static,
        {
            /// TLC-FR-15: bound to the cause of one turn.
            pub fn new(app: AppHandle<R>, cause: Option<ActionCause>) -> Self {
                Self { app, cause }
            }

            pub fn run(&self, $given: $args) -> Result<ActionOutput, FactoryToolRefusal> {
                let started = Instant::now();
                let ($app, $cause) = (&self.app, self.cause);
                let outcome: Result<Done, FactoryError> = $act;
                let outcome =
                    outcome.map(ActionOutput::from).map_err(|e| FactoryToolRefusal::of_action(&e));
                log_outcome(&self.app, &BUFFER, $name, started, &outcome);
                outcome
            }
        }
    };
}

action_tool!(MessageRunTool, MESSAGE_RUN, MessageRunArgs, |app, cause, args| {
    ops::message_factory_run(app, args.run_id.trim(), &args.text, args.mode, cause)
});
action_tool!(RestartRunTurnTool, RESTART_RUN_TURN, RestartRunTurnArgs, |app, cause, args| {
    ops::restart_factory_run_turn(app, args.run_id.trim(), &args.text, cause)
});
action_tool!(HoldItemTool, HOLD_ITEM, HoldItemArgs, |app, cause, args| {
    let until: Vec<String> = args.until.iter().map(|id| id.trim().to_string()).collect();
    ops::hold_factory_item(app, &LiveEffects, args.item_id.trim(), &until, &args.reason, cause)
});

portable!(
    ReadRunActivityTool,
    READ_RUN_ACTIVITY,
    READ_RUN_ACTIVITY_DESCRIPTION,
    ReadRunActivityArgs,
    ReadRunActivityOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string", "description": "The id of the run." },
            "pass": { "type": "integer", "minimum": 1, "description": "The pass to read. Leave it out for the pass that the run stands at." },
        },
        "required": ["run_id"],
    })
);

portable!(
    MessageRunTool,
    MESSAGE_RUN,
    MESSAGE_RUN_DESCRIPTION,
    MessageRunArgs,
    ActionOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string", "description": "The id of the run, whose work turn is live." },
            "text": { "type": "string", "maxLength": MAX_ACTION_TEXT, "description": "What the agent of the run must know, and what to do in another way. State facts, and no new scope." },
            "mode": { "type": "string", "enum": ["interrupt", "after_step"], "description": "`interrupt` asks the agent to stop what it does now. `after_step` lets it end its step first." },
        },
        "required": ["run_id", "text", "mode"],
    })
);

portable!(
    RestartRunTurnTool,
    RESTART_RUN_TURN,
    RESTART_RUN_TURN_DESCRIPTION,
    RestartRunTurnArgs,
    ActionOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string", "description": "The id of the run, whose turn is live." },
            "text": { "type": "string", "maxLength": MAX_ACTION_TEXT, "description": "What went wrong, and what the agent must do in another way." },
        },
        "required": ["run_id", "text"],
    })
);

portable!(
    HoldItemTool,
    HOLD_ITEM,
    HOLD_ITEM_DESCRIPTION,
    HoldItemArgs,
    ActionOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "item_id": { "type": "string", "description": "The id of the task, the defect, or the ad-hoc item to hold. It has not started." },
            "until": {
                "type": "array",
                "items": { "type": "string" },
                "minItems": 1,
                "maxItems": MAX_HOLD_ITEMS,
                "description": "The ids of the tasks or defects that must merge first.",
            },
            "reason": { "type": "string", "maxLength": MAX_ACTION_TEXT, "description": "Why the item must wait, in words the author can check." },
        },
        "required": ["item_id", "until", "reason"],
    })
);
