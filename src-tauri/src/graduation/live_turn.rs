//! The live turn of a run and its pending permissions (GXD-FR-LTVQ,
//! GXD-FR-PQRM, GXD-FR-DMEX, GXD-FR-HWRK, GRD-FR-GGNZ, GRD-FR-AZER,
//! GOB-FR-APFX).
//!
//! The process holds them for each run whose turn runs: the loop has its own
//! copy of the run, and a command that answers a permission has another. Every
//! read and every write of a run takes them from here, so no copy brings back
//! a permission that was answered, and a run that does no agent work holds
//! neither.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use super::*;
use crate::implementation_agents::{
    AgentIdentity, ImplementationAgent, PermissionAnswer, PermissionAsk, PermissionDesk,
    SteeringSender, SteeringWay, TurnKind,
};

/// GXD-FR-DMEX: the request is not pending on the run.
pub const ERR_PERMISSION_NOT_PENDING: &str = "permission_not_pending";
/// GXD-FR-DMEX: the request does not offer the option.
pub const ERR_UNKNOWN_OPTION: &str = "unknown_option";

/// GXD-FR-LTVQ: the turn of a run that is dispatched now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveTurn {
    pub turn_kind: String,
    pub backend: AgentIdentity,
    /// RST / GXD-FR-IOWL: true for a protocol agent backend, and for a CLI
    /// turn whose launch attached the author tools.
    pub steerable: bool,
    /// GXD-FR-IOWL: how a steering message reaches the agent.
    #[serde(default)]
    pub delivery: SteeringDelivery,
}

/// GXD-FR-IOWL: `prompt` for a protocol agent backend, which takes a new
/// prompt, and `on_read` for a CLI, whose agent reads the messages with
/// `read_author_messages` (RST-FR-PPUU).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SteeringDelivery {
    #[default]
    Prompt,
    OnRead,
}

impl LiveTurn {
    /// GXD-FR-CFSM: the backend that this turn gives the `work_backend` of its
    /// run. A turn that does no work of the run gives none.
    pub fn work_backend(&self) -> Option<AgentIdentity> {
        matches!(self.turn_kind.as_str(), "work" | "merge_work").then(|| self.backend.clone())
    }

    /// GXD-FR-IOWL / RST-FR-PPUU: a CLI turn with the author tools is
    /// steerable, and its messages are delivered when the agent reads them.
    pub fn with_author_desk(mut self) -> Self {
        if self.delivery == SteeringDelivery::OnRead {
            self.steerable = true;
            self.delivery = SteeringDelivery::OnRead;
        }
        self
    }
}

/// GXD-FR-PQRM: one option of a pending permission.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPermissionOption {
    pub option_id: String,
    pub name: String,
    pub kind: String,
}

/// GXD-FR-PQRM: one permission request that waits for the author.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPermission {
    pub id: String,
    pub title: String,
    pub kind: String,
    /// Relative to the workspace root.
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default)]
    pub options: Vec<PendingPermissionOption>,
    pub requested_at: String,
}

/// RST-FR-ODKU, RST-FR-VYNG: one entry of the run's steering log
/// (GRD-FR-GGNZ).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteeringEntry {
    pub id: String,
    pub text: String,
    pub mode: String,
    /// RST-FR-GQSE: a record of an earlier version holds none, and the author
    /// wrote its entries.
    #[serde(default)]
    pub by: SteeringSender,
    pub state: String,
    pub turn_kind: String,
    pub pass: u32,
    pub submitted_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_at: Option<String>,
    /// RST-FR-ADRQ: the place of the entry in the delivery order of the run,
    /// from 1. Two deliveries in the same millisecond keep their order. A
    /// record of an earlier version holds none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_seq: Option<u64>,
}

/// One pending permission and the way its answer reaches the turn.
struct Waiting {
    permission: PendingPermission,
    answer: Option<oneshot::Sender<String>>,
}

struct LiveEntry {
    /// The dispatch that began the turn (`next_generation`).
    generation: u64,
    turn: LiveTurn,
    pending: Vec<Waiting>,
    clock: TurnClock,
}

/// MNT-FR-CEDX: when the live turn started, and when it last went on after a
/// wait for the author.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnClock {
    pub started_at: String,
    pub resumed_at: String,
}

/// MNT-FR-CEDX: the clock of the live turn of `run_id`.
pub fn clock_of(run_id: &str) -> Option<TurnClock> {
    live().get(run_id).map(|entry| entry.clock.clone())
}

/// Set the clock of the live turn back, so a test sees which event sets it.
#[cfg(test)]
pub fn age_for_test(run_id: &str) {
    let old = "2020-01-01T00:00:00.000Z".to_string();
    live().get_mut(run_id).expect("a live turn").clock =
        TurnClock { started_at: old.clone(), resumed_at: old };
}

