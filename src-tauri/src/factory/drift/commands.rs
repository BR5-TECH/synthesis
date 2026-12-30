//! The Tauri commands of a drift check. Each one is a thin shell over its
//! `_impl` function, which a test drives on a mock application, and which the
//! tools of the default agent call in process.

use crate::factory::FactoryError;
use crate::logging::BUFFER;
use crate::runtime::AppHandle;

use super::deciding::{DriftAnswer, DriftResult};
use super::model::{Cause, DriftCheck, DriftCheckSummary, DriftChecks};
use super::planning::{LivePlanTurns, PlannedWork};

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

/// DRF-FR-OKNP: `"decide drift (check_id, answers)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn decide_drift(
    app: AppHandle,
    check_id: String,
    answers: Vec<DriftAnswer>,
) -> Result<Vec<DriftResult>, FactoryError> {
    super::deciding::decide_impl(&app, &BUFFER, &check_id, &answers)
}

/// DRF-FR-AQZK: `"question drift (check_id, id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn question_drift(
    app: AppHandle,
    check_id: String,
    id: String,
) -> Result<DriftCheck, FactoryError> {
    super::deciding::question_impl(&app, &BUFFER, &check_id, &id)
}

/// DRF-FR-KNXC: `"undo drift (check_id, ids)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn undo_drift(
    app: AppHandle,
    check_id: String,
    ids: Vec<String>,
) -> Result<Vec<DriftResult>, FactoryError> {
    super::deciding::undo_impl(&app, &BUFFER, &check_id, &ids)
}

/// DRF-FR-KVRJ: `"rewrite drift (check_id, id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn rewrite_drift(
    app: AppHandle,
    check_id: String,
    id: String,
) -> Result<DriftCheck, FactoryError> {
    super::rewriting::rewrite_impl(&app, &BUFFER, &LivePlanTurns, &check_id, &id)
}

/// DRF-FR-TASY: `"plan drift work (check_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn plan_drift_work(app: AppHandle, check_id: String) -> Result<PlannedWork, FactoryError> {
    super::planning::plan_impl(&app, &BUFFER, &LivePlanTurns, &check_id)
}
