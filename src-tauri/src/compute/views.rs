//! What the surfaces show of the VMs (RXU-FR-MACH, RXU-FR-ORPH).

use serde::Serialize;

use super::ledger::{EndReason, MachineRecord};
use super::manager::{is_forgettable, ComputeManager, MachineState, Orphan, Owner};
use super::registry::{Billing, ProviderRecord};

/// RXU-FR-HSBT: what the destroy of a VM loses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Loses {
    Nothing,
    Turn,
    Edits,
}

/// One held VM, as the settings and the run show it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineView {
    pub id: String,
    pub provider_id: String,
    pub provider_label: String,
    pub server_type: String,
    /// The project folder name and the stream of the VM.
    pub project_name: String,
    pub stream_name: String,
    pub address: Option<String>,
    pub state: MachineState,
    pub checked_at_ms: Option<u64>,
    pub loses: Loses,
    pub hourly: f64,
    pub currency: String,
    /// CPV-FR-BILL.
    pub billing: Option<Billing>,
    pub created_at_ms: u64,
    /// When it ends if no turn starts again.
    pub expires_at_ms: u64,
    /// Why it ends then, or why it ends now.
    pub ends_by: EndReason,
    /// The code of the last failed delete.
    pub end_failure: Option<String>,
    /// CPV-FR-SDMQ: the author can remove the record.
    pub forgettable: bool,
}

/// The folder name of a project.
pub fn project_name(project_key: &str) -> String {
    std::path::Path::new(project_key)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn view(
    manager: &ComputeManager,
    providers: &[ProviderRecord],
    machine: MachineRecord,
) -> MachineView {
    let provider = providers.iter().find(|p| p.id == machine.provider_id);
    let expires_at_ms = manager.ends_at_ms(&machine);
    let state = manager.state_of(&machine);
    let loses = match state {
        MachineState::RunningTurn | MachineState::Creating => Loses::Turn,
        _ if manager.is_busy(&machine.id) => Loses::Turn,
        _ if manager.holds_results(&machine.id) => Loses::Edits,
        _ => Loses::Nothing,
    };
    let end_failure = machine.end.as_ref().and_then(|end| end.failure.clone());
    let ends_by = match &machine.end {
        Some(end) => end.reason,
        None if expires_at_ms >= machine.lifetime_end_ms() => EndReason::Lifetime,
        None => EndReason::Idle,
    };
    MachineView {
        provider_label: provider.map(|p| p.label.clone()).unwrap_or_default(),
        billing: provider.and_then(|p| p.kind.billing()),
        project_name: project_name(&machine.project_key),
        checked_at_ms: manager.checked_at_ms(&machine.id),
        forgettable: is_forgettable(end_failure.as_deref()),
        state,
        loses,
        expires_at_ms,
        ends_by,
        end_failure,
        id: machine.id,
        provider_id: machine.provider_id,
        server_type: machine.server_type,
        stream_name: machine.stream_name,
        address: machine.address,
        hourly: machine.hourly,
        currency: machine.currency,
        created_at_ms: machine.created_at_ms,
    }
}

pub fn machine_views(manager: &ComputeManager, providers: &[ProviderRecord]) -> Vec<MachineView> {
    let machines = manager.ledger.read().machines;
    machines.into_iter().map(|machine| view(manager, providers, machine)).collect()
}

/// A labelled VM with no record (CPV-FR-ORPH).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrphanView {
    pub provider_id: String,
    pub provider_label: String,
    pub vendor_id: String,
    pub name: String,
    pub address: Option<String>,
    pub created_at: Option<String>,
    pub owner: Owner,
}

impl From<Orphan> for OrphanView {
    fn from(orphan: Orphan) -> Self {
        Self {
            provider_id: orphan.provider.id,
            provider_label: orphan.provider.label,
            vendor_id: orphan.machine.vendor_id,
            name: orphan.machine.name,
            address: orphan.machine.address,
            created_at: orphan.machine.created_at,
            owner: orphan.owner,
        }
    }
}
