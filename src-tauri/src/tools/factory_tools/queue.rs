//! FTL-FR-JHGR to FTL-FR-VSGI: `propose_queue_change` and
//! `pause_factory_runs`. Each one is constructed per turn, with the origin of
//! the conversation and the agent participant, so the conversation that it
//! posts into is fixed before the model composes an argument (TLC-FR-15).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::refusal::FactoryToolRefusal;
use super::*;
use crate::agent_conversations::{ConversationOrigin, OwnedRoots};
use crate::comments::{self, Participant};
use crate::factory::maintainer::model::ActionCause;
use crate::factory::maintainer::ops::record_maintainer_pause;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::model::{PauseReason, QueueChange, QueuePreview, QueueStep};
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::flow_validation::model::{Kind, Priority};
use crate::logging::{LogBuffer, LogSink, BUFFER};

/// FOR-FR-BBHQ: one step of a queue change, as the model composes it. The
/// fields take the snake case of the contract and the camel case of the
/// desktop alike.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StepArg {
    Move {
        #[serde(alias = "itemId")]
        item_id: String,
        #[serde(alias = "containerId")]
        container_id: String,
    },
    AddEdge {
        from: String,
        to: String,
    },
    RemoveEdge {
        from: String,
        to: String,
    },
    SetPriority {
        #[serde(alias = "itemId")]
        item_id: String,
        priority: Priority,
    },
    SetRelease {
        #[serde(alias = "itemId")]
        item_id: String,
        #[serde(default)]
        release: Option<String>,
    },
}

impl From<StepArg> for QueueStep {
    fn from(step: StepArg) -> Self {
        match step {
            StepArg::Move { item_id, container_id } => QueueStep::Move { item_id, container_id },
            StepArg::AddEdge { from, to } => QueueStep::AddEdge { from, to },
            StepArg::RemoveEdge { from, to } => QueueStep::RemoveEdge { from, to },
            StepArg::SetPriority { item_id, priority } => {
                QueueStep::SetPriority { item_id, priority }
            }
            StepArg::SetRelease { item_id, release } => QueueStep::SetRelease { item_id, release },
        }
    }
}

/// FTL contract surface: `propose_queue_change` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct ProposeQueueChangeArgs {
    pub reason: String,
    pub steps: Vec<StepArg>,
}

/// FTL contract surface: `{ proposed: true, proposal_id }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProposeQueueChangeOutput {
    pub proposed: bool,
    pub proposal_id: String,
}

/// FTL contract surface: `pause_factory_runs` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct PauseFactoryRunsArgs {
    pub reason: String,
}

/// FTL contract surface: `{ paused: true }` or
/// `{ paused: true, already_paused: true }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PauseFactoryRunsOutput {
    pub paused: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub already_paused: bool,
}

/// What a per-turn tool is bound to.
#[derive(Clone)]
pub(super) struct Turn<R: Runtime> {
    pub(super) app: AppHandle<R>,
    pub(super) roots: OwnedRoots,
    pub(super) origin: ConversationOrigin,
    pub(super) author: Participant,
    pub(super) buffer: &'static LogBuffer,
}

impl<R: Runtime> Turn<R> {
    /// Append one comment of the agent to the conversation of the turn.
    fn append(&self, comment_id: String, body: String) -> Result<(), String> {
        self.append_with(comment_id, body, Vec::new())
    }

    /// The same, with the attachments of the comment.
    pub(super) fn append_with(
        &self,
        comment_id: String,
        body: String,
        attachments: Vec<comments::Attachment>,
    ) -> Result<(), String> {
        let thread = comments::locate_discussion_of(
            &self.roots.store,
            &self.origin.target,
            self.origin.discussion_id(),
        )
        .ok_or_else(|| comments::ERR_DISCUSSION_NOT_FOUND.to_string())?;
        let at = crate::notes::now_rfc3339();
        let appended = comments::append_agent_comment_with(
            &self.roots.store,
            thread.log_ref(),
            &thread.id,
            comment_id,
            body,
            attachments,
            comments::Stamp { by: &self.author, at: &at },
        )?;
        comments::emit_discussion_changed(&self.app, &appended);
        Ok(())
    }

