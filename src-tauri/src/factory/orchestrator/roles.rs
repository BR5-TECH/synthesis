//! FOR-FR-NZVU, FDS-FR-DIKX: the role slots, each resolved to an agent id.

use tauri::{AppHandle, Manager, Runtime};

use crate::agents::{AgentAvailability, ProjectAgent};
use crate::global_settings::GlobalSettingsStore;
use crate::project_settings::factory_settings::RoleSlots;

use super::model::ResolvedRoles;

/// FOR-FR-NZVU: the agent that the settings name where it is available, the
/// default agent where the slot is unset, and `None` where no agent is
/// available. The default agent is the first available agent of the roster
/// (AGR-FR-13).
pub fn resolve_roles(slots: &RoleSlots, roster: &[ProjectAgent]) -> ResolvedRoles {
    let available = |a: &&ProjectAgent| a.availability == AgentAvailability::Ready;
    let default = roster.iter().find(available).map(|a| a.agent.id.clone());
    let resolve =
        |slot: &Option<String>| match slot.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => default.clone(),
            Some(id) => roster
                .iter()
                .filter(available)
                .find(|a| a.agent.id == id)
                .map(|a| a.agent.id.clone()),
        };
    ResolvedRoles {
        planning: resolve(&slots.planning),
        floor: resolve(&slots.floor),
        reconcile: resolve(&slots.reconcile),
        architecture: resolve(&slots.architecture),
    }
}

/// The roster of the open project. A project or a store that cannot be read
/// has an empty roster.
pub fn roster<R: Runtime>(
    app: &AppHandle<R>,
    root: &crate::fs::RootFs,
    key: &str,
) -> Vec<ProjectAgent> {
    let Some(store) = app.try_state::<GlobalSettingsStore>() else { return Vec::new() };
    crate::agents::list_project_agents_impl(&store, key, root).unwrap_or_default()
}