/// MNT-FR-CEDX: a wait of the live turn of `run_id` for the author ended.
pub fn note_wait_end(run_id: &str) {
    if let Some(entry) = live().get_mut(run_id) {
        entry.clock.resumed_at = crate::notes::now_rfc3339_millis();
    }
}

/// The last generation given to a dispatch.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The live turns of this process, by run id.
static LIVE: LazyLock<Mutex<HashMap<String, LiveEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn live() -> std::sync::MutexGuard<'static, HashMap<String, LiveEntry>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// GXD-FR-LTVQ: a new token for one dispatch. The live turn, the permission
/// desk, and the end of the dispatch carry it, so a loop that a pause left
/// behind cannot change the turn of a later dispatch of the same run.
pub fn next_generation() -> u64 {
    GENERATION.fetch_add(1, Ordering::Relaxed) + 1
}

/// GXD-FR-LTVQ: the turn of `run_id` is dispatched by the dispatch with
/// `generation`. It replaces the live turn of an earlier dispatch.
pub fn begin(run_id: &str, generation: u64, turn: LiveTurn) {
    let now = crate::notes::now_rfc3339_millis();
    let clock = TurnClock { started_at: now.clone(), resumed_at: now };
    live().insert(run_id.to_string(), LiveEntry { generation, turn, pending: Vec::new(), clock });
}

/// GXD-FR-LTVQ, GXD-FR-HWRK: the turn of the dispatch with `generation`
/// returned. Its pending permissions are removed, and a wait that is still
/// open ends with no answer. False, and nothing changes, where the run's live
/// turn is of another dispatch.
pub fn end(run_id: &str, generation: u64) -> bool {
    let mut held = live();
    if held.get(run_id).is_some_and(|entry| entry.generation == generation) {
        held.remove(run_id);
        return true;
    }
    false
}

/// RST-FR-PPUU / GXD-FR-IOWL: the launch of the dispatch with `generation`
/// attached the author tools, so its CLI turn takes steering on read. `false`,
/// and nothing changes, where the live turn is of another dispatch or is no
/// CLI turn.
pub fn steer_on_read(run_id: &str, generation: u64) -> bool {
    let mut held = live();
    let Some(entry) = held.get_mut(run_id).filter(|e| e.generation == generation) else {
        return false;
    };
    if entry.turn.delivery != SteeringDelivery::OnRead || entry.turn.steerable {
        return false;
    }
    entry.turn = entry.turn.clone().with_author_desk();
    true
}

/// GXD-FR-IOWL: the live turn of `run_id` is of the dispatch with
/// `generation`.
pub fn is_of(run_id: &str, generation: u64) -> bool {
    live().get(run_id).is_some_and(|entry| entry.generation == generation)
}

/// GXD-FR-LTVQ: a turn of `run_id` is live in this process.
pub fn is_live(run_id: &str) -> bool {
    live().contains_key(run_id)
}

/// GXD-FR-HWRK: the run was paused. Every pending permission is removed, and
/// its wait ends with no answer, so the executor answers it `cancelled`.
/// The live turn stays until its dispatch returns. Returns the count.
pub fn cancel_pending(run_id: &str) -> usize {
    let mut held = live();
    held.get_mut(run_id).map(|entry| entry.pending.drain(..).count()).unwrap_or(0)
}

/// GRD-FR-GGNZ, GRD-FR-AZER, GOB-FR-APFX: give `run` the live turn and the
/// pending permissions this process holds for it. A run that does no agent
/// work holds neither. A run with a pending permission waits at its stage.
pub fn overlay(run: &mut GraduationRun) {
    // REX-FR-VIEW: every copy of the run shows the remote phase of this process.
    super::remote_run::overlay(run);
    super::executors::overlay(run);
    // RST-FR-VYNG: the steering log this process holds for the run.
    super::steering::overlay(run);
    let held = live();
    let entry = held.get(&run.id).filter(|_| run.state.is_agent_work());
    run.live_turn = entry.map(|e| e.turn.clone());
    run.pending_permissions =
        entry.map(|e| e.pending.iter().map(|w| w.permission.clone()).collect()).unwrap_or_default();
    if run.state.is_agent_work() {
        run.observability.stage_condition = if run.pending_permissions.is_empty() {
            GraduationStageCondition::Active
        } else {
            GraduationStageCondition::Waiting
        };
    }
    drop(held);
    // GXD-FR-QPXW / GOB-FR-PFRX: the tool-form escalation of the live turn.
    super::live_escalation::overlay(run);
    // RNF-FR-MGHE: the notes and the follow-ups of the run's agents.
    super::run_notes::overlay(run);
    // RBU-FR-LVSE: the branch update the agent of the live turn asked for.
    super::branch_update::overlay(run);
}

