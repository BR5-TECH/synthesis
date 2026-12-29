//! The environments on cloud hosts: the VM is there before a connection, and the
//! commands of `specifications/core/CLH-cloud-hosts.md`. What the vendor does is
//! in `crate::compute::hosts`.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{Emitter, Manager, State};

use super::commands::{first_connection, forget};
use super::install::Step;
use super::keep::State as LinkState;
use super::reach::{Asks, Failure, Machine};
use super::Environments;
use crate::compute::hosts::life::Woken;
use crate::compute::hosts::need::Computer;
use crate::compute::hosts::{
    suggest, CloudHost, FirstNeed, HostRecord, HostState, Need, Offer, Phase, ProviderOffers,
};
use crate::compute::manager::ComputeManager;
use crate::compute::registry::cloud_host_ssh_id;
use crate::global_settings::GlobalSettingsStore;
use crate::runtime::AppHandle;

pub const CLOUD_HOSTS_CHANGED: &str = "cloud-hosts-changed";
const ERR_HOST_BUSY: &str = "host_busy";
const ERR_CANCELLED: &str = crate::compute::ERR_CANCELLED;

/// CLH-FR-AHML, CLH-FR-ZPXJ: the period of the timer.
const TICK: Duration = Duration::from_secs(60);
/// CLH-FR-RXVQ: how often the scan comes again after a provider that did not
/// answer.
const TICKS_OF_A_SCAN: u64 = 10;

type All<'a> = State<'a, Arc<Environments>>;

fn compute(app: &AppHandle) -> Result<Arc<ComputeManager>, Failure> {
    crate::compute::commands::manager(app)
        .ok_or_else(|| Failure::new("environment_failed", "The cloud hosts cannot be read.", true))
}

fn wire(failure: Failure) -> String {
    format!("{}: {}", failure.code, failure.message)
}

// ---- Before a connection ---------------------------------------------------------

/// CLH-FR-RSKV: start the VM where the SSH host is a cloud host. The answer is
/// why the vendor could not say its state. Then the VM can still answer.
pub(super) async fn awake(
    all: &Environments,
    ssh_host: &str,
    step: &(dyn Fn(Step) + Send + Sync),
) -> Result<Option<Failure>, Failure> {
    let app = all.app();
    let manager = compute(&app)?;
    let Some(host) = manager.hosts.of_ssh_host(ssh_host) else { return Ok(None) };
    let settings = app.state::<GlobalSettingsStore>();
    let woken = manager.wake_host(&settings, &host.id, &|| step(Step::StartMachine)).await?;
    step(Step::Connect);
    Ok(match woken {
        Woken::Ready => None,
        Woken::NotKnown(error) => Some(error.into()),
    })
}

/// Which failure the author reads: `failure` of the connection, or the `doubt` that
/// was there before it. A failure that only the author corrects says more.
pub(super) fn reason(doubt: Option<Failure>, failure: Failure) -> Failure {
    match doubt {
        Some(doubt) if !failure.fatal => doubt,
        _ => failure,
    }
}

impl Environments {
    /// Open an SSH host, and start its VM first where it is a cloud host.
    pub(super) async fn open_host(
        &self,
        host: &str,
        asks: Asks<'_>,
        step: &(dyn Fn(Step) + Send + Sync),
    ) -> Result<Arc<dyn Machine>, Failure> {
        let doubt = awake(self, host, step).await?;
        let opened = self.machines().open(&self.app(), host, asks).await;
        opened.map_err(|failure| reason(doubt, failure))
    }
}

/// CLH-FR-ZPXJ: the author signed in again, or entered a new token. The windows
/// that wait for a cloud host of this provider try again.
pub fn provider_corrected<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    manager: &ComputeManager,
    provider: &str,
) {
    // CLH-FR-RXVQ: the scan of the start possibly got no answer.
    manager.hosts.ask_scan();
    let Some(all) = super::known_to(app) else { return };
    for id in manager.hosts.of_provider(provider).into_iter().filter_map(|h| h.environment) {
        let environment = all.environment(&id);
        if environment.status().state == LinkState::Failed && all.shows(&id) {
            environment.want(&all);
        }
    }
}

