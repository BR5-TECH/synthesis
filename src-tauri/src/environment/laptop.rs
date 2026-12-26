//! The environments of a laptop: which ones it knows, which window shows which
//! one, and what each window hears of it (`RNC-remote-connection.md`).

pub mod cloud;
pub mod commands;
mod export;

mod forward;
mod install;
pub mod keep;
mod keys;
pub mod reach;
pub mod record;
#[cfg(feature = "windowless")]
pub mod rehearsal;
pub mod routes;
pub mod setup;
mod sink;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{Emitter, Manager};

use self::keep::{Environment, State, Status};
use self::reach::{Failure, Machines, SshMachines, Transport};
use self::record::EnvironmentRecord;
use super::address;
use super::link::Ended;
use super::protocol::Traffic;
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};
use crate::project_windows::ProjectWindows;
use crate::runtime::AppHandle;

pub const ENVIRONMENT_CHANGED: &str = "environment-changed";
pub const PROJECT_RESYNCED: &str = "project-resynced";
pub const PROJECT_CONTINUED: &str = "project-continued";
pub const PROJECT_TAKEN: &str = "project-taken";

/// How often the laptop looks if it slept.
const SLEEP_CHECK: Duration = Duration::from_secs(5);
const SLEEP_GAP: Duration = Duration::from_secs(10);

/// What a window shows of an environment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub environment: String,
    /// The path of the project on the host, once it is open.
    pub project: Option<String>,
    /// RNC-FR-TAKE: the laptop that shows it now.
    pub taken_by: Option<String>,
}

/// An environment as a surface reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct View {
    #[serde(flatten)]
    pub record: EnvironmentRecord,
    #[serde(flatten)]
    pub status: Status,
    #[serde(rename = "delayMs")]
    pub delay_ms: u64,
    /// RNC-FR-DWPX.
    pub slow: bool,
    /// This laptop cannot unlock the secrets after a restart of the host.
    #[serde(rename = "keyNotKept")]
    pub key_not_kept: bool,
}

#[derive(Default)]
pub struct Environments {
    app: OnceLock<AppHandle>,
    machines: OnceLock<Box<dyn Machines>>,
    running: Mutex<HashMap<String, Arc<Environment>>>,
    /// By window label.
    shown: Mutex<HashMap<String, Shown>>,
    /// Ends the first connection to a host.
    cancels: tokio::sync::Notify,
    /// RNC-FR-SKSW: how many moves need each environment.
    held: Mutex<HashMap<String, usize>>,
}

/// An environment that is wanted also where no window shows it.
pub struct Held {
    all: Arc<Environments>,
    id: String,
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut held = lock(&self.all.held);
        if let Some(count) = held.get_mut(&self.id) {
            *count -= 1;
            if *count == 0 {
                held.remove(&self.id);
            }
        }
    }
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The environments of this application.
pub fn of(app: &AppHandle) -> Arc<Environments> {
    app.state::<Arc<Environments>>().inner().clone()
}

impl Environments {
    /// Test seam: reach other computers than the SSH hosts of the author.
    pub fn use_machines(&self, machines: Box<dyn Machines>) {
        let _ = self.machines.set(machines);
    }

    pub fn machines(&self) -> &dyn Machines {
        self.machines.get_or_init(|| Box::new(SshMachines)).as_ref()
    }

    pub fn app(&self) -> AppHandle {
        self.app.get().expect("the environments start with the application").clone()
    }

    pub fn now_ms(&self) -> u64 {
        crate::compute::manager::system_now_ms()
    }

    pub fn log(
        &self,
        message: &'static str,
        environment: &str,
        transport: Option<Transport>,
        code: &str,
    ) {
        let transport = match transport {
            Some(Transport::Ssh) => "ssh",
            Some(Transport::Direct) => "direct",
            None => "none",
        };
        logging::log_info(
            &self.app(),
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            message,
            log_fields! {
                "environment" => environment, "transport" => transport, "code" => code
            },
        );
    }

    /// RNC-FR-XGUA.
    pub fn log_end(&self, environment: &str, transport: Transport, ended: &Ended) {
        let transport = if transport == Transport::Ssh { "ssh" } else { "direct" };
        let Traffic { sent, sent_packed, received, received_packed } = ended.traffic;
        logging::log_info(
            &self.app(),
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "the connection of an environment ended",
            log_fields! {
                "environment" => environment, "transport" => transport, "code" => ended.why,
                "seconds" => ended.stood.as_secs(),
                "sentBytes" => sent, "sentPackedBytes" => sent_packed,
                "receivedBytes" => received, "receivedPackedBytes" => received_packed
            },
        );
    }

    /// RNC-FR-XGUA.
    fn log_return(&self, environment: &str, how: &str, away: Duration) {
        logging::log_info(
            &self.app(),
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "an environment came back",
            log_fields! {
                "environment" => environment, "code" => how, "awayMs" => away.as_millis() as u64
            },
        );
    }

    // ---- Records -------------------------------------------------------------

