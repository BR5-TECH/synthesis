//! FOR-FR-CVHC: read the plan of GitHub again while approved work has not
//! started. An issue of another project closes, or a person sets the status
//! `Blocked`, with no event that this application sees. It has no timer: the
//! schedule of the pull request reads calls it.

use tauri::{AppHandle, Runtime};

use crate::logging::{log_info, log_warn, Domain, LogBuffer, BUFFER};

use super::effects::{FactoryEffects, LiveEffects};
use super::model::{ApprovalState, ItemStatus};
use super::plan::PlanSource;
use super::snapshot::Snapshot;

/// Whether an approved item waits, or can start.
fn has_open_work(snapshot: &Snapshot) -> bool {
    use ItemStatus::{Held, Ready, Waiting};
    snapshot.view.items.iter().any(|i| {
        i.approval == ApprovalState::Approved && matches!(i.status, Waiting | Ready | Held)
    })
}

/// Answers whether the plan was read from GitHub.
pub fn refresh_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
) -> bool {
    let Ok(snapshot) = Snapshot::take(app, effects) else { return false };
    if snapshot.plan.source != PlanSource::Github || !has_open_work(&snapshot) {
        return false;
    }
    let domains = [Domain::Backend, Domain::Remote];
    // The last known blockers stay where the read fails, also where the answer is
    // the plan of an earlier read.
    let failed = match crate::delivery::github::load_plan_impl(app, true) {
        Ok(plan) if !plan.stale => None,
        Ok(_) => Some("stale".to_string()),
        Err(e) => Some(e.code),
    };
    if let Some(code) = failed {
        let fields = crate::log_fields! { "code" => code };
        log_warn(app, buffer, &domains, "factory plan not read again", fields);
        return false;
    }
    log_info(app, buffer, &domains, "factory plan read again", crate::log_fields! {});
    super::recompute::schedule(app);
    true
}

pub fn refresh<R: Runtime>(app: &AppHandle<R>) {
    refresh_impl(app, &BUFFER, &LiveEffects);
}
