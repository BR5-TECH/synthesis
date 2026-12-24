//! What the service still works on, and its end where there is nothing
//! (RNV-FR-REST).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use super::hub::Hub;
use crate::project_scope::ProjectStores;

const PERIOD: Duration = Duration::from_secs(60);
const REST_MS: u64 = 12 * 60 * 60_000;

/// The projects with a run, a turn, a terminal, or another operation now.
pub fn in_progress(hub: &Hub) -> Vec<String> {
    let Some(app) = hub.app() else { return Vec::new() };
    let mut busy = Vec::new();
    for project in hub.projects().open {
        let works = crate::project_scope::context::run_in(&project, || {
            let operations = app
                .try_project_store::<crate::progress::ProgressRegistry>()
                .is_some_and(|registry| !registry.in_flight().is_empty());
            let terminals = crate::terminals::service::list(app)
                .is_ok_and(|terminals| terminals.iter().any(|t| t.state.is_live()));
            operations || terminals || crate::graduation::any_run_works(app)
        });
        if works {
            busy.push(project);
        }
    }
    busy
}

/// Close each project that rests long enough, and answer whether the service has
/// a reason to stay. `rested` holds since when each project rests.
async fn check(hub: &Arc<Hub>, rested: &mut HashMap<String, u64>) -> bool {
    let now = (hub.now_ms)();
    let busy = in_progress(hub);
    let open = hub.projects().open;
    rested.retain(|project, _| open.contains(project));
    for project in open {
        if busy.contains(&project) || hub.shows(&project) {
            rested.remove(&project);
            continue;
        }
        let since = *rested.entry(project.clone()).or_insert(now);
        if now.saturating_sub(since) >= REST_MS {
            let _ = hub.stop_project(&project).await;
        }
    }
    hub.has_laptops() || hub.config().direct.enabled || !hub.projects().open.is_empty()
}

pub async fn watch(hub: Arc<Hub>) {
    let mut rested = HashMap::new();
    let mut idle_since = None;
    loop {
        tokio::time::sleep(PERIOD).await;
        let now = (hub.now_ms)();
        if check(&hub, &mut rested).await {
            idle_since = None;
        } else if now.saturating_sub(*idle_since.get_or_insert(now)) >= REST_MS {
            hub.log("the service ends because nothing is left to do", "", "ok");
            super::end_soon(&hub);
            return;
        }
    }
}