    pub fn records(&self) -> Vec<EnvironmentRecord> {
        self.app().state::<GlobalSettingsStore>().load_environments().unwrap_or_default()
    }

    pub fn record(&self, id: &str) -> Result<EnvironmentRecord, Failure> {
        self.records().into_iter().find(|record| record.id == id).ok_or_else(|| {
            Failure::new("environment_unknown", "This environment is not known any more.", true)
        })
    }

    pub fn change_record(&self, id: &str, change: impl FnOnce(&mut EnvironmentRecord)) {
        let changed = self.app().state::<GlobalSettingsStore>().change_environments(|records| {
            if let Some(record) = records.iter_mut().find(|record| record.id == id) {
                change(record);
            }
        });
        if changed.is_err() {
            self.log("the record of an environment could not be stored", id, None, "write_failed");
        }
    }

    pub fn view(&self, record: EnvironmentRecord) -> View {
        let running = lock(&self.running).get(&record.id).cloned();
        let status = running.as_ref().map(|environment| environment.status()).unwrap_or_default();
        let key_not_kept = running
            .as_ref()
            .is_some_and(|one| one.key_not_kept.load(std::sync::atomic::Ordering::SeqCst));
        let link = running.as_ref().map(|environment| &environment.link);
        let delay_ms = link.map(|link| link.delay_ms()).unwrap_or_default();
        let slow = link.is_some_and(|link| *link.slow().borrow());
        View { record, status, delay_ms, slow, key_not_kept }
    }

    /// RNC-FR-STAT.
    pub fn publish(&self, id: &str) {
        if let Ok(record) = self.record(id) {
            let _ = self.app().emit(ENVIRONMENT_CHANGED, self.view(record));
        }
    }

    // ---- Connections ---------------------------------------------------------

    pub fn environment(&self, id: &str) -> Arc<Environment> {
        lock(&self.running).entry(id.to_string()).or_insert_with(|| Environment::new(id)).clone()
    }

    /// Connect to a known environment and wait for the result.
    pub async fn connect(self: &Arc<Self>, id: &str) -> Result<Arc<Environment>, Failure> {
        self.record(id)?;
        let environment = self.environment(id);
        if environment.status().state != State::Connected {
            environment.want(self);
        }
        environment.ready().await?;
        Ok(environment)
    }

    pub fn disconnect(&self, id: &str) {
        let running = lock(&self.running).get(id).cloned();
        if let Some(environment) = running {
            environment.leave(self);
        }
    }

    fn cancel(&self) {
        self.cancels.notify_waiters();
    }

    async fn cancelled(&self) {
        self.cancels.notified().await;
    }

    // ---- Windows -------------------------------------------------------------

    /// Whether a window shows the environment, or a move needs it.
    pub fn shows(&self, id: &str) -> bool {
        self.has_window(id) || lock(&self.held).contains_key(id)
    }

    /// Whether a window shows the environment.
    pub fn has_window(&self, id: &str) -> bool {
        lock(&self.shown).values().any(|shown| shown.environment == id)
    }

    /// RNC-FR-SKSW.
    pub fn hold(self: &Arc<Self>, id: &str) -> Held {
        *lock(&self.held).entry(id.to_string()).or_default() += 1;
        Held { all: self.clone(), id: id.to_string() }
    }

    /// What a window shows. The Settings window shows what its parent shows.
    pub fn shown_in(&self, label: &str) -> Option<Shown> {
        let label = match label {
            crate::settings_window::SETTINGS_WINDOW_LABEL => crate::settings_window::parent_label(),
            label => label.to_string(),
        };
        lock(&self.shown).get(&label).cloned()
    }

    pub fn show(&self, label: &str, shown: Shown) {
        lock(&self.shown).insert(label.to_string(), shown);
    }

    /// RNV-FR-DTCH: the window shows no project of an environment any more. The
    /// project stays open there.
    pub fn release(&self, label: &str) {
        let Some(shown) = lock(&self.shown).remove(label) else { return };
        let running = lock(&self.running).get(&shown.environment).cloned();
        if let Some(environment) = running {
            environment.link.detach(label);
        }
    }

    /// The labels of the windows that hear an event of an environment: those of
    /// the project, or each one where the event names no project.
    fn listeners(&self, id: &str, project: Option<&str>) -> Vec<String> {
        let shown = lock(&self.shown).clone();
        let hears = |shown: &Shown| {
            shown.environment == id
                && shown.taken_by.is_none()
                && project.is_none_or(|project| shown.project.as_deref() == Some(project))
        };
        let mut labels: Vec<String> =
            shown.iter().filter(|(_, shown)| hears(shown)).map(|(l, _)| l.clone()).collect();
        if shown.get(&crate::settings_window::parent_label()).is_some_and(hears) {
            labels.push(crate::settings_window::SETTINGS_WINDOW_LABEL.to_string());
        }
        labels
    }

    pub fn tell(&self, id: &str, project: Option<&str>, name: &str, payload: &Value) {
        for label in self.listeners(id, project) {
            let _ = self.app().emit_to(label.as_str(), name, payload);
        }
    }

