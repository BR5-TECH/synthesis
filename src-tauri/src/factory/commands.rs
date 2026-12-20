//! The Tauri commands of the Factory. Each one is a thin shell over its
//! `_impl` function, which a test drives on a mock application.
//!
//! - `"get factory settings"` and `"set factory settings (settings)"`
//!   (`FOR-factory-orchestrator.md` FOR-FR-KQRA).
//! - `"load hld index"`, `"load hld trace (feature_id)"`, and
//!   `"load hld gaps"` (`HLI-hld-index.md`).

use tauri::AppHandle;

use crate::logging::BUFFER;

use super::hld::analysis::{HldGaps, HldTrace};
use super::hld::{ops, HldIndex, PlanFacts};
use super::settings::{get_settings_impl, set_settings_impl, FactorySettings};
use super::FactoryError;

/// FOR-FR-KQRA: `"get factory settings"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_factory_settings(app: AppHandle) -> Result<FactorySettings, FactoryError> {
    get_settings_impl(&app, &BUFFER)
}

/// FOR-FR-KQRA: `"set factory settings (settings)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_factory_settings(
    app: AppHandle,
    settings: FactorySettings,
) -> Result<FactorySettings, FactoryError> {
    set_settings_impl(&app, &BUFFER, settings)
}

/// HLI-FR-WQSZ: `"load hld index"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_hld_index(app: AppHandle) -> Result<HldIndex, FactoryError> {
    ops::load_index_impl(&app, &BUFFER)
}

/// HLI-FR-YBBI: `"load hld trace (feature_id)"`. The Factory state is not
/// there yet, so the trace reads the plan alone (`PlanFacts`).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_hld_trace(app: AppHandle, feature_id: String) -> Result<HldTrace, FactoryError> {
    ops::load_trace_impl(&app, &BUFFER, &PlanFacts, &feature_id)
}

/// HLI-FR-KMWT: `"load hld gaps"`. The Factory state is not there yet, so the
/// gaps read the plan alone (`PlanFacts`).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_hld_gaps(app: AppHandle) -> Result<HldGaps, FactoryError> {
    ops::load_gaps_impl(&app, &BUFFER, &PlanFacts)
}