/// GXD-FR-DMEX: answer one pending permission with `option_id`.
pub fn answer(run_id: &str, request_id: &str, option_id: &str) -> Result<(), String> {
    let mut held = live();
    let entry = held.get_mut(run_id).ok_or(ERR_PERMISSION_NOT_PENDING)?;
    let at = entry
        .pending
        .iter()
        .position(|w| w.permission.id == request_id)
        .ok_or(ERR_PERMISSION_NOT_PENDING)?;
    if !entry.pending[at].permission.options.iter().any(|o| o.option_id == option_id) {
        return Err(ERR_UNKNOWN_OPTION.to_string());
    }
    let mut waiting = entry.pending.remove(at);
    if let Some(answer) = waiting.answer.take() {
        let _ = answer.send(option_id.to_string());
    }
    drop(held);
    note_wait_end(run_id);
    Ok(())
}

/// EAC-FR-KDWQ / GXD-FR-PQRM: the permission desk of one run's turn. A
/// request is recorded on the run, durably, and waits for the author.
pub struct GraduationPermissionDesk<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub run_id: String,
    /// The dispatch of the turn (`next_generation`). The desk changes only
    /// the live turn of this dispatch.
    pub generation: u64,
}

impl<R: tauri::Runtime> GraduationPermissionDesk<R> {
    /// Write the pending permissions to the run record, so every reader gets
    /// the change. Only the live fields are written (`runs::save_live_fields`),
    /// so no change of a command is lost. A failure is logged there; the turn
    /// goes on.
    fn persist(&self, operation: &str) {
        let _ = runs::save_live_fields(&self.app, &self.run_id, operation);
    }

    /// The live turn of the run, where it is of this desk's dispatch.
    fn own<'a>(&self, held: &'a mut HashMap<String, LiveEntry>) -> Option<&'a mut LiveEntry> {
        held.get_mut(&self.run_id).filter(|entry| entry.generation == self.generation)
    }
}

impl<R: tauri::Runtime> PermissionDesk for GraduationPermissionDesk<R> {
    fn ask(&self, ask: PermissionAsk) -> PermissionAnswer {
        let (sender, receiver) = oneshot::channel();
        let permission = PendingPermission {
            id: ask.request_id.clone(),
            title: ask.tool_call.title.clone(),
            kind: ask.tool_call.kind.clone(),
            paths: ask.tool_call.paths.clone(),
            command: ask.tool_call.command.clone(),
            options: ask
                .options
                .iter()
                .map(|o| PendingPermissionOption {
                    option_id: o.option_id.clone(),
                    name: o.name.clone(),
                    kind: o.kind.clone(),
                })
                .collect(),
            requested_at: crate::notes::now_rfc3339(),
        };
        let recorded = {
            let mut held = live();
            match self.own(&mut held) {
                Some(entry) => {
                    entry.pending.push(Waiting { permission, answer: Some(sender) });
                    true
                }
                None => false,
            }
        };
        logging::log_info(
            &self.app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation recorded a pending permission",
            log_fields! {
                "run_id" => self.run_id.clone(),
                "request_id" => ask.request_id.clone(),
                "outcome" => if recorded { "pending" } else { "no_live_turn" },
            },
        );
        if !recorded {
            return Box::pin(async { None });
        }
        self.persist("record_permission");
        Box::pin(async move { receiver.await.ok() })
    }

    fn withdraw(&self, request_id: &str) {
        let removed = {
            let mut held = live();
            self.own(&mut held).is_some_and(|entry| {
                let before = entry.pending.len();
                entry.pending.retain(|w| w.permission.id != request_id);
                entry.pending.len() != before
            })
        };
        if removed {
            note_wait_end(&self.run_id);
            self.persist("withdraw_permission");
        }
    }
}

/// GXD-FR-LTVQ: the live turn of a dispatch: the kind, and the agent that the
/// dispatch resolved.
pub fn live_turn_of(turn_kind: TurnKind, agent: &dyn ImplementationAgent) -> LiveTurn {
    // GXD-FR-IOWL: an agent that reads its messages takes them only once its
    // author tools reach it (`steer_on_read`).
    let (steerable, delivery) = match agent.steering() {
        SteeringWay::Prompt => (true, SteeringDelivery::Prompt),
        SteeringWay::OnRead => (false, SteeringDelivery::OnRead),
    };
    LiveTurn {
        turn_kind: turn_kind.as_str().to_string(),
        backend: agent.identity(),
        steerable,
        delivery,
    }
}
