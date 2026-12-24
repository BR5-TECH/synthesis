//! The middle of the service: which laptops are connected, what their windows
//! show, and how a command, an event, and a stream find their way
//! (RNC-FR-ROUT … RNC-FR-TAKE).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::ipc::{InvokeBody, InvokeResponseBody};
use tauri::{Emitter, Listener, Manager};
use tokio::sync::Notify;

use super::containers::Containers;
use super::home::Home;
use super::record::{Config, Ended, Projects};
use super::vault::{Mode, Secrets};
use crate::environment::events::{ENVIRONMENT_EVENTS, NOTIFICATION, OPEN_URL};
use crate::environment::pairing::Book;
use crate::environment::protocol::{Host, Laptop, Message, Outbox};
use crate::environment::tls::{random_text, Identity};
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};
use crate::runtime::AppHandle;

const IDENTITY: &str = "identity.json";
const CONFIG: &str = "config.json";
const PROJECTS: &str = "projects.json";
/// An event with no content, for `send_held_events`.
const HELD_EVENTS: &str = "environment-held-events";
/// The window of the service itself. No laptop has it.
const OWN_WINDOW: &str = "service";
/// How long the last answer of a connection has to go out.
const ANSWER_TIME: Duration = Duration::from_millis(500);
/// RNC-FR-ONCE: how long a large answer waits for a laptop that does not confirm
/// it. A small one stays, because a laptop can sleep for days.
const ANSWER_KEPT_MS: u64 = 10 * 60_000;
const SMALL_ANSWER: usize = 64 * 1024;

/// What a command gave: the body and whether it is bytes, or its error.
pub type Outcome = Result<(bool, Vec<u8>), Value>;
pub type Respond = Box<dyn FnOnce(Outcome) + Send>;

pub fn failure(code: &str, message: &str) -> Value {
    Value::String(format!("{code}: {message}"))
}

pub fn answer(value: &impl serde::Serialize) -> Outcome {
    serde_json::to_vec(value)
        .map(|body| (false, body))
        .map_err(|_| failure("environment_failed", "The answer could not be written."))
}

pub struct Session {
    pub laptop: Laptop,
    pub outbox: Outbox,
    /// The windows of the laptop, each with the project that it shows.
    pub windows: HashMap<String, Option<String>>,
    /// RNC-FR-BLDI: the two builds are the same.
    pub fits: bool,
    pub direct: bool,
}

enum Kept {
    Running,
    Done {
        ok: bool,
        raw: bool,
        body: Vec<u8>,
        at_ms: u64,
    },
    /// It ran, and its answer is gone. The id stays, so it does not run again.
    Dropped,
}