// ---- The timer -------------------------------------------------------------------

/// Start with the application.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Ok(manager) = compute(&app) else { return };
        let teller = app.clone();
        manager.hosts.listen(move || {
            let _ = teller.emit(CLOUD_HOSTS_CHANGED, ());
        });
        let settings = app.state::<GlobalSettingsStore>();
        let mut timer = tokio::time::interval(TICK);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut complete = true;
        let mut told = Vec::new();
        let mut tick = 0u64;
        loop {
            timer.tick().await;
            // A service of an environment makes no cloud host.
            let again = !complete && tick.is_multiple_of(TICKS_OF_A_SCAN);
            tick = tick.wrapping_add(1);
            if cfg!(feature = "desktop") && (manager.hosts.take_scan((manager.now_ms)()) || again) {
                if let Ok(providers) = manager.registry.list(&settings) {
                    complete = manager.scan_hosts(&providers).await;
                }
            }
            manager.tick_hosts(&settings).await;
            if let Some(all) = super::known_to(&app) {
                let hosts = manager.hosts.read().hosts.into_iter().filter_map(|h| h.environment);
                hosts.filter(|id| all.has_window(id)).for_each(|id| manager.hosts.note_use(&id));
            }
            let unused = manager.hosts.unused((manager.now_ms)()).into_iter().map(|host| host.id);
            let unused: Vec<String> = unused.collect();
            if unused != told {
                let _ = app.emit(crate::compute::commands::NOTICES_EVENT, ());
                // A window of an environment hears only this one.
                let _ = app.emit(CLOUD_HOSTS_CHANGED, ());
                told = unused;
            }
        }
    });
}

// ---- Offers ----------------------------------------------------------------------

#[tauri::command]
pub async fn suggest_host_need(project: Option<String>, all: All<'_>) -> Result<FirstNeed, String> {
    let app = all.app();
    let manager = compute(&app).map_err(wire)?;
    let providers = manager.registry.list(&app.state::<GlobalSettingsStore>());
    let providers = providers.map_err(|error| error.wire())?;
    let read = tauri::async_runtime::spawn_blocking(move || {
        suggest(&manager.hosts.read(), &providers, project.as_deref(), Computer::this())
    });
    read.await.map_err(|error| error.to_string())
}

/// With `host`, the sizes that this cloud host can change to.
#[tauri::command]
pub async fn find_host_offers(
    need: Need,
    host: Option<String>,
    all: All<'_>,
) -> Result<Vec<ProviderOffers>, String> {
    let app = all.app();
    let manager = compute(&app).map_err(wire)?;
    let providers = manager.registry.list(&app.state::<GlobalSettingsStore>());
    let providers = providers.map_err(|error| error.wire())?;
    let host = host.map(|id| manager.hosts.get(&id)).transpose().map_err(|e| e.wire())?;
    Ok(manager.host_offers(&providers, &need, host.as_ref()).await)
}

// ---- Creation --------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct Created {
    pub host: CloudHost,
    /// The id of the environment on the host.
    pub environment: String,
}

fn cancelled() -> Failure {
    Failure::new(ERR_CANCELLED, "The creation of the VM was cancelled.", true)
}

/// Make the VM, install the service, and connect one time.
async fn make(all: &Arc<Environments>, id: &str) -> Result<Created, Failure> {
    let app = all.app();
    let manager = compute(&app)?;
    let settings = app.state::<GlobalSettingsStore>();
    let install = |ssh_host: String| async move { first_connection(all, &ssh_host, false).await };
    let made = make_with(&manager, &settings, id, install, || delete(all, id)).await;
    made.inspect_err(|failure| all.log("a cloud host was not made", "", None, &failure.code))
}

