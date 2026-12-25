//! The Tauri commands of the Factory. Each one is a thin shell over its
//! `_impl` function, which a test drives on a mock application.
//!
//! - `"get factory settings"` and `"set factory settings (settings)"`
//!   (`FOR-factory-orchestrator.md` FOR-FR-KQRA).
//! - `"load hld index"`, `"load hld trace (feature_id)"`, `"load hld gaps"`,
//!   and `"assign hld feature id (path, line, title)"` (`HLI-hld-index.md`).

use crate::runtime::AppHandle;

use crate::logging::BUFFER;

use super::hld::analysis::{HldGaps, HldTrace};
use super::hld::assign::{assign_impl, AssignedId};
use super::hld::{ops, FactoryFacts, HldIndex, PlanFacts};
use super::orchestrator::effects::LiveEffects;
use super::orchestrator::facts::OrchestratorFacts;
use super::orchestrator::snapshot::Snapshot;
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

/// MNT-FR-HXMV: `"list maintainer actions (run_id, since)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_maintainer_actions(
    app: AppHandle,
    run_id: Option<String>,
    since: Option<String>,
) -> Result<Vec<super::maintainer::model::MaintainerAction>, FactoryError> {
    super::maintainer::ops::list_actions(&app, run_id.as_deref(), since.as_deref())
}

/// HLI-FR-WQSZ: `"load hld index"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_hld_index(app: AppHandle) -> Result<HldIndex, FactoryError> {
    ops::load_index_impl(&app, &BUFFER)
}

/// The facts of the Factory state of the snapshot, or of the plan alone
/// where the Factory state cannot be read. The operation then refuses on its
/// own terms where no project is open.
fn with_facts<T>(app: &AppHandle, work: impl FnOnce(&dyn FactoryFacts) -> T) -> T {
    match Snapshot::take(app, &LiveEffects) {
        Ok(snapshot) => work(&OrchestratorFacts::of(&snapshot)),
        Err(e) => {
            crate::logging::log_warn(
                app,
                &BUFFER,
                &[crate::logging::Domain::Backend],
                "hld facts read from the plan alone",
                crate::log_fields! { "code" => &e.code },
            );
            work(&PlanFacts)
        }
    }
}

/// HLI-FR-EFVS: `"assign hld feature id (path, line, title)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn assign_hld_feature_id(
    app: AppHandle,
    path: String,
    line: usize,
    title: String,
) -> Result<AssignedId, FactoryError> {
    assign_impl(&app, &BUFFER, &path, line, &title)
}

/// HLI-FR-YBBI: `"load hld trace (feature_id)"`, with the statuses, the
/// change requests, the runs, and the merge commits of the Factory state.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_hld_trace(app: AppHandle, feature_id: String) -> Result<HldTrace, FactoryError> {
    with_facts(&app, |facts| ops::load_trace_impl(&app, &BUFFER, facts, &feature_id))
}

/// HLI-FR-KMWT: `"load hld gaps"`, with the HLD hashes that the approvals
/// and the reviews of the Factory state recorded.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_hld_gaps(app: AppHandle) -> Result<HldGaps, FactoryError> {
    with_facts(&app, |facts| ops::load_gaps_impl(&app, &BUFFER, facts))
}