pub struct Hub {
    pub home: Home,
    pub secrets: Secrets,
    /// The agent containers that this service or an earlier one started.
    pub containers: Arc<Containers>,
    started_at: String,
    pub identity: Identity,
    /// This start of the service.
    pub run: String,
    pub book: Mutex<Book>,
    app: OnceLock<AppHandle>,
    config: Mutex<Config>,
    projects: Mutex<Projects>,
    sessions: Mutex<HashMap<u64, Session>>,
    next_session: std::sync::atomic::AtomicU64,
    /// By laptop and request.
    answers: Mutex<HashMap<(String, String), Kept>>,
    /// The label of each hidden window: the laptop and its window.
    labels: Mutex<HashMap<String, (String, String)>>,
    /// One project is mounted at a time, so a start of the service and a laptop
    /// do not mount the same one together.
    mounting: tokio::sync::Mutex<()>,
    /// Set when the work of the projects started.
    started: std::sync::atomic::AtomicBool,
    /// Tells the listener that its setup changed.
    pub direct_changed: Notify,
    /// Whether the service listens on the network now.
    pub listens: tokio::sync::watch::Sender<bool>,
    pub now_ms: fn() -> u64,
    /// RNV-FR-HLOG, as the last change of the mode or the start found it.
    autostart: Mutex<super::autostart::Autostart>,
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The field that names the project of a payload.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tag {
    #[serde(default)]
    project_id: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunChanged {
    project_id: String,
    run_id: String,
    state: String,
}

impl Hub {
    pub fn open(home: Home) -> Result<Arc<Self>, String> {
        let identity = match home.read(IDENTITY) {
            Some(text) => Identity::from_text(&text)?,
            // A key that is there and cannot be read is no reason for a new one:
            // the laptops know this environment by it.
            None if home.exists(IDENTITY) => {
                return Err("the identity key cannot be read".to_string())
            }
            None => {
                let made = Identity::generate()?;
                home.write(IDENTITY, &made.to_text())?;
                made
            }
        };
        Ok(Arc::new(Self {
            secrets: Secrets::open(home.clone()),
            containers: Arc::new(Containers::open(home.clone())),
            started_at: crate::notes::now_rfc3339(),
            identity,
            run: random_text(8),
            book: Mutex::default(),
            app: OnceLock::new(),
            config: Mutex::new(home.read_json(CONFIG)),
            projects: Mutex::new(home.read_json(PROJECTS)),
            sessions: Mutex::default(),
            next_session: Default::default(),
            answers: Mutex::default(),
            labels: Mutex::default(),
            mounting: Default::default(),
            started: Default::default(),
            direct_changed: Notify::new(),
            listens: tokio::sync::watch::Sender::new(false),
            now_ms: crate::compute::manager::system_now_ms,
            autostart: Mutex::new(super::autostart::Autostart::Off),
            home,
        }))
    }

    /// Connect the hub to the backend: every event of it goes to the laptops.
    pub fn attach_backend(self: &Arc<Self>, app: &AppHandle) {
        let _ = self.app.set(app.clone());
        for name in ENVIRONMENT_EVENTS.iter().copied().chain([NOTIFICATION, OPEN_URL]) {
            let hub = Arc::downgrade(self);
            app.listen_any(name, move |event| {
                if let Some(hub) = hub.upgrade() {
                    hub.event(name, event.payload());
                }
            });
        }
        app.listen_any(HELD_EVENTS, |_| {});
    }

    /// Tauri holds an event back while another thread emits one, and gives it to
    /// the listeners after the next event that has a listener. That one can be
    /// long in coming, so a connected laptop asks for the held events
    /// (RNC-FR-EVTS).
    pub fn send_held_events(&self) {
        if let Some(app) = self.app() {
            let _ = app.emit(HELD_EVENTS, ());
        }
    }

    pub fn app(&self) -> Option<&AppHandle> {
        self.app.get()
    }

    pub fn log(&self, message: &'static str, laptop: &str, code: &str) {
        let Some(app) = self.app() else { return };
        logging::log_info(
            app,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            message,
            log_fields! { "laptop" => laptop, "code" => code },
        );
    }

    pub fn config(&self) -> Config {
        lock(&self.config).clone()
    }

    pub fn change_config<T>(&self, change: impl FnOnce(&mut Config) -> T) -> Result<T, String> {
        let mut config = lock(&self.config);
        let mut next = config.clone();
        let answer = change(&mut next);
        self.home.write_json(CONFIG, &next)?;
        *config = next;
        Ok(answer)
    }

    pub fn projects(&self) -> Projects {
        lock(&self.projects).clone()
    }

    pub fn change_projects<T>(&self, change: impl FnOnce(&mut Projects) -> T) -> T {
        let mut projects = lock(&self.projects);
        let answer = change(&mut projects);
        if self.home.write_json(PROJECTS, &*projects).is_err() {
            self.log("the projects of the environment could not be stored", "", "write_failed");
        }
        answer
    }

    /// What the service says of itself.
    pub fn host(&self) -> Host {
        let settings = self
            .app()
            .and_then(|app| app.try_state::<crate::global_settings::GlobalSettingsStore>());
        Host {
            environment: self.identity.id(),
            name: crate::environment::computer_name(),
            user: std::env::var("USER").unwrap_or_default(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            build: crate::environment::build::BUILD_ID.to_string(),
            build_time: crate::environment::build::build_time(),
            run: self.run.clone(),
            locked: self.secrets.is_locked(),
            has_settings: settings.is_some_and(|store| {
                store.load_agentic_registry().is_ok_and(|(records, _)| !records.is_empty())
                    || store.load_github_token_registry().is_ok_and(|records| !records.is_empty())
            }),
        }
    }

    // ---- Sessions ------------------------------------------------------------

    pub fn join(&self, session: Session) -> u64 {
        let number = self.next_session.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        lock(&self.sessions).insert(number, session);
        number
    }

    /// The laptop is gone since `heard_ms`. What happened after that did not reach
    /// it, also where the service did not know yet (RNV-FR-AWAY).
    pub fn leave(&self, session: u64, heard_ms: u64) {
        let Some(left) = lock(&self.sessions).remove(&session) else { return };
        if self.projects().missed_since(&left.laptop.id, heard_ms) {
            self.change_projects(|projects| projects.forget_seen(&left.laptop.id, heard_ms));
        }
    }

    pub fn has_laptops(&self) -> bool {
        !lock(&self.sessions).is_empty()
    }

    /// The name that a connected laptop gave itself.
    pub fn name_of(&self, laptop: &str) -> String {
        let sessions = lock(&self.sessions);
        let known = sessions.values().find(|s| s.laptop.id == laptop);
        known.map(|s| s.laptop.name.clone()).unwrap_or_default()
    }

    pub fn shows(&self, project: &str) -> bool {
        lock(&self.sessions)
            .values()
            .any(|s| s.windows.values().flatten().any(|shown| shown == project))
    }

    /// Run something for each session that `which` accepts.
    fn each(&self, which: impl Fn(&Session) -> bool, act: impl Fn(&Session)) -> usize {
        let sessions = lock(&self.sessions);
        let chosen: Vec<_> = sessions.values().filter(|session| which(session)).collect();
        chosen.iter().for_each(|session| act(session));
        chosen.len()
    }

    /// RNC-FR-LAPT, RNC-FR-DOFF: end the direct connections of one laptop, or of
    /// each one. The laptop that asked for it gets its answer first.
    pub fn end_direct(self: &Arc<Self>, laptop: Option<&str>, asked_by: &str) {
        let chosen = |s: &Session| s.direct && laptop.is_none_or(|known| s.laptop.id == known);
        self.each(|s| chosen(s) && s.laptop.id != asked_by, |s| s.outbox.close());
        let mut last = Vec::new();
        for session in lock(&self.sessions).values().filter(|s| chosen(s)) {
            last.push(session.outbox.clone());
        }
        if !last.is_empty() {
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(ANSWER_TIME).await;
                last.iter().for_each(|outbox| outbox.close());
            });
        }
    }

    /// RNV-FR-LCKD: every connected laptop keeps the key.
    pub fn share_key(&self) {
        if let Some(key) = self.secrets.key_text() {
            self.each(
                |s| s.fits,
                |s| {
                    s.outbox.send(Message::VaultKey { key: key.clone() }, Vec::new());
                },
            );
        }
    }

    /// RNC-FR-TAKE: `window` of the laptop shows the project from here on, and no
    /// window of another laptop does. The link can be another one than that of the
    /// request, because a project takes a while to open.
    fn show(&self, laptop: &str, window: &str, project: &str) {
        let mut sessions = lock(&self.sessions);
        let own = sessions.iter().filter(|(_, s)| s.laptop.id == laptop);
        let Some((session, laptop)) =
            own.max_by_key(|(number, _)| **number).map(|(n, s)| (*n, s.laptop.clone()))
        else {
            return;
        };
        for (number, other) in sessions.iter_mut() {
            let lost: Vec<String> = other
                .windows
                .iter()
                .filter(|(name, shown)| {
                    shown.as_deref() == Some(project)
                        && !(*number == session && name.as_str() == window)
                })
                .map(|(name, _)| name.clone())
                .collect();
            for name in lost {
                other.windows.insert(name.clone(), None);
                // A laptop that connected again shows its own window still.
                if other.laptop.id != laptop.id {
                    let taken = Message::Taken { window: name, by: laptop.name.clone() };
                    other.outbox.send(taken, Vec::new());
                }
            }
        }
        // A window that closed in the meantime shows nothing.
        let own = sessions.get_mut(&session).and_then(|own| own.windows.get_mut(window));
        if let Some(shown) = own {
            *shown = Some(project.to_string());
        }
    }

    /// RNC-FR-TAKE: the other laptop that shows the project now.
    fn shown_by_other(&self, laptop: &str, project: &str) -> Option<String> {
        lock(&self.sessions)
            .values()
            .find(|s| {
                s.laptop.id != laptop && s.windows.values().flatten().any(|shown| shown == project)
            })
            .map(|s| s.laptop.name.clone())
    }

    /// A window that asks for something gets the streams and events of it.
    fn know_window(&self, session: u64, window: &str) {
        if let Some(session) = lock(&self.sessions).get_mut(&session) {
            session.windows.entry(window.to_string()).or_default();
        }
    }

    pub fn hide(&self, session: u64, window: &str) {
        if let Some(session) = lock(&self.sessions).get_mut(&session) {
            session.windows.remove(window);
        }
    }

    // ---- Events and streams --------------------------------------------------

    fn event(self: &Arc<Self>, name: &str, payload: &str) {
        let project = serde_json::from_str::<Tag>(payload).ok().and_then(|tag| tag.project_id);
        if name == crate::graduation::GRADUATION_RUN_CHANGED {
            if let Ok(change) = serde_json::from_str::<RunChanged>(payload) {
                self.note_run(change);
            }
        }
        let shows = |session: &Session| {
            session.fits
                && project
                    .as_deref()
                    .is_none_or(|id| session.windows.values().flatten().any(|p| p == id))
        };
        self.each(shows, |session| {
            let message = Message::Event { name: name.to_string(), project: project.clone() };
            session.outbox.send(message, payload.as_bytes().to_vec());
        });
    }

    /// RNV-FR-AWAY.
    fn note_run(&self, change: RunChanged) {
        let seen_by: Vec<String> = lock(&self.sessions)
            .values()
            .filter(|s| s.windows.values().flatten().any(|shown| *shown == change.project_id))
            .map(|s| s.laptop.id.clone())
            .collect();
        let row = Ended {
            project: change.project_id,
            run_id: change.run_id,
            // The run is read when a laptop asks, and not under this event.
            title: String::new(),
            state: change.state,
            at_ms: (self.now_ms)(),
            seen_by,
        };
        self.change_projects(|projects| projects.note_run(row));
    }

    /// RNC-FR-STRM: one message of a channel, from the hidden window `label`.
    pub fn channel(&self, label: &str, channel: u32, body: &InvokeResponseBody) {
        let Some((laptop, window)) = lock(&self.labels).get(label).cloned() else { return };
        let (raw, bytes) = match body {
            InvokeResponseBody::Json(text) => (false, text.as_bytes().to_vec()),
            InvokeResponseBody::Raw(bytes) => (true, bytes.clone()),
        };
        self.each(
            |s| s.laptop.id == laptop && s.windows.contains_key(&window),
            |s| {
                let message = Message::Channel { window: window.clone(), channel, raw };
                s.outbox.send(message, bytes.clone());
            },
        );
    }

    // ---- Commands ------------------------------------------------------------

    /// The hidden window that stands for a window of a laptop.
    fn label(&self, laptop: &str, window: &str) -> String {
        let clean: String = window
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
            .collect();
        let label = format!("{}-{clean}", laptop.get(..12).unwrap_or(laptop));
        lock(&self.labels).insert(label.clone(), (laptop.to_string(), window.to_string()));
        label
    }

    /// Run one command of the application.
    fn dispatch(
        &self,
        label: &str,
        cmd: &str,
        body: InvokeBody,
        headers: Vec<(String, String)>,
        respond: Respond,
    ) {
        let Some(app) = self.app() else {
            respond(Err(failure("environment_failed", "The service is not ready.")));
            return;
        };
        crate::runtime::windowless::call::call(app, label, cmd, body, headers, move |answer| {
            respond(answer.map(|body| match body {
                InvokeResponseBody::Json(text) => (false, text.into_bytes()),
                InvokeResponseBody::Raw(bytes) => (true, bytes),
            }))
        });
    }

    /// Run a command for the service itself and wait for it.
    pub async fn call(&self, label: &str, cmd: &str, args: Value) -> Result<Value, Value> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let respond = Box::new(move |outcome| {
            let _ = sender.send(outcome);
        });
        self.dispatch(label, cmd, InvokeBody::Json(args), Vec::new(), respond);
        match receiver.await {
            Ok(Ok((false, body))) => Ok(serde_json::from_slice(&body).unwrap_or(Value::Null)),
            Ok(Ok((true, _))) => Ok(Value::Null),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(failure("environment_failed", "The command gave no answer.")),
        }
    }

