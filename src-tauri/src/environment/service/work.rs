//! What the service still works on, and its end where there is nothing
//! (RNV-FR-REST).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tauri::Manager;

use super::hub::Hub;
use crate::environment::host::left_work;
use crate::environment::host::rest::{Rested, REST_MS};
use crate::environment::laptop::cloud::HostWork;
use crate::global_settings::GlobalSettingsStore;
use crate::project_move::records::Copy;
use crate::project_scope::ProjectStores;
use crate::runtime::AppHandle;

const PERIOD: Duration = Duration::from_secs(60);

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

/// Whether the project has work that does not end by itself in a short time: a run, an
/// agent, or a terminal. An update of an index or a fetch is none.
pub fn has_long_work(app: &AppHandle, project: &str) -> bool {
    crate::project_scope::context::run_in(project, || {
        let is_agent = |registry: crate::project_scope::Scoped<_>| {
            let registry: &crate::progress::ProgressRegistry = &registry;
            registry.in_flight().iter().any(|op| op.kind.as_str() == "agent")
        };
        app.try_project_store::<crate::progress::ProgressRegistry>().is_some_and(is_agent)
            || crate::terminals::service::list(app)
                .is_ok_and(|terminals| terminals.iter().any(|t| t.state.is_live()))
            || crate::graduation::any_run_works(app)
    })
}

/// CLH-FR-NVHE: a terminal with input or output. One that is only open does not count.
pub fn terminal_in_use(app: &AppHandle, period: Duration) -> bool {
    let sessions = crate::terminals::service::registry(app).all();
    sessions.iter().any(|session| session.quiet_for() <= period)
}

/// CLH-FR-XIFK, CLH-FR-CDLH: the projects in which a run or a turn works now, and
/// what each project has that is only on this host. `copies` are those that the laptop
/// has now.
pub async fn left_here(hub: &Hub, copies: Vec<Copy>) -> HostWork {
    let Some(app) = hub.app().cloned() else { return HostWork::default() };
    let recents = app.state::<GlobalSettingsStore>().list_recent_projects().unwrap_or_default();
    let mut projects = hub.projects().open;
    projects.extend(recents.into_iter().filter(|r| !r.missing).map(|r| r.path));
    let mut seen = std::collections::HashSet::new();
    projects.retain(|path| seen.insert(path.clone()));
    let working = hub.projects().open.into_iter().filter(|project| {
        crate::project_scope::context::run_in(project, || {
            app.try_project_store::<crate::progress::ProgressRegistry>()
                .is_some_and(|registry| !registry.in_flight().is_empty())
                || crate::graduation::any_run_in_a_turn(&app)
        })
    });
    let working = working.map(|path| name_of(&path)).collect();
    let read = tauri::async_runtime::spawn_blocking(move || {
        let read = |path: &String| left_work::of(&name_of(path), Path::new(path), &copies);
        projects.iter().map(read).collect::<Vec<_>>()
    });
    let read = read.await.ok();
    // What one project does not say, the author must know before a delete.
    let known = read.as_ref().is_some_and(|read| read.iter().all(Result::is_ok));
    if !known {
        hub.log("the work of a project was not read", "", "not_read");
    }
    let projects = read.into_iter().flatten().filter_map(|work| work.ok().flatten()).collect();
    HostWork { known, projects, working }
}

fn name_of(project: &str) -> String {
    project.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string()
}

/// RNC-FR-UPDT: the projects in which an update ends something: a run that works, or
/// a terminal that does not outlive the service. A persistent terminal and a run
/// that waits for its start hold up no update.
pub fn in_a_turn(hub: &Hub) -> Vec<String> {
    let Some(app) = hub.app() else { return Vec::new() };
    let works = |project: &String| {
        crate::project_scope::context::run_in(project, || {
            app.try_project_store::<crate::progress::ProgressRegistry>()
                .is_some_and(|registry| !registry.in_flight().is_empty())
                || crate::graduation::any_run_in_a_turn(app)
                || crate::terminals::service::list(app).is_ok_and(|terminals| {
                    terminals.iter().any(|t| t.state.is_live() && !t.persistent)
                })
        })
    };
    hub.projects().open.into_iter().filter(works).collect()
}

/// Close each project that rests long enough, and answer whether the service has
/// a reason to stay.
async fn check(hub: &Arc<Hub>, rested: &mut Rested) -> bool {
    let busy = in_progress(hub);
    let active = |project: &str| busy.iter().any(|works| works == project) || hub.shows(project);
    for project in rested.over((hub.now_ms)(), &hub.projects().open, active) {
        let _ = hub.stop_project(&project).await;
    }
    hub.has_laptops() || hub.config().direct.enabled || !hub.projects().open.is_empty()
}

pub async fn watch(hub: Arc<Hub>) {
    let mut rested = Rested::default();
    let mut idle_since = None;
    loop {
        tokio::time::sleep(PERIOD).await;
        hub.sweep();
        super::activity::note(&hub, PERIOD);
        if hub.ends_when_idle() && in_a_turn(&hub).is_empty() {
            hub.log("the service starts again after an installation", "", "ok");
            super::end_soon(&hub);
            return;
        }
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
