//! The delegation settings of a project (PSS-FR-RBDQ): the time limit of one
//! delegated task.

use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::global_settings::GlobalSettingsStore;
use crate::logging::{log_info, Domain, BUFFER};
use crate::project::OpenProject as _;

/// PSS-FR-RBDQ: the shortest time limit, in seconds.
pub const MIN_TIME_LIMIT_SECS: u32 = 30;
/// PSS-FR-RBDQ: the longest time limit, in seconds.
pub const MAX_TIME_LIMIT_SECS: u32 = 3600;
/// PSS-FR-RBDQ: the typed refusal of a value outside the range.
pub const ERR_TIME_LIMIT_OUT_OF_RANGE: &str = "time_limit_out_of_range";

/// PSS-FR-RBDQ: 300 seconds by default.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DelegationSettings {
    pub time_limit_secs: u32,
}

impl Default for DelegationSettings {
    fn default() -> Self {
        Self { time_limit_secs: 300 }
    }
}

impl DelegationSettings {
    /// PSS-FR-RBDQ: the range check of a save.
    pub fn validate(&self) -> Result<(), String> {
        if (MIN_TIME_LIMIT_SECS..=MAX_TIME_LIMIT_SECS).contains(&self.time_limit_secs) {
            Ok(())
        } else {
            Err(ERR_TIME_LIMIT_OUT_OF_RANGE.to_string())
        }
    }
}

/// `"load delegation settings"` (PSS-FR-RBDQ).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_delegation_settings(
    project: crate::project_scope::Scoped<'_, crate::project::ProjectState>,
    store: tauri::State<'_, GlobalSettingsStore>,
) -> Result<DelegationSettings, String> {
    let key = project.anchor().ok_or_else(|| crate::agents::ERR_NO_PROJECT_OPEN.to_string())?;
    store.load_delegation_settings(&key)
}

/// `"save delegation settings"` (PSS-FR-RBDQ).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_delegation_settings<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    settings: DelegationSettings,
) -> Result<DelegationSettings, String> {
    settings.validate()?;
    let project = app.open_project_state_or_default();
    let key = project.anchor().ok_or_else(|| crate::agents::ERR_NO_PROJECT_OPEN.to_string())?;
    app.state::<GlobalSettingsStore>().save_delegation_settings(&key, &settings)?;
    log_info(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "delegation settings saved",
        crate::log_fields! { "timeLimitSecs" => settings.time_limit_secs },
    );
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    // PSS-FR-RBDQ: a save takes 30 to 3600 seconds and no other value.
    #[test]
    fn a_time_limit_is_bounded_from_30_to_3600_seconds() {
        for (secs, ok) in [(29, false), (30, true), (300, true), (3600, true), (3601, false)] {
            let result = DelegationSettings { time_limit_secs: secs }.validate();
            assert_eq!(result.is_ok(), ok, "{secs}");
        }
    }
}
