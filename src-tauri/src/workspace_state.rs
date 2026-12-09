//! The saved tab strip of a project (`../ui/TAB-tabs.md` TAB-FR-WQPN,
//! TAB-FR-HRVA).
//!
//! PSS-FR-HQZO: the two commands read and write the record in the user-global
//! per-project slot (`GSS-global-settings-storage.md` GSS-FR-WKST), never in a
//! project store, so every worktree of a project reads the same strip.

use tauri::State;

use crate::global_settings::{GlobalSettingsStore, WorkspaceState};
use crate::project::ProjectState;

/// PSS-FR-HQZO: the open project's saved strip, or `None` when nothing is
/// saved or no project is open.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_workspace_state(
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Option<WorkspaceState>, String> {
    load_for_key(&store, &project.slot_key())
}

/// PSS-FR-HQZO: replace the open project's saved strip. With no project open
/// this is a typed error: the default slot never holds a strip.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_workspace_state(
    state: WorkspaceState,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<(), String> {
    save_for_key(&store, &project.slot_key(), state)
}

/// An empty key means no project is open (PSS-FR-06).
fn load_for_key(store: &GlobalSettingsStore, key: &str) -> Result<Option<WorkspaceState>, String> {
    if key.is_empty() {
        return Ok(None);
    }
    store.load_project_workspace(key)
}

fn save_for_key(
    store: &GlobalSettingsStore,
    key: &str,
    state: WorkspaceState,
) -> Result<(), String> {
    if key.is_empty() {
        return Err("no_project_open".to_string());
    }
    store.save_project_workspace(key, state)
}

#[cfg(test)]
mod tests {
    use super::*;

    // PSS-FR-HQZO: with no project open, the load returns nothing and the save
    // is a typed error that writes nothing.
    #[test]
    fn no_project_open_loads_nothing_and_refuses_the_save() {
        let store = GlobalSettingsStore::in_memory();
        let state = WorkspaceState { version: 1, active_tab: "dashboard".into(), tabs: vec![] };
        assert_eq!(save_for_key(&store, "", state).unwrap_err(), "no_project_open");
        assert_eq!(load_for_key(&store, "").unwrap(), None);
        assert_eq!(store.load_project_workspace("").unwrap(), None);
    }

    // PSS-FR-HQZO: with a project open, the pair round-trips through its slot.
    #[test]
    fn an_open_project_saves_and_loads_its_strip() {
        let store = GlobalSettingsStore::in_memory();
        let state =
            WorkspaceState { version: 1, active_tab: "map:specifications".into(), tabs: vec![] };
        save_for_key(&store, "/dev/acme", state.clone()).unwrap();
        assert_eq!(load_for_key(&store, "/dev/acme").unwrap(), Some(state));
    }

    #[test]
    fn workspace_state_command_functions_are_in_scope() {
        let _load = load_workspace_state;
        let _save = save_workspace_state;
    }
}
