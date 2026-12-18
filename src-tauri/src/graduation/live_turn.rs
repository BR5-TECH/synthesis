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
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use super::*;
use crate::tools::agent_exec::{PermissionAnswer, PermissionAsk, PermissionDesk};

/// GXD-FR-DMEX: the request is not pending on the run.
pub const ERR_PERMISSION_NOT_PENDING: &str = "permission_not_pending";
/// GXD-FR-DMEX: the request does not offer the option.
pub const ERR_UNKNOWN_OPTION: &str = "unknown_option";

/// RST: the backend a live turn runs on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LiveBackend {
    #[serde(rename = "cli")]
    Cli { vendor: String },
    #[serde(rename = "protocol", rename_all = "camelCase")]
    Protocol { backend_id: String, name: String, protocol: String, transport: String },
}

/// GXD-FR-LTVQ: the turn of a run that is dispatched now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveTurn {
    pub turn_kind: String,
    pub backend: LiveBackend,
    /// RST: true for a protocol agent backend.
    pub steerable: bool,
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
    pub state: String,
    pub turn_kind: String,
    pub pass: u32,
    pub submitted_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_at: Option<String>,
}

/// One pending permission and the way its answer reaches the turn.
struct Waiting {
    permission: PendingPermission,
    answer: Option<oneshot::Sender<String>>,
}

struct LiveEntry {
    turn: LiveTurn,
    pending: Vec<Waiting>,
}

/// The live turns of this process, by run id.
static LIVE: LazyLock<Mutex<HashMap<String, LiveEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn live() -> std::sync::MutexGuard<'static, HashMap<String, LiveEntry>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// GXD-FR-LTVQ: the turn of `run_id` is dispatched.
pub fn begin(run_id: &str, turn: LiveTurn) {
    live().insert(run_id.to_string(), LiveEntry { turn, pending: Vec::new() });
}

/// GXD-FR-LTVQ, GXD-FR-HWRK: the turn returned. Its pending permissions are
/// removed, and a wait that is still open ends with no answer.
pub fn end(run_id: &str) {
    live().remove(run_id);
}

/// GRD-FR-GGNZ, GRD-FR-AZER, GOB-FR-APFX: give `run` the live turn and the
/// pending permissions this process holds for it. A run that does no agent
/// work holds neither. A run with a pending permission waits at its stage.
pub fn overlay(run: &mut GraduationRun) {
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
    Ok(())
}

/// EAC-FR-KDWQ / GXD-FR-PQRM: the permission desk of one run's turn. A
/// request is recorded on the run, durably, and waits for the author.
pub struct GraduationPermissionDesk<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub run_id: String,
}

impl<R: tauri::Runtime> GraduationPermissionDesk<R> {
    /// Write the run, so every reader gets the change. A run that cannot be
    /// read or written is logged; the turn goes on.
    fn persist(&self, operation: &str) {
        match runs::load_run_if_present(&self.app, &self.run_id) {
            Ok(Some(mut run)) => {
                let _ = runs::save_run_logged(&self.app, &mut run, operation);
            }
            _ => logging::log_warn(
                &self.app,
                &BUFFER,
                &[Domain::Backend],
                "graduation could not record a permission change",
                log_fields! { "run_id" => self.run_id.clone(), "op" => operation },
            ),
        }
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
            match held.get_mut(&self.run_id) {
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
            held.get_mut(&self.run_id).is_some_and(|entry| {
                let before = entry.pending.len();
                entry.pending.retain(|w| w.permission.id != request_id);
                entry.pending.len() != before
            })
        };
        if removed {
            self.persist("withdraw_permission");
        }
    }
}

/// GXD-FR-LTVQ: the live turn of a dispatch: the kind and the backend it
/// resolves to. `None` where nothing resolves, which the executor reports.
pub fn live_turn_for<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
    turn_kind: crate::tools::agent_exec::TurnKind,
) -> Option<LiveTurn> {
    use tauri::Manager;
    let store = app.try_state::<crate::global_settings::GlobalSettingsStore>()?;
    let ai = app.try_state::<crate::agentic::AgenticIntegrations>()?;
    let invocation = crate::agentic::resolve_agentic_invocation(
        &store,
        &ai,
        project_key,
        Some(turn_kind.selection_key()),
    )
    .ok()?;
    let backend = match invocation {
        crate::agentic::AgenticInvocation::Cli { vendor, .. } => LiveBackend::Cli { vendor },
        crate::agentic::AgenticInvocation::Protocol { backend_id, protocol } => {
            let record =
                store.load_protocol_registry().ok()?.into_iter().find(|r| r.id == backend_id)?;
            LiveBackend::Protocol {
                backend_id,
                name: record.name,
                protocol: protocol.as_str().to_string(),
                transport: record.transport.as_str().to_string(),
            }
        }
    };
    let steerable = matches!(backend, LiveBackend::Protocol { .. });
    Some(LiveTurn { turn_kind: turn_kind.as_str().to_string(), backend, steerable })
}