    pub async fn call_own(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        self.call(OWN_WINDOW, cmd, args).await
    }

    /// RNC-FR-ONCE: whether the request is new. An answer that stands goes out
    /// again.
    fn is_new(&self, laptop: &str, id: &str) -> bool {
        let now = (self.now_ms)();
        let mut answers = lock(&self.answers);
        answers.values_mut().for_each(|kept| match kept {
            Kept::Running | Kept::Dropped => {}
            Kept::Done { at_ms, body, .. } => {
                if body.len() > SMALL_ANSWER && now.saturating_sub(*at_ms) >= ANSWER_KEPT_MS {
                    *kept = Kept::Dropped;
                }
            }
        });
        let key = (laptop.to_string(), id.to_string());
        match answers.get(&key) {
            None => {
                answers.insert(key, Kept::Running);
                return true;
            }
            Some(Kept::Running) => {}
            Some(Kept::Done { ok, raw, body, .. }) => {
                let message = Message::Answer { id: id.to_string(), ok: *ok, raw: *raw };
                let body = body.clone();
                drop(answers);
                self.to_laptop(laptop, message, body);
            }
            Some(Kept::Dropped) => {
                drop(answers);
                let error = failure(
                    "environment_answer_dropped",
                    "The command ran, but its answer is not there any more. Look at the state before you do it again.",
                );
                let message = Message::Answer { id: id.to_string(), ok: false, raw: false };
                self.to_laptop(laptop, message, serde_json::to_vec(&error).unwrap_or_default());
            }
        }
        false
    }

