//! FOR-FR-NZVU, FDS-FR-DIKX: the role slots, each resolved to an agent id.

use tauri::{AppHandle, Manager, Runtime};

use crate::agents::{AgentAvailability, ProjectAgent, DEFAULT_AGENT_ID};
use crate::global_settings::GlobalSettingsStore;
use crate::project_settings::factory_settings::RoleSlots;

use super::model::ResolvedRoles;

/// FOR-FR-NZVU, FDS-FR-DIKX: the agent that the settings name where it is
/// available, the default agent where the slot is unset, and `None` where that
/// agent is not available. `is_default` answers whether a stored id names the
/// default agent (AGR-FR-UQOX).
pub fn resolve_roles(
    slots: &RoleSlots,
    roster: &[ProjectAgent],
    is_default: &dyn Fn(&str) -> bool,
) -> ResolvedRoles {
    let resolve = |slot: &Option<String>| {
        let named = slot.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let id = match named {
            Some(id) if !is_default(id) => id,
            _ => DEFAULT_AGENT_ID,
        };
        roster
            .iter()
            .find(|a| a.agent.id == id && a.availability == AgentAvailability::Ready)
            .map(|a| a.agent.id.clone())
    };
    ResolvedRoles {
        planning: resolve(&slots.planning),
        floor: resolve(&slots.floor),
        reconcile: resolve(&slots.reconcile),
        architecture: resolve(&slots.architecture),
    }
}

/// [`resolve_roles`] with the stored record of the default agent.
pub fn resolve_stored<R: Runtime>(
    app: &AppHandle<R>,
    slots: &RoleSlots,
    roster: &[ProjectAgent],
) -> ResolvedRoles {
    let store = app.try_state::<GlobalSettingsStore>();
    resolve_roles(slots, roster, &|id| {
        store.as_ref().is_some_and(|s| crate::agents::default_agent::is_default_id(s, id))
    })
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
