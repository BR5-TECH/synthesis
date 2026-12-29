//! The Tauri commands of a drift check. Each one is a thin shell over its
//! `_impl` function, which a test drives on a mock application, and which the
//! tools of the default agent call in process.

use crate::factory::FactoryError;
use crate::logging::BUFFER;
use crate::runtime::AppHandle;

use super::model::{Cause, DriftCheck, DriftCheckSummary, DriftChecks};

/// DRF-FR-KYLE: `"start drift check (request, continues)"`, with the cause
/// `author`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn start_drift_check(
    app: AppHandle,
    request: Option<String>,
    continues: Option<String>,
) -> Result<DriftCheckSummary, FactoryError> {
    super::start::start_impl(&app, &BUFFER, request, continues, Cause::Author)
}

/// DRF-FR-DMRS: `"list drift checks"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_drift_checks(app: AppHandle) -> Result<DriftChecks, FactoryError> {
    super::read::list_impl(&app, &BUFFER)
}

/// DRF contract surface: `"read drift check (check_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn read_drift_check(app: AppHandle, check_id: String) -> Result<DriftCheck, FactoryError> {
    super::read::read_impl(&app, &BUFFER, &check_id)
}