    /// The newest session of a laptop, because an earlier one can hang.
    fn to_laptop(&self, laptop: &str, message: Message, body: Vec<u8>) {
        let sessions = lock(&self.sessions);
        let newest = sessions
            .iter()
            .filter(|(_, s)| s.laptop.id == laptop)
            .max_by_key(|(number, _)| **number);
        if let Some((_, session)) = newest {
            session.outbox.send(message, body);
        }
    }

    pub fn confirm(&self, laptop: &str, ids: Vec<String>) {
        let mut answers = lock(&self.answers);
        for id in ids {
            answers.remove(&(laptop.to_string(), id));
        }
    }

    /// One request of a laptop.
    #[allow(clippy::too_many_arguments)] // The parts of one message.
    pub fn request(
        self: &Arc<Self>,
        session: u64,
        laptop: &str,
        id: String,
        window: String,
        cmd: String,
        headers: Vec<(String, String)>,
        raw: bool,
        body: Vec<u8>,
    ) {
        // Also for a request that runs already: this link is a new one.
        self.know_window(session, &window);
        if !self.is_new(laptop, &id) {
            return;
        }
        let respond: Respond = {
            let (hub, laptop) = (self.clone(), laptop.to_string());
            Box::new(move |outcome| {
                let (ok, raw, body) = match outcome {
                    Ok((raw, body)) => (true, raw, body),
                    Err(error) => (false, false, serde_json::to_vec(&error).unwrap_or_default()),
                };
                let at_ms = (hub.now_ms)();
                let kept = Kept::Done { ok, raw, body: body.clone(), at_ms };
                lock(&hub.answers).insert((laptop.clone(), id.clone()), kept);
                hub.to_laptop(&laptop, Message::Answer { id, ok, raw }, body);
            })
        };
        let body = match raw {
            true => InvokeBody::Raw(body),
            false => match serde_json::from_slice(&body) {
                Ok(args) => InvokeBody::Json(args),
                Err(_) => {
                    respond(Err(failure("environment_failed", "The arguments cannot be read.")));
                    return;
                }
            },
        };
        let label = self.label(laptop, &window);
        let own = crate::command_names::is_service_command(&cmd);
        if own || cmd == "open_project_at_path" {
            let InvokeBody::Json(args) = body else {
                respond(Err(failure("environment_failed", "The arguments cannot be read.")));
                return;
            };
            let (hub, laptop) = (self.clone(), laptop.to_string());
            tauri::async_runtime::spawn(async move {
                let outcome = match cmd.as_str() {
                    "open_project_at_path" => {
                        hub.open_project(&laptop, &window, &label, args).await
                    }
                    "resume_environment_project" => {
                        hub.resume_project(&laptop, &window, &label, args).await
                    }
                    _ => super::own::run(&hub, &laptop, &cmd, args).await,
                };
                respond(outcome);
            });
            return;
        }
        self.dispatch(&label, &cmd, body, headers, respond);
    }