/// CLH-FR-BUPP: a creation that fails leaves no VM. `install` gives the environment
/// on the SSH host, and `delete` ends the host.
pub(crate) async fn make_with<I, D>(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    id: &str,
    install: impl FnOnce(String) -> I,
    delete: impl FnOnce() -> D,
) -> Result<Created, Failure>
where
    I: std::future::Future<Output = Result<String, Failure>>,
    D: std::future::Future<Output = Result<(), Failure>>,
{
    let signal = manager.hosts.cancel_signal(id);
    let work = manager.creates_host(id);
    let made = async {
        let host = manager.build_host(settings, id).await?;
        manager.hosts.show(id, Phase::InstallService, None);
        let environment = tokio::select! {
            found = install(host.ssh_host()) => found?,
            () = signal.cancelled() => return Err(cancelled()),
        };
        manager.finish_host(id, &environment)?;
        Ok(environment)
    };
    let made: Result<String, Failure> = made.await;
    drop(work);
    match made {
        Ok(environment) => {
            let host = manager.hosts.get(id)?;
            Ok(Created { host: manager.hosts.view(host), environment })
        }
        Err(failure) => {
            let failure = if failure.code == ERR_CANCELLED { cancelled() } else { failure };
            match delete().await {
                Ok(()) => Err(failure),
                // The author must read this, also where the author cancelled.
                Err(kept) => Err(Failure {
                    message: format!(
                        "{} The VM is not deleted yet. The application tries again each minute.",
                        failure.message
                    ),
                    ..kept
                }),
            }
        }
    }
}

/// CLH-FR-YNAF. `need` and `project` are what the author chose from, for the next
/// time (CLH-FR-RACB).
#[tauri::command]
pub async fn create_cloud_host(
    provider_id: String,
    offer: Offer,
    name: String,
    need: Option<Need>,
    project: Option<String>,
    all: All<'_>,
) -> Result<Created, String> {
    let all = all.inner().clone();
    let app = all.app();
    let manager = compute(&app).map_err(wire)?;
    let settings = app.state::<GlobalSettingsStore>();
    let begun = manager.begin_host(&settings, &provider_id, offer, &name).await;
    let host = begun.map_err(|error| error.wire())?;
    if let (Some(need), Some(project)) = (need, project) {
        manager.note_need(&project, need);
    }
    make(&all, &host.id).await.map_err(wire)
}

/// CLH-FR-BUPP: go on with a creation that the end of the application broke off.
#[tauri::command]
pub async fn continue_cloud_host_creation(host: String, all: All<'_>) -> Result<Created, String> {
    let all = all.inner().clone();
    let manager = compute(&all.app()).map_err(wire)?;
    let record = manager.hosts.get(&host).map_err(|error| error.wire())?;
    match manager.hosts.state(&record) {
        HostState::Incomplete => make(&all, &host).await.map_err(wire),
        _ => Err("provider_invalid: The creation of this cloud host is not interrupted.".into()),
    }
}

/// CLH-FR-BUPP.
#[tauri::command]
pub async fn cancel_cloud_host_creation(host: String, all: All<'_>) -> Result<(), String> {
    let all = all.inner().clone();
    let manager = compute(&all.app()).map_err(wire)?;
    if manager.hosts.find(&host).is_some_and(|host| host.ready) {
        return Err("provider_invalid: This cloud host is complete. Delete it.".into());
    }
    delete(&all, &host).await.map_err(wire)
}

// ---- Life ------------------------------------------------------------------------

/// The state comes from the last look. A look that is old starts another one, and
/// `cloud-hosts-changed` tells its result.
#[tauri::command]
pub async fn list_cloud_hosts(all: All<'_>) -> Result<Vec<CloudHost>, String> {
    let app = all.app();
    let manager = compute(&app).map_err(wire)?;
    let hosts = manager.hosts.views();
    tauri::async_runtime::spawn(async move {
        manager.look_at_hosts(&app.state::<GlobalSettingsStore>()).await;
    });
    Ok(hosts)
}

#[tauri::command]
pub async fn start_cloud_host(host: String, all: All<'_>) -> Result<(), String> {
    let app = all.app();
    let manager = compute(&app).map_err(wire)?;
    let started = manager.start_host(&app.state::<GlobalSettingsStore>(), &host).await;
    started.map_err(|error| error.wire())
}

fn busy(message: impl Into<String>) -> Failure {
    Failure::new(ERR_HOST_BUSY, message, true)
}

