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

use super::home::Home;
use super::record::{Config, Ended, Projects};
use super::vault::{Mode, Secrets};
use crate::environment::events::{ENVIRONMENT_EVENTS, NOTIFICATION, OPEN_URL};
use crate::environment::host::containers::Containers;
use crate::environment::host::sessions::{self, Asker, Session, Sessions};
use crate::environment::pairing::Book;
use crate::environment::protocol::{ComesBack, Host, Message, Parcel};
use crate::environment::tls::{random_text, Identity, Proof};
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
    sessions: Mutex<Sessions>,
    /// RNC-FR-OZKD: one command of those that keep their order runs at a time.
    in_order: Mutex<()>,
    /// The label of each hidden window: the laptop and its window.
    labels: Mutex<HashMap<String, (String, String)>>,
    /// One project is mounted at a time, so a start of the service and a laptop
    /// do not mount the same one together.
    mounting: tokio::sync::Mutex<()>,
    /// Set when the work of the projects started.
    started: std::sync::atomic::AtomicBool,
    /// Tells the listener that its setup changed.
    pub direct_changed: Notify,
    /// RNV-FR-SLJD: the service ends when no run and no terminal needs it.
    ends_when_idle: std::sync::atomic::AtomicBool,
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
            in_order: Mutex::default(),
            labels: Mutex::default(),
            mounting: Default::default(),
            started: Default::default(),
            direct_changed: Notify::new(),
            ends_when_idle: Default::default(),
            listens: tokio::sync::watch::Sender::new(false),
            now_ms: crate::compute::manager::system_now_ms,
            autostart: Mutex::new(super::autostart::Autostart::Off),
            home,
        }))
    }

    pub fn end_when_idle(&self) {
        self.ends_when_idle.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn ends_when_idle(&self) -> bool {
        self.ends_when_idle.load(std::sync::atomic::Ordering::SeqCst)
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

    /// A laptop connected. Gives the number of its session, and whether it goes on
    /// where an earlier one stopped (RNC-FR-HMQE).
    /// `None` for one that the laptop gave up.
    pub fn join(&self, session: Session, back: &ComesBack, proof: Proof) -> Option<(u64, bool)> {
        let host = self.host();
        let now = (self.now_ms)();
        if lock(&self.sessions).is_given_up(&session.laptop.id, back) {
            return None;
        }
        let ended = lock(&self.sessions).end_earlier(&session.laptop.id, back, now);
        if let Some(ended) = ended {
            self.end_channels(&ended.laptop, &ended.windows);
        }
        let joined = lock(&self.sessions).join(session, back, now, |back| Message::Welcome {
            host,
            proof,
            back,
        });
        Some((joined.session, joined.continued))
    }

    /// The laptop is gone since `heard_ms`. What happened after that did not reach
    /// it, also where the service did not know yet (RNV-FR-AWAY).
    pub fn leave(&self, session: u64, heard_ms: u64) {
        let left = lock(&self.sessions).leave(session, (self.now_ms)());
        let Some(left) = left else { return };
        if self.projects().missed_since(&left.laptop, heard_ms) {
            self.change_projects(|projects| projects.forget_seen(&left.laptop, heard_ms));
        }
        self.end_channels(&left.laptop, &left.windows);
    }

    /// RNV-FR-DTCH: nobody takes the output of these windows, so no program waits
    /// for them. A window that came back in the meantime keeps its channels.
    fn end_channels(&self, laptop: &str, windows: &[String]) {
        let Some(app) = self.app() else { return };
        let gone: Vec<&String> = {
            let sessions = lock(&self.sessions);
            windows.iter().filter(|window| !sessions.is_taking(laptop, window)).collect()
        };
        let labels: Vec<String> = gone.iter().map(|window| self.label(laptop, window)).collect();
        crate::terminals::service::end_channels_of(app, &labels);
    }

    /// Forget what is kept for a laptop that stays away.
    pub fn sweep(&self) {
        lock(&self.sessions).sweep((self.now_ms)());
    }

    pub fn has_laptops(&self) -> bool {
        !lock(&self.sessions).is_empty()
    }

    /// The name that a connected laptop gave itself.
    pub fn name_of(&self, laptop: &str) -> String {
        let sessions = lock(&self.sessions);
        let known = sessions.iter().find(|s| s.laptop.id == laptop);
        known.map(|s| s.laptop.name.clone()).unwrap_or_default()
    }

    pub fn shows(&self, project: &str) -> bool {
        lock(&self.sessions).showing(project).next().is_some()
    }

    /// RNC-FR-LAPT, RNC-FR-DOFF: end the direct connections of one laptop, or of
    /// each one. The laptop that asked for it gets its answer first.
    pub fn end_direct(self: &Arc<Self>, laptop: Option<&str>, asked_by: &str) {
        let chosen = |s: &Session| s.direct && laptop.is_none_or(|known| s.laptop.id == known);
        let mut last = Vec::new();
        for session in lock(&self.sessions).iter().filter(|s| chosen(s)) {
            match session.laptop.id == asked_by {
                true => last.push(session.outbox.clone()),
                false => session.outbox.close(),
            }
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
            for session in lock(&self.sessions).iter().filter(|session| session.fits) {
                session.outbox.send(Message::VaultKey { key: key.clone() }, Vec::new());
            }
        }
    }

    /// RNC-FR-TAKE: the other laptop that shows the project now.
    fn shown_by_other(&self, laptop: &str, project: &str) -> Option<String> {
        let sessions = lock(&self.sessions);
        let other = sessions.showing(project).find(|s| s.laptop.id != laptop);
        other.map(|s| s.laptop.name.clone())
    }

    /// The window closed, or shows no project now.
    pub fn hide(&self, session: u64, laptop: &str, window: &str) {
        if lock(&self.sessions).hide(session, window) {
            self.end_channels(laptop, &[window.to_string()]);
        }
    }

    pub fn heard(&self, session: u64, number: u64) {
        lock(&self.sessions).heard(session, number);
    }

    // ---- Events and streams --------------------------------------------------

    fn event(self: &Arc<Self>, name: &str, payload: &str) {
        let project = serde_json::from_str::<Tag>(payload).ok().and_then(|tag| tag.project_id);
        if name == crate::graduation::GRADUATION_RUN_CHANGED {
            if let Ok(change) = serde_json::from_str::<RunChanged>(payload) {
                self.note_run(change);
            }
        }
        lock(&self.sessions).event(name, project.as_deref(), payload, (self.now_ms)());
    }

    /// RNV-FR-AWAY.
    fn note_run(&self, change: RunChanged) {
        let seen_by: Vec<String> = lock(&self.sessions)
            .showing(&change.project_id)
            .map(|session| session.laptop.id.clone())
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
    pub fn channel(self: &Arc<Self>, label: &str, channel: u32, body: &InvokeResponseBody) {
        let Some((laptop, window)) = lock(&self.labels).get(label).cloned() else { return };
        let (raw, bytes) = match body {
            InvokeResponseBody::Json(text) => (false, text.as_bytes()),
            InvokeResponseBody::Raw(bytes) => (true, &bytes[..]),
        };
        if lock(&self.sessions).channel(&laptop, &window, channel, raw, bytes) {
            return;
        }
        // An attach that was at work when the link was lost. Its terminal sends just
        // now, so the channel ends after that.
        let hub = self.clone();
        tauri::async_runtime::spawn_blocking(move || hub.end_channels(&laptop, &[window]));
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
        let run = match crate::command_names::keeps_order(cmd) {
            true => crate::runtime::windowless::call::call_now,
            false => crate::runtime::windowless::call::call,
        };
        let respond = Box::new(move |answer: Result<InvokeResponseBody, Value>| {
            respond(answer.map(|body| match body {
                InvokeResponseBody::Json(text) => (false, text.into_bytes()),
                InvokeResponseBody::Raw(bytes) => (true, bytes),
            }))
        });
        run(app, label, cmd, body, headers, respond);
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

    pub fn confirm(&self, laptop: &str, ids: Vec<String>) {
        lock(&self.sessions).confirm(laptop, &ids);
    }

    /// RNC-FR-ERJA: the rest of a request, which is whole then.
    pub fn rest(&self, session: u64, id: &str, from: u64, body: Vec<u8>) -> Option<Parcel> {
        lock(&self.sessions).rest(session, id, from, body)
    }

    /// The laptop waits for the answer of a request that came on an earlier link.
    pub fn again(&self, session: u64, laptop: &str, id: &str, window: &str, from: u64) {
        let mut sessions = lock(&self.sessions);
        sessions.know_window(session, window);
        sessions.again(laptop, id, from);
    }

    /// One request of a laptop.
    pub fn request(self: &Arc<Self>, session: u64, laptop: &str, message: Message, body: Vec<u8>) {
        let Message::Request { id, window, cmd, raw, headers, has, base } = message else { return };
        let keeps_order = crate::command_names::keeps_order(&cmd);
        // The end of an earlier link of this laptop can still be at work.
        let _one = keeps_order.then(|| lock(&self.in_order));
        let document = crate::command_names::carries_document(&cmd);
        let request = (id.as_str(), window.as_str(), &base);
        let accepted = sessions::accept(&self.sessions, session, request, body, document);
        let Some(body) = accepted else { return };
        let respond: Respond = {
            let hub = self.clone();
            let caller = lock(&self.sessions).caller_of(session);
            let asker = Asker { laptop: laptop.to_string(), caller, id, has };
            Box::new(move |outcome| {
                let done = match outcome {
                    Ok((raw, body)) => (true, raw, body),
                    Err(error) => (false, false, serde_json::to_vec(&error).unwrap_or_default()),
                };
                sessions::finish(&hub.sessions, (hub.now_ms)(), &asker, done);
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
        if crate::project_move::ops::COMMANDS.contains(&cmd.as_str()) {
            let hub = self.clone();
            tauri::async_runtime::spawn(async move {
                respond(super::moves::run(&hub, &cmd, body, headers).await);
            });
            return;
        }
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
        lock(&self.sessions).show(laptop, window, &project);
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

    /// A move needs the project, and no window has to show it. The answer says if it
    /// was closed.
    pub async fn open_for_move(&self, project: &str) -> Result<bool, Value> {
        let _one = self.mounting.lock().await;
        if self.is_open(project) {
            return Ok(false);
        }
        self.mount(OWN_WINDOW, project).await?;
        self.change_projects(|projects| projects.note_open(project));
        Ok(true)
    }

    /// APS-FR-LIDD: open the project at `path`, and answer its id.
    pub fn open_for_acp(&self, path: &str) -> Result<String, String> {
        let refused = |error: Value| match error.as_str() {
            Some(code) => code.to_string(),
            None => error.to_string(),
        };
        tauri::async_runtime::block_on(async {
            let args = json!({ "path": path });
            let handle = self.call_own("resolve_project_at_path", args).await.map_err(refused)?;
            let project = handle.get("path").and_then(Value::as_str).unwrap_or_default();
            self.open_for_move(project).await.map_err(refused)?;
            Ok(project.to_string())
        })
    }

    /// RNV-FR-STRT: open the projects of the last start and go on with their runs.
    pub async fn start_work(&self) {
        if self.secrets.is_locked() || self.started.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            return;
        }
        use crate::graduation::remote_run::{credentials_arrived, ContinuesByItself};
        let Some(app) = self.app().cloned() else { return };
        // AAP-FR-EHSG: here and not at the start of the process, because a locked
        // service can read no key.
        crate::ai_api::start_model_refresh(&app);
        // Before a run starts: the agent of an earlier service can still write in
        // the same working copy.
        let found = self.containers.has_left();
        let remove = |left| crate::tools::agent_exec::live_containers::remove_by_name(&app, left);
        // With no project there is no run that needs Docker.
        let waits = found || !self.projects().open.is_empty();
        let all_gone = !waits || self.containers.remove_left(remove).await;
        if found {
            let code = if all_gone { "ok" } else { "not_removed" };
            self.log("agent containers of an earlier service were looked for", "", code);
        }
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
        lock(&self.sessions).close_project(project);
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