    // ---- Projects ------------------------------------------------------------

    fn is_open(&self, project: &str) -> bool {
        let scopes =
            self.app().and_then(|app| app.try_state::<crate::project_scope::ProjectScopes>());
        scopes
            .and_then(|scopes| scopes.peek::<crate::project::ProjectState>(project))
            .is_some_and(|state| state.root().is_some())
    }

    /// RNV-FR-OPNS, RNC-FR-TAKE: a window opens a project. A project that is open
    /// already is not mounted again, so its work goes on.
    async fn open_project(&self, laptop: &str, window: &str, label: &str, args: Value) -> Outcome {
        let path = args.get("path").and_then(Value::as_str).unwrap_or_default().to_string();
        let handle = self.call(label, "resolve_project_at_path", json!({ "path": path })).await?;
        let project = handle.get("path").and_then(Value::as_str).unwrap_or_default().to_string();
        let handle = {
            let _one = self.mounting.lock().await;
            match self.is_open(&project) {
                true => handle,
                false => self.mount(label, &project).await?,
            }
        };
        self.show(laptop, window, &project);
        self.change_projects(|projects| projects.note_open(&project));
        self.log("a laptop opened a project", laptop, "ok");
        answer(&handle)
    }

    /// RNC-FR-TAKE: a window comes back after a lost link. It does not take the
    /// project from a laptop that opened it in the meantime.
    async fn resume_project(
        &self,
        laptop: &str,
        window: &str,
        label: &str,
        args: Value,
    ) -> Outcome {
        let project = args.get("path").and_then(Value::as_str).unwrap_or_default();
        let taken_by = self.shown_by_other(laptop, project);
        if taken_by.is_none() {
            self.open_project(laptop, window, label, args).await?;
        }
        answer(&json!({ "takenBy": taken_by }))
    }