    /// RNC-FR-SYNC, RNC-FR-HMQE: tell the windows how the link came back.
    fn came_back(&self, id: &str, event: &str) {
        let windows = lock(&self.shown).clone();
        for (label, shown) in windows {
            if let (true, Some(project)) = (shown.environment == id, &shown.project) {
                if shown.taken_by.is_none() {
                    let payload = json!({ "projectId": address::address_of(id, project) });
                    let _ = self.app().emit_to(label.as_str(), event, payload);
                }
            }
        }
    }

    /// RNC-FR-TRST: whether a window shows this environment. A host names windows,
    /// and it can reach no other one.
    pub fn shows_in(&self, id: &str, label: &str) -> bool {
        self.shown_in(label).is_some_and(|shown| shown.environment == id)
    }

    /// RNC-FR-TAKE.
    pub fn taken(&self, label: &str, by: &str) {
        let project = {
            let mut shown = lock(&self.shown);
            let Some(shown) = shown.get_mut(label) else { return };
            shown.taken_by = Some(by.to_string());
            let project = shown.project.as_ref();
            let address = project.map(|path| address::address_of(&shown.environment, path));
            (address, shown.environment.clone())
        };
        let (project, environment) = project;
        let payload = json!({ "projectId": project, "by": by });
        let _ = self.app().emit_to(label, PROJECT_TAKEN, payload);
        self.log("another laptop took a project over", &environment, None, "ok");
    }

    /// Each window of the environment shows its project again.
    async fn come_back(&self, environment: &Environment) {
        let windows = lock(&self.shown).clone();
        for (label, shown) in windows {
            let (true, None, Some(project)) =
                (shown.environment == environment.id, &shown.taken_by, &shown.project)
            else {
                continue;
            };
            let resumed = environment
                .ask_for(&label, "resume_environment_project", json!({ "path": project }))
                .await;
            match resumed {
                Ok(answer) => {
                    if let Some(by) = answer["takenBy"].as_str() {
                        self.taken(&label, by);
                    }
                }
                Err(error) => {
                    let code = error.split(':').next().unwrap_or_default();
                    self.log("a project could not be shown again", &environment.id, None, code);
                }
            }
        }
    }

    /// RNC-FR-RETR.
    fn look(&self, only: Option<&str>) {
        let running: Vec<_> = lock(&self.running).values().cloned().collect();
        for environment in running {
            if only.is_none_or(|id| id == environment.id) {
                environment.look();
            }
        }
    }
}

/// Start with the application.
pub fn install(app: &AppHandle) {
    let environments = of(app);
    let _ = environments.app.set(app.clone());
    tauri::async_runtime::spawn(async move {
        // The clock of the wall goes on while the laptop sleeps.
        let mut before = std::time::SystemTime::now();
        loop {
            tokio::time::sleep(SLEEP_CHECK).await;
            let now = std::time::SystemTime::now();
            if now.duration_since(before).unwrap_or_default() > SLEEP_CHECK + SLEEP_GAP {
                environments.look(None);
            }
            before = now;
        }
    });
}

/// The parts of the application that are generic over the runtime reach the
/// environments through this. A test of theirs has none.
fn known_to<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<Arc<Environments>> {
    app.try_state::<Arc<Environments>>().map(|state| state.inner().clone())
}

/// Whether a window works in an environment.
pub fn shows_environment<R: tauri::Runtime, M: Manager<R>>(app: &M, label: &str) -> bool {
    app.try_state::<Arc<Environments>>().is_some_and(|all| all.shown_in(label).is_some())
}

/// RNU-FR-BADG: the name of the environment of a project id.
pub fn name_of_environment<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_id: &str,
) -> Option<String> {
    let (id, _) = address::parse(project_id)?;
    let records = app.try_state::<GlobalSettingsStore>()?.load_environments().ok()?;
    records.into_iter().find(|record| record.id == id).map(|record| record.name)
}

/// RNV-FR-DTCH: a window closed, or it holds another project now.
pub fn note_window_left<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) {
    sink::forget_channels(label);
    if let Some(environments) = known_to(app) {
        environments.release(label);
    }
}

/// RNC-FR-RETR: the author came to a window.
pub fn note_focus<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) {
    let Some(environments) = known_to(app) else { return };
    if let Some(shown) = environments.shown_in(label) {
        let environment = environments.environment(&shown.environment);
        if !environment.link.is_up() {
            environments.look(Some(&shown.environment));
        }
    }
}

/// RNC-FR-REOP: keep the list of the environment projects that have a window. A
/// quit closes no project window through the list, so the list stands.
pub fn note_windows<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Some(store) = app.try_state::<GlobalSettingsStore>() else { return };
    let windows = app.state::<ProjectWindows>().entries();
    let addresses = windows
        .into_iter()
        .map(|window| window.project_id)
        .filter(|id| address::parse(id).is_some())
        .collect();
    let _ = store.save_environment_windows(addresses);
}