/// CLH-FR-XIFK: refuse where a run or a turn works on the host, and where that is
/// not known.
async fn refuse_busy(
    all: &Arc<Environments>,
    manager: &ComputeManager,
    host: &HostRecord,
) -> Result<(), Failure> {
    manager.look_at_hosts(&all.app().state::<GlobalSettingsStore>()).await;
    let host = manager.hosts.get(&host.id)?;
    let Some(environment) = &host.environment else { return Ok(()) };
    if matches!(manager.hosts.state(&host), HostState::Stopped | HostState::Gone) {
        return Ok(());
    }
    may_stop(work_of(all, environment).await)
}

fn may_stop(work: Option<HostWork>) -> Result<(), Failure> {
    let Some(work) = work else {
        return Err(busy(
            "The host does not answer, so it is not known if a run works there. Confirm to go on without that answer.",
        ));
    };
    match work.working.is_empty() {
        true => Ok(()),
        false => Err(busy(format!(
            "A run or an agent works on this host in {}. It continues after the next start.",
            work.working.join(", ")
        ))),
    }
}

#[tauri::command]
pub async fn stop_cloud_host(
    host: String,
    even_busy: Option<bool>,
    all: All<'_>,
) -> Result<(), String> {
    let all = all.inner().clone();
    let app = all.app();
    let manager = compute(&app).map_err(wire)?;
    let record = manager.hosts.get(&host).map_err(|error| error.wire())?;
    if even_busy != Some(true) {
        refuse_busy(&all, &manager, &record).await.map_err(wire)?;
    }
    // A connection that comes back would start the VM again.
    if let Some(environment) = &record.environment {
        all.disconnect(environment);
    }
    let stopped = manager.stop_host(&app.state::<GlobalSettingsStore>(), &host).await;
    stopped.map_err(|error| error.wire())
}

/// The windows of the environment wait for the VM and connect again by themselves.
#[tauri::command]
pub async fn resize_cloud_host(
    host: String,
    offer: Offer,
    even_busy: Option<bool>,
    all: All<'_>,
) -> Result<(), String> {
    let all = all.inner().clone();
    let app = all.app();
    let manager = compute(&app).map_err(wire)?;
    let record = manager.hosts.get(&host).map_err(|error| error.wire())?;
    if even_busy != Some(true) {
        refuse_busy(&all, &manager, &record).await.map_err(wire)?;
    }
    let resized = manager.resize_host(&app.state::<GlobalSettingsStore>(), &host, offer).await;
    resized.map_err(|error| error.wire())
}

#[tauri::command]
pub async fn set_cloud_host_idle_stop(host: String, on: bool, all: All<'_>) -> Result<(), String> {
    let app = all.app();
    let manager = compute(&app).map_err(wire)?;
    let set = manager.set_host_idle_stop(&app.state::<GlobalSettingsStore>(), &host, on).await;
    set.map_err(|error| error.wire())
}

/// CLH-FR-CDLH: what a delete of the host loses.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HostWork {
    /// Whether the host answered.
    pub known: bool,
    /// Only the projects with something that is nowhere else.
    pub projects: Vec<ProjectWork>,
    /// The names of the projects in which a run or a turn works now.
    pub working: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectWork {
    pub name: String,
    /// The path on the host.
    pub path: String,
    /// The commits that are on no remote.
    pub commits: usize,
    pub uncommitted: usize,
    /// The tasks, discussions, and runs that changed after the last move.
    pub records: usize,
    pub stashes: usize,
}

/// CLH-FR-QMTU: a move brought a project to an environment.
pub fn note_use(app: &AppHandle, environment: &str) {
    if let Ok(manager) = compute(app) {
        manager.hosts.note_use(environment);
    }
}

/// Ask the service. A connection that is there only for this ends again.
async fn work_of(all: &Arc<Environments>, environment: &str) -> Option<HostWork> {
    let was_there = all.environment(environment).status().state == LinkState::Connected;
    let connected = all.connect(environment).await.ok()?;
    let (app, id) = (all.app(), environment.to_string());
    let copies =
        tauri::async_runtime::spawn_blocking(move || crate::project_move::copies_here(&app, &id));
    let copies = json!({ "copies": copies.await.unwrap_or_default() });
    let answer = connected.ask("check_environment_work", copies).await;
    if !was_there && !all.shows(environment) {
        all.disconnect(environment);
    }
    let work: Value = answer.ok()?;
    serde_json::from_value(work).ok()
}

