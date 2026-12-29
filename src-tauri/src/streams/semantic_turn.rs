//! The semantic turn a stream **update** asks for (GRB-FR-NNLS family).
//!
//! An update that Git cannot settle dispatches one semantic turn over the
//! conflicting paths, through the dispatch seam, in a throwaway checkout. The
//! task input and the instruction (`rebase.md`) belong to the update alone: a
//! stream merge is a graduation run and takes the merge turns of
//! `../ai/GRL-graduation-loop.md`.

use std::sync::Arc;

use tauri::Manager;

use super::artifact::{MergeArtifact, MergeConflict};
use super::*;
use crate::graduation::driver::{GraduationDispatch, LoopSettings, REBASE_PROMPT};
use crate::implementation_agents::protocol::{
    AgentTaskRequest, Cancellation, ExecutionControls, PROTOCOL_VERSION,
};
use crate::implementation_agents::{
    refusal, AgentTurn, AuthorChannel, CancellationToken, StartStep, TurnFailure, TurnKind,
    TurnObservers, TurnReport, TurnWorkspace, SEMANTIC_REBASE_TARGET,
};
use crate::log_fields;
use crate::logging::{self, Domain};

/// The version every semantic task carries.
const MERGE_INPUT_VERSION: u32 = 2;

/// GRB-FR-KMXT: one decision the author has already made about this merge.
///
/// The question travels with the answer: a turn that reads `"base"` alone has
/// nothing to attach it to, and the merge it is settling was re-planned from
/// branches that may have moved since the question was asked.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) struct MergeAuthorDecision {
    question: String,
    answer: String,
    /// GXD-FR-NWSL: the summary of the chosen response, or empty.
    summary: String,
    /// GXD-FR-NWSL: the turn that asked, and its pass.
    turn: String,
    pass: u32,
    /// WKS-FR-CBXW, GXD-FR-BJYT: the author's note beside the answer, where one
    /// was written. It reaches the turn with its answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// GRB-FR-KMXT: the decisions a semantic turn is told, each question with its
/// answer and the note beside it.
pub(crate) fn author_decisions(decisions: &[StreamMergeDecision]) -> Vec<MergeAuthorDecision> {
    decisions
        .iter()
        .map(|decision| MergeAuthorDecision {
            question: decision.question.clone(),
            answer: decision.answer.clone(),
            summary: decision.summary.clone(),
            turn: decision.turn.clone(),
            pass: decision.pass,
            note: decision.note.clone(),
        })
        .collect()
}

/// GRB contract surface: what one semantic turn is told.
///
/// The whole of it is structured input beside the instruction. Nothing about
/// the merge reaches the agent in an argument, an environment variable, or a
/// composed instruction.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
struct MergeTaskInput {
    merge_input_version: u32,
    attempt_id: String,
    stream_name: String,
    stream_branch: String,
    base_branch: String,
    merge_base_revision: String,
    /// The fixed container root the mirrors stand at.
    artifact_root_path: String,
    /// GRB-FR-SRVN: the whole of what the turn is asked.
    unresolved_questions: Vec<MergeConflict>,
    /// GRB-FR-KMXT: what the author has already settled. Empty on a merge no
    /// escalation has been answered for.
    author_decisions: Vec<MergeAuthorDecision>,
}

/// The field names one semantic turn's structured input carries.
///
/// Read off the type itself, so a prompt that names a field this input does not
/// carry is caught by the test that compares the two rather than by a turn that
/// cannot resolve it (GRL-FR-GADT).
#[cfg(test)]
pub(crate) fn merge_input_field_names() -> Vec<String> {
    let sample = MergeTaskInput {
        merge_input_version: MERGE_INPUT_VERSION,
        attempt_id: String::new(),
        stream_name: String::new(),
        stream_branch: String::new(),
        base_branch: String::new(),
        merge_base_revision: String::new(),
        artifact_root_path: String::new(),
        unresolved_questions: Vec::new(),
        author_decisions: Vec::new(),
    };
    match serde_json::to_value(&sample) {
        Ok(serde_json::Value::Object(map)) => map.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// What one semantic turn is asked about, before it is shaped as task input.
///
/// The seam an update asks its one semantic turn through (GRB-FR-CLRO).
pub(super) struct SemanticTurnInput {
    pub(super) stream_name: String,
    pub(super) stream_branch: String,
    pub(super) base_branch: String,
    pub(super) merge_base_revision: String,
    pub(super) conflicts: Vec<MergeConflict>,
    pub(super) decisions: Vec<StreamMergeDecision>,
}

/// GXD-FR-KXXB: one turn is one call through the dispatch seam, whichever
/// direction the reconciliation runs in.
pub(super) async fn execute_semantic_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
    attempt_id: &str,
    artifact: &MergeArtifact,
    asked: SemanticTurnInput,
    cancellation: CancellationToken,
    dispatch: &dyn GraduationDispatch<R>,
) -> Result<TurnReport, TurnFailure> {
    let input = MergeTaskInput {
        merge_input_version: MERGE_INPUT_VERSION,
        attempt_id: attempt_id.to_string(),
        stream_name: asked.stream_name,
        stream_branch: asked.stream_branch,
        base_branch: asked.base_branch,
        merge_base_revision: asked.merge_base_revision,
        artifact_root_path: SEMANTIC_REBASE_TARGET.to_string(),
        unresolved_questions: asked.conflicts,
        // GRB-FR-KMXT: the question travels with the answer, so the turn reads
        // a decision rather than a value with nothing to attach it to.
        author_decisions: author_decisions(&asked.decisions),
    };
    execute(app, project_key, attempt_id, artifact, input, cancellation, dispatch).await
}

/// GRB-FR-VMUW: whether the agent of the semantic turn can start, from stored
/// state alone. The refusal is a start refusal of `GSU-graduation-start.md`.
pub(super) fn check_agent<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
    dispatch: &dyn GraduationDispatch<R>,
) -> Result<(), String> {
    let role = TurnKind::SemanticRebase.role();
    let agent = dispatch.agent_for(app, project_key, role, None).map_err(|failure| {
        // The refusal is one code for every cause, so the log names the cause.
        logging::log_warn(
            app,
            &logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "work stream update resolved no agent",
            log_fields! { "reason" => failure.code.clone(), "error" => failure.log_text.clone() },
        );
        refusal::VENDOR_EXECUTION_UNSUPPORTED.to_string()
    })?;
    agent.check_start(role, StartStep::Configuration)?;
    agent.check_start(role, StartStep::Machine)
}