    /// The comments of the discussion now, in order of time.
    pub(super) fn comments(&self) -> Vec<comments::Comment> {
        let (store, target) = (&self.roots.store, &self.origin.target);
        comments::locate_discussion_of(store, target, self.origin.discussion_id())
            .map(|thread| thread.comments)
            .unwrap_or_default()
    }

    pub(super) fn agent_id(&self) -> String {
        match &self.author {
            Participant::Agent { agent_id, .. } => agent_id.clone(),
            _ => String::new(),
        }
    }
}

/// FTL-FR-BGAJ: why a step is not valid, or `None`.
fn step_cause(snapshot: &Snapshot, step: &QueueStep) -> Option<&'static str> {
    if step.item_ids().iter().any(|id| snapshot.plan.item(id).is_none()) {
        return Some("the step names an item that the plan does not hold.");
    }
    if let QueueStep::SetRelease { item_id, release: Some(r) } = step {
        let kind = snapshot.plan.item(item_id).map(|i| i.kind);
        if !r.trim().is_empty() && !matches!(kind, Some(Kind::Milestone | Kind::Defect)) {
            return Some("a release is set only on a milestone or a defect.");
        }
    }
    None
}

/// FTL-FR-BGAJ: the preview of the whole change, or the invalid change
/// refusal of the first step that makes it not valid.
fn checked_preview(
    snapshot: &Snapshot,
    change: &QueueChange,
) -> Result<QueuePreview, FactoryToolRefusal> {
    for (at, step) in change.iter().enumerate() {
        if let Some(cause) = step_cause(snapshot, step) {
            return Err(FactoryToolRefusal::invalid_change(at + 1, cause));
        }
        if crate::factory::orchestrator::queue_change::preview(snapshot, &change[..=at].to_vec())
            .is_err()
        {
            return Err(FactoryToolRefusal::invalid_change(
                at + 1,
                "the plan that it makes is not valid, for example a dependency cycle.",
            ));
        }
    }
    crate::factory::orchestrator::queue_change::preview(snapshot, change)
        .map_err(|e| FactoryToolRefusal::failed(&e))
}

/// FTL-FR-MLYJ: the comment of the agent: the reason and the preview.
fn proposal_body(reason: &str, preview: &QueuePreview) -> String {
    let mut body = format!("{}\n\nI propose a change to the work queue.", reason.trim());
    body.push_str(&format!("\n\nNew order: {}.", preview.order.join(", ")));
    if !preview.added_overlaps.is_empty() {
        let overlaps: Vec<String> = preview
            .added_overlaps
            .iter()
            .map(|o| format!("{} and {}", o.items[0], o.items[1]))
            .collect();
        body.push_str(&format!("\n\nNew overlaps: {}.", overlaps.join("; ")));
    }
    body
}

/// `propose_queue_change` (FTL-FR-JHGR to FTL-FR-JQRI).
pub struct ProposeQueueChangeTool<R: Runtime> {
    turn: Turn<R>,
    proposed: Arc<AtomicBool>,
}

