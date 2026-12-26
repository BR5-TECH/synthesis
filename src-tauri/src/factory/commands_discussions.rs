//! The Tauri commands of the Factory discussions (`FDS-factory-discussions.md`)
//! and of Reconcile (`RCN-reconcile.md`). Each one is a thin shell over its
//! `_impl` function.

use crate::runtime::AppHandle;

use crate::comments::{Discussion, DiscussionTarget, FactorySelection};
use crate::logging::BUFFER;

use super::discussions::{context_impl, open_impl, Sees};
use super::orchestrator::effects::LiveEffects;
use super::reconcile::{Finding, Findings, ReconcileStart};
use super::FactoryError;

/// FDS-FR-CNWP: `"open factory discussion (target)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn open_factory_discussion(
    app: AppHandle,
    target: DiscussionTarget,
) -> Result<Discussion, FactoryError> {
    open_impl(&app, &BUFFER, &target).map(crate::conversation::pages::served)
}

/// FDS-FR-NGPJ: `"get factory discussion context (target, selection)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_factory_discussion_context(
    app: AppHandle,
    target: DiscussionTarget,
    selection: Option<FactorySelection>,
) -> Result<Sees, FactoryError> {
    context_impl(&app, &BUFFER, &LiveEffects, &target, &selection.unwrap_or_default())
}

/// RCN-FR-EEIF: `"start reconcile"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn start_reconcile(app: AppHandle) -> Result<ReconcileStart, FactoryError> {
    super::reconcile::start_impl(&app, &BUFFER, &LiveEffects)
}

/// RCN-FR-GKGH: `"list reconcile findings"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_reconcile_findings(app: AppHandle) -> Result<Findings, FactoryError> {
    super::reconcile::list_impl(&app, &BUFFER)
}

/// RCN-FR-OMRR: `"dismiss reconcile finding (id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn dismiss_reconcile_finding(app: AppHandle, id: String) -> Result<Vec<Finding>, FactoryError> {
    super::reconcile::dismiss_impl(&app, &BUFFER, &LiveEffects, &id)
}
