//! The sign with which a cloud host knows that it is not idle
//! (`CLH-cloud-hosts.md` CLH-FR-NVHE, CLH-FR-TWUH). The service touches a file
//! while there is work, and a timer of the host reads its time
//! (`crate::compute::hosts::setup`).

use std::time::Duration;

use super::hub::Hub;
use crate::compute::hosts::setup::ACTIVITY_FILE;
use crate::factory::orchestrator::{effects::LiveEffects, snapshot::Snapshot, store};
use crate::project_scope::ProjectStores;
use crate::runtime::AppHandle;

/// Touch the file where the host has work. `period` is the time since the last
/// look.
pub fn note(hub: &Hub, period: Duration) {
    if is_active(hub, period) && hub.home.write(ACTIVITY_FILE, "").is_err() {
        hub.log("the activity of the host was not noted", "", "not_written");
    }
}

fn is_active(hub: &Hub, period: Duration) -> bool {
    if hub.has_laptops() {
        return true;
    }
    let Some(app) = hub.app() else { return false };
    hub.projects().open.iter().any(|project| {
        crate::project_scope::context::run_in(project, || {
            let operations = app
                .try_project_store::<crate::progress::ProgressRegistry>()
                .is_some_and(|registry| !registry.in_flight().is_empty());
            operations
                || terminal_in_use(app, period)
                || crate::graduation::any_run_goes_on(app)
                || factory_starts_runs(app)
        })
    })
}

/// A terminal with input or output. One that is only open does not count.
fn terminal_in_use(app: &AppHandle, period: Duration) -> bool {
    let sessions = crate::terminals::service::registry(app).all();
    sessions.iter().any(|session| session.quiet_for() <= period)
}

/// A Factory that is not paused and has an item that starts with no act of the
/// author. The runs that it started count by themselves.
fn factory_starts_runs(app: &AppHandle) -> bool {
    // Most projects have no Factory, and the read of its plan costs time.
    let is_used = store::home(app).is_ok_and(|home| home.dir.is_file(home.state_path()));
    is_used
        && Snapshot::take(app, &LiveEffects)
            .is_ok_and(|snapshot| !snapshot.view.auto_start.is_empty())
}