impl<R: Runtime> ProposeQueueChangeTool<R>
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
        ProposeQueueChangeTool { turn, proposed }
    }

    /// The same tool, reporting into `buffer`.
    #[cfg(test)]
    pub fn with_buffer(mut self, buffer: &'static LogBuffer) -> Self {
        self.turn.buffer = buffer;
        self
    }

    pub fn run(
        &self,
        args: ProposeQueueChangeArgs,
    ) -> Result<ProposeQueueChangeOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.propose(args);
        log_outcome(&self.turn.app, self.turn.buffer, PROPOSE_QUEUE_CHANGE, started, &outcome);
        outcome
    }

    fn propose(
        &self,
        args: ProposeQueueChangeArgs,
    ) -> Result<ProposeQueueChangeOutput, FactoryToolRefusal> {
        let app = &self.turn.app;
        crate::factory::settings::project_root(app)
            .map_err(|_| FactoryToolRefusal::no_project())?;
        if args.reason.trim().is_empty() {
            return Err(FactoryToolRefusal::blank_reason());
        }
        if args.steps.is_empty() {
            return Err(FactoryToolRefusal::no_steps());
        }
        let change: QueueChange = args.steps.into_iter().map(QueueStep::from).collect();
        let snapshot =
            Snapshot::take(app, &LiveEffects).map_err(|e| FactoryToolRefusal::failed(&e))?;
        let preview = checked_preview(&snapshot, &change)?;
        // FTL-FR-MLYJ: the proposal names the comment that carries its reason,
        // so the comment id is minted first.
        let comment_id = crate::notes::new_note_id();
        let proposal_id = crate::factory::orchestrator::ops_control::record_queue_proposal(
            app,
            self.turn.buffer,
            change,
            &self.turn.agent_id(),
            &comment_id,
            &snapshot.plan.revision,
        )
        .map_err(|e| FactoryToolRefusal::failed(&e))?;
        if self.turn.append(comment_id, proposal_body(&args.reason, &preview)).is_err() {
            // The proposal is not left without its comment.
            withdraw(app, &proposal_id);
            return Err(FactoryToolRefusal::failed(
                &crate::factory::FactoryError::state_unavailable(),
            ));
        }
        crate::factory::orchestrator::recompute::schedule(app);
        // CVL-FR-15, FTL-FR-JQRI: the turn ends on the call that recorded it.
        self.proposed.store(true, Ordering::SeqCst);
        Ok(ProposeQueueChangeOutput { proposed: true, proposal_id })
    }
}

/// Remove a proposal whose comment could not be appended.
fn withdraw<R: Runtime>(app: &AppHandle<R>, proposal_id: &str) {
    if let Ok(home) = crate::factory::orchestrator::store::home(app) {
        let _ = crate::factory::orchestrator::store::update(&home, |state| {
            state.queue_proposals.retain(|p| p.id != proposal_id);
            Ok(())
        });
    }
}

/// `pause_factory_runs` (FTL-FR-YNUZ, FTL-FR-VSGI).
pub struct PauseFactoryRunsTool<R: Runtime> {
    turn: Turn<R>,
    /// FTL-FR-SZNE: the cause of the turn, for the record of the Maintainer.
    cause: Option<ActionCause>,
}