    async fn mount(&self, label: &str, project: &str) -> Result<Value, Value> {
        let args = json!({ "path": project, "projectId": project });
        let handle = self.call(label, "open_project_at_path", args).await?;
        // GRD-FR-SVRS: the first read of the queue finds the runs that the end of
        // the service stopped, and starts those that wait.
        let queue = json!({ "projectId": project });
        if let Err(error) = self.call_own("list_graduation_queue", queue).await {
            let code = error.as_str().unwrap_or_default().split(':').next().unwrap_or_default();
            self.log("the runs of a project could not be read", "", code);
        }
        Ok(handle)
    }

    /// RNV-FR-STRT: open the projects of the last start and go on with their runs.
    pub async fn start_work(&self) {
        if self.secrets.is_locked() || self.started.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            return;
        }
        use crate::graduation::remote_run::{credentials_arrived, ContinuesByItself};
        let Some(app) = self.app().cloned() else { return };
        // Before a run starts: the agent of an earlier service can still write in
        // the same working copy.
        let all_gone = self.containers.remove_left(&app).await;
        if let Some(state) = app.try_state::<ContinuesByItself>() {
            state.allow(all_gone.then(|| self.started_at.clone()));
        }
        for project in self.projects().open {
            let _one = self.mounting.lock().await;
            if self.is_open(&project) {
                // A laptop with no key opened it before.
                let (app, id) = (app.clone(), project.clone());
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    crate::project_scope::context::run_in(&id, || credentials_arrived(&app));
                })
                .await;
                continue;
            }
            let opened = self.mount(OWN_WINDOW, &project).await;
            let code = if opened.is_ok() { "ok" } else { "not_opened" };
            self.log("a project was opened at the start", "", code);
        }
    }

    /// RNV-FR-STOP: the same steps as the close of a local project. That close
    /// keeps a persistent terminal for the next open, and this one ends it.
    pub async fn stop_project(&self, project: &str) -> Result<(), Value> {
        if self.is_open(project) {
            if let Some(app) = self.app().cloned() {
                let id = project.to_string();
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    crate::project_scope::context::run_in(&id, || {
                        crate::terminals::service::close_for_project(&app);
                    });
                })
                .await;
            }
            self.call_own("close_project", json!({ "projectId": project })).await?;
        }
        self.change_projects(|projects| projects.open.retain(|open| open != project));
        for session in lock(&self.sessions).values_mut() {
            session.windows.values_mut().for_each(|shown| {
                if shown.as_deref() == Some(project) {
                    *shown = None;
                }
            });
        }
        self.log("a project was closed", "", "ok");
        Ok(())
    }

    pub fn autostart(&self) -> super::autostart::Autostart {
        lock(&self.autostart).now()
    }

    pub fn set_autostart(&self, now: super::autostart::Autostart) {
        *lock(&self.autostart) = now;
    }

    /// RNV-FR-HLOG: with the key on the host the runs go on, and with direct
    /// connections no laptop can start the service.
    pub fn wants_autostart(&self) -> bool {
        self.secret_mode() == Mode::Kept || self.config().direct.enabled
    }

    pub fn secret_mode(&self) -> Mode {
        self.secrets.mode()
    }
}