#[tauri::command]
pub async fn check_cloud_host_work(host: String, all: All<'_>) -> Result<HostWork, String> {
    let all = all.inner().clone();
    let manager = compute(&all.app()).map_err(wire)?;
    let settings = all.app();
    manager.look_at_hosts(&settings.state::<GlobalSettingsStore>()).await;
    // A question does not start a VM that the author or its idle time stopped.
    let is_on = |host: &HostRecord| {
        !matches!(manager.hosts.state(host), HostState::Stopped | HostState::Gone)
    };
    let environment = manager.hosts.find(&host).filter(is_on).and_then(|host| host.environment);
    let Some(environment) = environment else { return Ok(HostWork::default()) };
    Ok(work_of(&all, &environment).await.unwrap_or_default())
}

/// CLH-FR-AHML: the environment of the laptop first, so nothing starts the VM
/// again, and then the VM.
async fn delete(all: &Arc<Environments>, id: &str) -> Result<(), Failure> {
    let app = all.app();
    let manager = compute(&app)?;
    manager.end_host(id)?;
    drop_environments(all, id)?;
    manager.delete_host(&app.state::<GlobalSettingsStore>(), id).await?;
    Ok(())
}

/// Forget the environments whose SSH host is this cloud host.
fn drop_environments(all: &Arc<Environments>, id: &str) -> Result<(), Failure> {
    let ssh_host = cloud_host_ssh_id(id);
    for record in all.records().into_iter().filter(|r| r.ssh_host.as_ref() == Some(&ssh_host)) {
        forget(all, &record.id)
            .map_err(|message| Failure::new("environment_failed", message, false))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_cloud_host(host: String, all: All<'_>) -> Result<(), String> {
    let all = all.inner().clone();
    delete(&all, &host).await.map_err(|failure| {
        let again = "The application tries to delete the VM again each minute.";
        format!("{}: {} {again}", failure.code, failure.message)
    })
}

/// CLH-FR-PFCG.
#[tauri::command]
pub async fn forget_cloud_host(host: String, all: All<'_>) -> Result<(), String> {
    let all = all.inner().clone();
    let app = all.app();
    let manager = compute(&app).map_err(wire)?;
    let settings = app.state::<GlobalSettingsStore>();
    if manager.is_host_gone(&settings, &host).await.map_err(|error| error.wire())? {
        drop_environments(&all, &host).map_err(wire)?;
        manager.forget_host(&settings, &host).map_err(|error| error.wire())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::ERR_LOGIN;

    // CLH-FR-XIFK: work on the host, and a host that does not say it, need the
    // confirmation of the author.
    #[test]
    fn only_a_host_with_no_work_stops_at_once() {
        let with = |names: &[&str]| {
            let working = names.iter().map(|name| name.to_string()).collect();
            Some(HostWork { working, ..Default::default() })
        };
        for (work, says) in [
            (with(&[]), None),
            (with(&["widgets"]), Some("in widgets")),
            (None, Some("does not answer")),
        ] {
            let refused = may_stop(work).err();
            assert_eq!(refused.as_ref().map(|r| r.code.as_str()), says.map(|_| ERR_HOST_BUSY));
            assert!(refused.is_none_or(|r| r.message.contains(says.unwrap())));
        }
    }

    // CLH-FR-ZPXJ, CLH-FR-PFCG: what the vendor said before a connection is the
    // reason of its failure, unless the author must correct that one.
    #[test]
    fn the_author_reads_the_first_cause() {
        let of = |code: &str, fatal| Failure::new(code, "", fatal);
        for (doubt, failure, expected) in [
            (None, of("ssh_unreachable", false), "ssh_unreachable"),
            (Some(of(ERR_LOGIN, true)), of("ssh_unreachable", false), ERR_LOGIN),
            (Some(of(ERR_LOGIN, true)), of("host_key_mismatch", true), "host_key_mismatch"),
        ] {
            assert_eq!(reason(doubt, failure).code, expected);
        }
    }
}