impl<R: Runtime> PauseFactoryRunsTool<R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    /// TLC-FR-15: bound to the conversation and the agent of one turn.
    pub fn new(
        app: AppHandle<R>,
        roots: OwnedRoots,
        origin: ConversationOrigin,
        author: Participant,
    ) -> Self {
        let turn = Turn { app, roots, origin, author, buffer: &BUFFER };
        PauseFactoryRunsTool { turn, cause: None }
    }

    /// The same tool, in a turn of this cause.
    pub fn with_cause(mut self, cause: Option<ActionCause>) -> Self {
        self.cause = cause;
        self
    }

    /// The same tool, reporting into `buffer`.
    #[cfg(test)]
    pub fn with_buffer(mut self, buffer: &'static LogBuffer) -> Self {
        self.turn.buffer = buffer;
        self
    }

    pub fn run(
        &self,
        args: PauseFactoryRunsArgs,
    ) -> Result<PauseFactoryRunsOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.pause(args);
        log_outcome(&self.turn.app, self.turn.buffer, PAUSE_FACTORY_RUNS, started, &outcome);
        outcome
    }

    fn pause(
        &self,
        args: PauseFactoryRunsArgs,
    ) -> Result<PauseFactoryRunsOutput, FactoryToolRefusal> {
        let app = &self.turn.app;
        crate::factory::settings::project_root(app)
            .map_err(|_| FactoryToolRefusal::no_project())?;
        if args.reason.trim().is_empty() {
            return Err(FactoryToolRefusal::blank_reason());
        }
        // FTL-FR-YNUZ: the pause of `pause_factory` with the reason `agent`.
        let set = crate::factory::orchestrator::ops_control::set_pause(app, PauseReason::Agent)
            .map_err(|e| FactoryToolRefusal::failed(&e))?;
        // FTL-FR-VSGI: a call while new runs are paused changes nothing.
        if !set {
            return Ok(PauseFactoryRunsOutput { paused: true, already_paused: true });
        }
        if let Ok(snapshot) = Snapshot::take(app, &LiveEffects) {
            crate::factory::orchestrator::events::emit_if_changed(app, &snapshot, true);
        }
        record_maintainer_pause(app, self.cause, args.reason.trim());
        let body = format!(
            "I paused new runs of the Factory. Runs in flight continue, and only the author can resume.\n\nReason: {}",
            args.reason.trim()
        );
        if self.turn.append(crate::notes::new_note_id(), body).is_err() {
            crate::logging::log_warn(
                app,
                self.turn.buffer,
                &[crate::logging::Domain::Backend],
                "factory pause comment not posted",
                crate::log_fields! { "tool" => PAUSE_FACTORY_RUNS },
            );
        }
        Ok(PauseFactoryRunsOutput { paused: true, already_paused: false })
    }
}

/// The portable form of a tool whose `run` does the whole call.
macro_rules! portable {
    ($tool:ident, $name:expr, $description:expr, $args:ty, $output:ty, $parameters:expr) => {
        impl<R: Runtime> rig::tool::PortableTool for $tool<R>
        where
            AppHandle<R>: LogSink + Clone + Send + 'static,
        {
            const NAME: &'static str = $name;
            type Args = $args;
            type Output = $output;
            type Error = FactoryToolRefusal;

            fn description(&self) -> String {
                $description.to_string()
            }

            fn parameters(&self) -> serde_json::Value {
                $parameters
            }

            fn map_error(&self, error: Self::Error) -> rig::tool::ToolExecutionError {
                error.to_execution_error()
            }

            fn call(
                &self,
                arguments: Self::Args,
            ) -> impl std::future::Future<Output = Result<Self::Output, Self::Error>> + Send {
                std::future::ready(self.run(arguments))
            }
        }
    };
}

portable!(
    ProposeQueueChangeTool,
    PROPOSE_QUEUE_CHANGE,
    PROPOSE_QUEUE_CHANGE_DESCRIPTION,
    ProposeQueueChangeArgs,
    ProposeQueueChangeOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "reason": { "type": "string", "description": "Why the queue should change, in words the author can check." },
            "steps": {
                "type": "array",
                "description": "The steps, applied in this order.",
                "items": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string", "enum": ["move", "add_edge", "remove_edge", "set_priority", "set_release"] },
                        "item_id": { "type": "string", "description": "The item of a move, a priority, or a release." },
                        "container_id": { "type": "string", "description": "The milestone or the feature that a moved item goes into." },
                        "from": { "type": "string", "description": "The item that blocks, for an edge." },
                        "to": { "type": "string", "description": "The item that is blocked, for an edge." },
                        "priority": { "type": "string", "enum": ["high", "normal", "low"] },
                        "release": { "type": ["string", "null"], "description": "The release of a milestone or a defect. Null removes it." },
                    },
                    "required": ["kind"],
                },
            },
        },
        "required": ["reason", "steps"],
    })
);

portable!(
    PauseFactoryRunsTool,
    PAUSE_FACTORY_RUNS,
    PAUSE_FACTORY_RUNS_DESCRIPTION,
    PauseFactoryRunsArgs,
    PauseFactoryRunsOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "reason": { "type": "string", "description": "Why new runs should not start now." },
        },
        "required": ["reason"],
    })
);

pub(super) use portable;