/// GRB-FR-LADU: the reason and the ordered question set one turn escalated
/// with, where it escalated with a set this application accepts.
pub(super) fn escalation_of(
    response: &crate::implementation_agents::protocol::AgentResponseEnvelope,
) -> Option<(String, Vec<crate::graduation::GraduationEscalationQuestion>)> {
    let escalation = response.escalation.as_ref()?;
    let questions = crate::graduation::questions_from_agent(&escalation.questions);
    crate::graduation::validate_escalation_request(&escalation.reason, &questions).ok()?;
    Some((escalation.reason.clone(), questions))
}

/// GXD-FR-KXXB: one turn is one call through the dispatch seam.
async fn execute<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
    attempt_id: &str,
    artifact: &MergeArtifact,
    input: MergeTaskInput,
    cancellation: CancellationToken,
    dispatch: &dyn GraduationDispatch<R>,
) -> Result<TurnReport, TurnFailure> {
    let input_map = match serde_json::to_value(&input) {
        Ok(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    let turn = AgentTurn {
        // GRB-FR-VZHV: this kind is the masked one, so the turn reaches no
        // repository metadata of any kind.
        kind: TurnKind::SemanticRebase,
        task: AgentTaskRequest {
            protocol_version: PROTOCOL_VERSION,
            instruction: REBASE_PROMPT.clone(),
            input: Some(input_map),
            // The turn answers with what it changed in the checkout, and the
            // checkout is what this application reads. No verdict shape applies.
            result_contract: None,
            resume: None,
            // GRL-FR-KWNP / GRB-FR-VTLQ: the semantic rebase turn is bounded
            // by the stage time limit alone, read from the project's settings
            // immediately before it is made. It belongs to no run, so no total
            // time applies to it.
            execution: ExecutionControls {
                cancellation: Cancellation::CallerControlled,
                timeout_ms: LoopSettings::read(app).stage_time_limit_ms,
            },
        },
        // GRB-FR-TXVL: the update's own token, so `cancel_work_stream_update`
        // reaches the agent this turn is running on.
        cancellation,
        workspace: TurnWorkspace {
            directory: artifact.checkout.clone(),
            // GXD-FR-SHNW / EAC-FR-QYBJ: a stream update is not a graduation
            // run, so it names no queue.
            queue_key: None,
            exchange: None,
            // GRB-FR-TOOU: the mirrors, read-only.
            read_only_bundle: Some(artifact.mirrors()),
        },
        author: AuthorChannel::default(),
        observers: TurnObservers {
            // GXD-FR-IOZU: an update turn is agent work the author waits on, so
            // what it does reaches the same panel every other turn's work
            // reaches.
            activity: update_activity_sink(app, attempt_id),
            durable_output: None,
        },
    };
    let result = match dispatch.agent_for(app, project_key, turn.kind.role(), None) {
        Ok(agent) => agent.run_turn(turn).await,
        Err(failure) => Err(failure),
    };
    if let Err(failure) = &result {
        // The update goes on to report its conflicts, so this record is the only
        // place that holds the cause.
        logging::log_error(
            app,
            &logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "work stream update turn gave no report",
            log_fields! {
                "attempt_id" => attempt_id.to_string(),
                "reason" => failure.code.clone(),
                "error" => failure.log_text.clone(),
            },
        );
    }
    // OPU-FR-RFFH: a semantic rebase turn gives no plan update.
    result.map(crate::graduation::plan_updates::refuse_plan_update)
}

/// GXD-FR-IOZU: the activity sink one update turn reports through.
///
/// Bound to the attempt rather than to a run, because an update belongs to a
/// stream and to no run of it (GRB-FR-BQNF).
fn update_activity_sink<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    attempt_id: &str,
) -> Option<Arc<dyn crate::implementation_agents::AgentActivitySink>> {
    let store = app
        .try_state::<Arc<crate::agent_activity::ActivityStore>>()
        .map(|state| state.inner().clone())?;
    let fs = commands::store_fs(app).ok();
    Some(Arc::new(crate::agent_activity::RunActivitySink::new(app, attempt_id, store, fs)))
}
