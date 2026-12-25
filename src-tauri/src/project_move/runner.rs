//! The laptop runs a move: it asks the source and the destination for their
//! steps, and carries the files between them (PMV-FR-NTAL, PMV-FR-LOAV …
//! PMV-FR-UYNM).

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{Emitter as _, Manager as _};
use tokio::sync::Notify;

use super::destination::{Manifest, Place, Placed};
use super::ops::{self, Answer, Packed};
use super::parcel::{Parcel, PART};
use super::{
    Ground, MoveCheck, MoveError, ERR_CANCELLED, ERR_FAILED, ERR_NO_SPACE, ERR_RUNNING,
    PROJECT_MOVE_CHANGED,
};
use crate::environment::address;
use crate::environment::copy::Left;
use crate::environment::laptop::keep::{this_laptop, Environment, State as LinkState};
use crate::environment::laptop::{self, Environments, Held};
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};
use crate::runtime::AppHandle;

/// PMV-FR-VPTL: a hold ends by itself after a longer time.
const HOLD_AGAIN: std::time::Duration = std::time::Duration::from_secs(5 * 60);
/// PMV-FR-GYAG.
const MORE_SPACE: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    #[default]
    Connect,
    Check,
    Code,
    Records,
    Open,
}

/// PMV-FR-FQKS: a move as the author sees it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub project: String,
    pub to: String,
    pub step: Step,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    /// The size of the records, once it is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub records: Option<u64>,
    /// The connection is away, and the move goes on when it is back.
    pub waits: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<MoveError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opened: Option<Opened>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    /// The project id on the destination.
    pub project: String,
    pub left: Vec<Left>,
}

/// PMV-FR-FQKS: at most one move for each project.
#[derive(Default)]
pub struct Moves(Mutex<HashMap<String, Arc<Run>>>);

struct Run {
    now: Mutex<Move>,
    cancelled: AtomicBool,
    cancel: Notify,
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Moves {
    pub fn get(&self, project: &str) -> Option<Move> {
        lock(&self.0).get(project).map(|run| lock(&run.now).clone())
    }

    pub fn cancel(&self, project: &str) {
        if let Some(run) = lock(&self.0).get(project) {
            run.cancelled.store(true, Ordering::SeqCst);
            run.cancel.notify_waiters();
        }
    }

    fn begin(&self, project: &str, to: &str) -> Result<Arc<Run>, MoveError> {
        let mut all = lock(&self.0);
        let runs = |run: &Arc<Run>| {
            let now = lock(&run.now);
            now.failure.is_none() && now.opened.is_none()
        };
        if all.get(project).is_some_and(runs) {
            return Err(MoveError::new(ERR_RUNNING, "This project moves already."));
        }
        let now = Move { project: project.to_string(), to: to.to_string(), ..Default::default() };
        let run = Arc::new(Run {
            now: Mutex::new(now),
            cancelled: AtomicBool::new(false),
            cancel: Notify::new(),
        });
        all.insert(project.to_string(), run.clone());
        Ok(run)
    }
}

impl Run {
    fn change(&self, app: &AppHandle, change: impl FnOnce(&mut Move)) {
        let now = {
            let mut now = lock(&self.now);
            change(&mut now);
            now.clone()
        };
        let _ = app.emit(PROJECT_MOVE_CHANGED, now);
    }

    fn step(&self, app: &AppHandle, step: Step) {
        self.change(app, |now| {
            (now.step, now.done, now.total, now.waits) = (step, None, None, false);
        });
    }

    /// Wait for a step, unless the author cancels the move.
    async fn unless<T>(
        &self,
        step: impl std::future::Future<Output = Result<T, MoveError>>,
    ) -> Result<T, MoveError> {
        let cancelled = self.cancel.notified();
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(cancelled_move());
        }
        tokio::select! {
            done = step => done,
            () = cancelled => Err(cancelled_move()),
        }
    }
}

fn cancelled_move() -> MoveError {
    MoveError::new(ERR_CANCELLED, "The move was cancelled. The project is still here.")
}

// ---- The two sides ---------------------------------------------------------------

/// One end of a move.
enum Side {
    Laptop { app: AppHandle },
    Host { environment: Arc<Environment>, all: Arc<Environments>, _held: Held },
}

/// Where a project is: `None` for the laptop, and its path there.
fn place_of(project: &str) -> (Option<&str>, &str) {
    match address::parse(project) {
        Some((environment, path)) => (Some(environment), path),
        None => (None, project),
    }
}

impl Side {
    async fn of(app: &AppHandle, environment: Option<&str>) -> Result<Self, MoveError> {
        let Some(id) = environment else { return Ok(Self::Laptop { app: app.clone() }) };
        let all = laptop::of(app);
        all.record(id).map_err(|failure| MoveError::new(&failure.code, failure.message))?;
        let held = all.hold(id);
        let environment = all.environment(id);
        let side = Self::Host { environment, all, _held: held };
        side.ready(&|_| {}).await?;
        Ok(side)
    }

    /// Wait for the connection. The laptop tries again by itself, so only a failure
    /// that the author must correct ends the wait.
    async fn ready(&self, waits: &(dyn Fn(bool) + Send + Sync)) -> Result<(), MoveError> {
        let Self::Host { environment, all, .. } = self else { return Ok(()) };
        if environment.status().state == LinkState::Connected {
            return Ok(());
        }
        waits(true);
        environment.want(all);
        environment.ready().await.map_err(|f| MoveError::new(&f.code, f.message))?;
        waits(false);
        Ok(())
    }

    async fn ask(
        &self,
        run: &Run,
        app: &AppHandle,
        cmd: &str,
        args: Value,
    ) -> Result<Value, MoveError> {
        match self.send(run, app, cmd, args, Vec::new()).await? {
            Answer::Json(value) => Ok(value),
            Answer::Bytes(_) => Err(MoveError::damaged()),
        }
    }

    /// Ask for one step. Each step can run two times, so a lost answer is asked
    /// again.
    async fn send(
        &self,
        run: &Run,
        app: &AppHandle,
        cmd: &str,
        args: Value,
        body: Vec<u8>,
    ) -> Result<Answer, MoveError> {
        let Self::Host { environment, .. } = self else {
            let Self::Laptop { app } = self else { unreachable!() };
            // A cancel drops this wait and not the step, as on a host. The end of the
            // move then waits for the step, and cleans up after it.
            let (own, cmd) = (app.clone(), cmd.to_string());
            let step =
                tauri::async_runtime::spawn(async move { ops::run(&own, &cmd, args, body).await });
            return step
                .await
                .map_err(|_| MoveError::new(ERR_FAILED, "A step of the move ended early."))?;
        };
        loop {
            self.ready(&|waits| run.change(app, |now| now.waits = waits)).await?;
            let raw = cmd == "append_parcel";
            // The arguments of a raw part go beside it.
            let (headers, sent) = match raw {
                true => (vec![(ops::ARGS_HEADER.to_string(), args.to_string())], body.clone()),
                false => (Vec::new(), args.to_string().into_bytes()),
            };
            match environment.link.request("move", cmd, headers, raw, sent).await {
                Ok(reply) if reply.ok && reply.raw => return Ok(Answer::Bytes(reply.body)),
                Ok(reply) => {
                    let value: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
                    if reply.ok {
                        return Ok(Answer::Json(value));
                    }
                    return Err(refusal(value));
                }
                // The link goes away, and `ready` waits for the next one.
                Err(error) => {
                    logging::log_info(
                        app,
                        &BUFFER,
                        &[Domain::Backend, Domain::Remote],
                        "a step of a move is asked again",
                        log_fields! { "step" => cmd, "code" => error.code.as_str() },
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                }
            }
        }
    }
}

/// What the service refused: a move error, or a text with a code.
fn refusal(value: Value) -> MoveError {
    if let Ok(error) = serde_json::from_value::<MoveError>(value.clone()) {
        return error;
    }
    let text = value.as_str().unwrap_or_default();
    match text.split_once(": ") {
        Some((code, message)) => MoveError::new(code, message),
        None => MoveError::new(ERR_FAILED, "The host did not do a step of the move."),
    }
}

fn read<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, MoveError> {
    serde_json::from_value(value).map_err(|_| MoveError::damaged())
}

// ---- The move ----------------------------------------------------------------------

pub struct Wish {
    pub project: String,
    /// An environment, or `None` for the laptop.
    pub to: Option<String>,
    pub folder: Option<String>,
    pub new_folder: bool,
}

/// Start a move, and give the answer at once. The event tells the rest.
pub fn start(app: &AppHandle, wish: Wish) -> Result<(), MoveError> {
    let (from, _) = place_of(&wish.project);
    if from == wish.to.as_deref() {
        return Err(MoveError::new(ERR_FAILED, "The project is there already."));
    }
    let to = wish.to.clone().unwrap_or_else(|| "laptop".to_string());
    let run = app.state::<Moves>().begin(&wish.project, &to)?;
    run.change(app, |_| {});
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let started = std::time::Instant::now();
        let ended = go(&app, &run, &wish).await;
        if let (Ok(_), Some(environment)) = (&ended, &wish.to) {
            laptop::cloud::note_use(&app, environment);
        }
        let code = ended.as_ref().err().map_or_else(|| "ok".to_string(), MoveError::logged);
        let step = serde_json::to_value(lock(&run.now).step).unwrap_or_default();
        logging::log_info(
            &app,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "a project move ended",
            log_fields! {
                "code" => code, "step" => step, "seconds" => started.elapsed().as_secs(),
                "to" => if wish.to.is_some() { "environment" } else { "laptop" }
            },
        );
        run.change(&app, |now| {
            now.waits = false;
            match ended {
                Ok(opened) => now.opened = Some(opened),
                Err(mut error) => {
                    if let (Some(path), Some(environment)) = (&error.copy, &wish.to) {
                        error.copy = Some(address::address_of(environment, path).into());
                    }
                    now.failure = Some(error);
                }
            }
        });
    });
    Ok(())
}

async fn go(app: &AppHandle, run: &Run, wish: &Wish) -> Result<Opened, MoveError> {
    let (from, path) = place_of(&wish.project);
    let source = run.unless(Side::of(app, from)).await?;
    let target = run.unless(Side::of(app, wish.to.as_deref())).await?;
    run.step(app, Step::Check);
    let hold = |on: bool| json!({ "project": path, "on": on });
    let held = run.unless(source.ask(run, app, "hold_move", hold(true))).await;
    let mut id = String::new();
    let moved = match held {
        Ok(_) => carry(app, run, wish, (&source, &target), path, &mut id).await,
        Err(error) => Err(error),
    };
    // Each side forgets the transfer. Nobody waits for a host that is away.
    let failed = moved.is_err();
    let (agreed, peer) = match &moved {
        Ok((placed, peer)) => (Some(placed.agreed.clone()), peer.clone()),
        Err(_) => (None, String::new()),
    };
    let there = async {
        if !id.is_empty() {
            let end = json!({ "id": id, "failed": failed });
            let _ = target.ask(run, app, "finish_move", end).await;
        }
    };
    let here = async {
        // First, because the end of the move can wait for a step that still runs.
        let _ = source.ask(run, app, "hold_move", hold(false)).await;
        if !id.is_empty() {
            let end = json!({
                "project": path, "id": id, "failed": failed, "agreed": agreed, "peer": peer
            });
            let _ = source.ask(run, app, "finish_move", end).await;
        }
    };
    // A side that is away takes no time from the other one, which has a hold.
    let limit = std::time::Duration::from_secs(60);
    let _ = tokio::join!(tokio::time::timeout(limit, there), tokio::time::timeout(limit, here));
    let (placed, _) = moved?;
    let project = match &wish.to {
        Some(environment) => address::address_of(environment, &placed.path),
        None => placed.path,
    };
    Ok(Opened { project, left: placed.left })
}

/// The transfer itself. Gives what the destination has, and its name for the
/// source.
async fn carry(
    app: &AppHandle,
    run: &Run,
    wish: &Wish,
    (source, target): (&Side, &Side),
    path: &str,
    id: &mut String,
) -> Result<(Placed, String), MoveError> {
    let ask = |side, cmd, args| run.unless(ask_one(side, run, app, cmd, args));
    let described = ask(source, "describe_move", json!({ "project": path })).await?;
    let manifest: Manifest = read(described.clone())?;
    let (_, laptop) =
        this_laptop().map_err(|failure| MoveError::new(&failure.code, failure.message))?;
    let (from, _) = place_of(&wish.project);
    let name = |environment: Option<&str>, path: &str| {
        format!("{}|{path}", environment.unwrap_or(laptop.id.as_str()))
    };
    let to = wish.to.as_deref();
    // The same refs to the same place are the same move, which can go on.
    let refs: Vec<_> =
        manifest.code.iter().map(|code| (&code.path, &code.refs, &code.head)).collect();
    let key = json!([name(from, path), to, wish.folder, wish.new_folder, refs]);
    *id = crate::fs::sha256_bytes(key.to_string().as_bytes())[..32].to_string();

    run.step(app, Step::Code);
    let peer = name(from, path);
    let wants = json!({
        "id": *id, "manifest": described, "folder": wish.folder, "newFolder": wish.new_folder,
        "peer": peer
    });
    let place: Place = read(ask(target, "prepare_move", wants).await?)?;
    let wants = json!({ "project": path, "id": *id, "manifest": described, "haves": place.haves });
    let packed: Packed = read(ask(source, "pack_move", wants).await?)?;
    let code: Vec<Parcel> = packed.code.into_values().collect();
    let size: u64 = code.iter().chain([&packed.records]).map(|parcel| parcel.bytes).sum();
    if place.free.is_some_and(|free| free < size.saturating_mul(2).saturating_add(MORE_SPACE)) {
        let gb = (size * 2 + MORE_SPACE).div_ceil(1024 * 1024 * 1024);
        return Err(MoveError::new(
            ERR_NO_SPACE,
            format!("The destination needs {gb} GB of free disk space for this project."),
        ));
    }
    run.change(app, |now| now.records = Some(packed.records.bytes));
    for (step, parcels) in [(Step::Code, &code), (Step::Records, &vec![packed.records.clone()])] {
        run.step(app, step);
        let total: u64 = parcels.iter().map(|parcel| parcel.bytes).sum();
        let mut before = 0;
        for parcel in parcels {
            let told = |done: u64| {
                run.change(app, |now| (now.done, now.total) = (Some(before + done), Some(total)));
            };
            run.unless(transfer(app, run, (source, target), id, (path, parcel), &told)).await?;
            before += parcel.bytes;
        }
        log_step(app, step, total);
    }
    let parcels: Vec<&Parcel> = code.iter().chain([&packed.records]).collect();
    // PMV-FR-VPTL: a laptop that slept can lose the hold, and the work of that time
    // is not in the archive.
    ask(source, "hold_move", json!({ "project": path, "on": true })).await?;
    let now: Manifest = read(ask(source, "describe_move", json!({ "project": path })).await?)?;
    let work = |manifest: &Manifest| {
        let refs = |code: &super::code::Code| (code.refs.clone(), code.head.clone());
        (manifest.code.iter().map(refs).collect::<Vec<_>>(), manifest.contents.clone())
    };
    if work(&now) != work(&manifest) {
        return Err(MoveError::new(
            ERR_FAILED,
            "The project changed during the move. Start the move again to take the new work along.",
        ));
    }
    // From here on, the destination changes. The author can cancel until the
    // project is in its place.
    let wants = json!({
        "id": *id, "manifest": described, "place": place, "parcels": parcels, "peer": peer
    });
    let mut placed: Placed = read(ask(target, "place_move", wants).await?)?;
    run.step(app, Step::Open);
    placed.left.extend(secrets(app, run, wish, target, path, &manifest, &placed.path).await?);
    let there = name(to, &placed.path);
    Ok((placed, there))
}

async fn ask_one(
    side: &Side,
    run: &Run,
    app: &AppHandle,
    cmd: &str,
    args: Value,
) -> Result<Value, MoveError> {
    side.ask(run, app, cmd, args).await
}

/// PMV-FR-NTAL: carry one file, from the part that the destination needs next.
async fn transfer(
    app: &AppHandle,
    run: &Run,
    (source, target): (&Side, &Side),
    id: &str,
    (project, parcel): (&str, &Parcel),
    told: &(dyn Fn(u64) + Send + Sync),
) -> Result<(), MoveError> {
    let mut held_at = std::time::Instant::now();
    let begun = target.ask(run, app, "begin_parcel", json!({ "id": id, "parcel": parcel })).await?;
    let mut held = begun["held"].as_u64().unwrap_or(0);
    told(held);
    while held < parcel.bytes {
        if held_at.elapsed() > HOLD_AGAIN {
            source.ask(run, app, "hold_move", json!({ "project": project, "on": true })).await?;
            held_at = std::time::Instant::now();
        }
        let args = json!({ "id": id, "parcel": parcel, "from": held });
        let part = match source.send(run, app, "read_parcel", args.clone(), Vec::new()).await? {
            Answer::Bytes(part) if !part.is_empty() && part.len() <= PART => part,
            _ => return Err(MoveError::damaged()),
        };
        let answer = match target.send(run, app, "append_parcel", args, part).await? {
            Answer::Json(value) => value["held"].as_u64().unwrap_or(0),
            Answer::Bytes(_) => return Err(MoveError::damaged()),
        };
        held = answer;
        told(held);
    }
    Ok(())
}

/// PMV-FR-ALGR.
async fn secrets(
    app: &AppHandle,
    run: &Run,
    wish: &Wish,
    target: &Side,
    path: &str,
    manifest: &Manifest,
    placed: &str,
) -> Result<Option<Left>, MoveError> {
    if manifest.secrets.is_empty() {
        return Ok(None);
    }
    let mut servers: Vec<&str> =
        manifest.secrets.iter().filter_map(|path| path.split('/').nth(1)).collect();
    servers.sort_unstable();
    servers.dedup();
    let again = Left { name: servers.len().to_string(), reason: "mcp_needs_secret".to_string() };
    let (from, _) = place_of(&wish.project);
    if from.is_some() {
        return Ok(Some(again));
    }
    let own = path.to_string();
    let secrets = tauri::async_runtime::spawn_blocking(move || ops::secrets_of(&own)).await;
    let args = json!({ "project": placed, "secrets": secrets.unwrap_or_default() });
    match target.ask(run, app, ops::TAKE_SECRETS, args).await {
        Ok(_) => Ok(None),
        // The project is in its place, so the author enters them there again.
        Err(error) => {
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend, Domain::Remote],
                "the secrets of a moved project were not stored",
                log_fields! { "code" => error.code.as_str(), "count" => servers.len() },
            );
            Ok(Some(again))
        }
    }
}

fn log_step(app: &AppHandle, step: Step, bytes: u64) {
    let step = serde_json::to_value(step).unwrap_or_default();
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "a step of a project move is done",
        log_fields! { "step" => step, "bytes" => bytes },
    );
}

/// The copy of a remote project on this laptop.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaptopCopy {
    pub path: String,
    /// The commits that it does not have.
    pub behind: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    #[serde(flatten)]
    pub check: MoveCheck,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub laptop_copy: Option<LaptopCopy>,
}

/// PMV-FR-EMHX: the copy on this laptop, from the notes of the moves.
pub fn laptop_copy(app: &AppHandle, project: &str) -> Option<String> {
    let (environment, path) = address::parse(project)?;
    let peer = format!("{environment}|{path}");
    let recents = app.state::<GlobalSettingsStore>().list_recent_projects().ok()?;
    let local = recents
        .into_iter()
        .filter(|recent| !recent.missing && address::parse(&recent.path).is_none());
    let is_copy = |path: &String| {
        Ground::new(Path::new(path), Path::new(""))
            .is_ok_and(|ground| super::records::moved_with(&ground, &peer))
    };
    local.map(|recent| recent.path).find(is_copy)
}

/// CLH-FR-CDLH: what the projects of this laptop have now that moved from or to the
/// environment. A copy that cannot be read is no copy.
pub fn copies_here(app: &AppHandle, environment: &str) -> Vec<super::records::Copy> {
    let Ok((_, laptop)) = this_laptop() else { return Vec::new() };
    let recents = app.state::<GlobalSettingsStore>().list_recent_projects().unwrap_or_default();
    let copy = |path: String| {
        let repo = git2::Repository::discover(&path).ok()?;
        let anchor = crate::changes::canonicalize_lenient(repo.commondir().parent()?);
        let own = crate::changes::canonicalize_lenient(Path::new(&path));
        let ground = Ground::new(&anchor, own.strip_prefix(&anchor).ok()?).ok()?;
        if !super::records::moved_with_environment(&ground, environment) {
            return None;
        }
        let peers = [path, ground.key()].map(|path| format!("{}|{path}", laptop.id));
        super::records::copy_of(&ground, peers.to_vec()).ok()
    };
    let local = recents.into_iter().map(|recent| recent.path);
    local.filter(|path| address::parse(path).is_none()).filter_map(copy).collect()
}

/// PMV-FR-JCIW, MPU-FR-CQCS.
pub async fn check(app: &AppHandle, project: &str) -> Result<Checked, MoveError> {
    let (from, path) = place_of(project);
    let run =
        Run { now: Mutex::default(), cancelled: AtomicBool::new(false), cancel: Notify::new() };
    let ask = |environment: Arc<Environment>, cmd: &'static str, args: Value| async move {
        environment
            .ask(cmd, args)
            .await
            .map_err(|text| refusal(serde_json::from_str(&text).unwrap_or(Value::String(text))))
    };
    let args = json!({ "project": path });
    let Some(id) = from else {
        let side = Side::Laptop { app: app.clone() };
        let check = read(side.ask(&run, app, "check_move", args).await?)?;
        return Ok(Checked { check, laptop_copy: None });
    };
    let environment = laptop::of(app).environment(id);
    let check: MoveCheck = read(ask(environment.clone(), "check_move", args.clone()).await?)?;
    if check.blockers.iter().any(|b| matches!(b.kind.as_str(), "not_git" | "no_commit")) {
        return Ok(Checked { check, laptop_copy: None });
    }
    let manifest: Manifest = read(ask(environment.clone(), "describe_move", args).await?)?;
    let own = app.clone();
    let peer = format!("{id}|{path}");
    let found = tauri::async_runtime::spawn_blocking(move || {
        let path = super::destination::find(&own, &manifest, &peer)?;
        let haves = super::code::haves(&git2::Repository::open(&path).ok()?).ok()?;
        Some((path.to_string_lossy().into_owned(), haves))
    });
    let laptop_copy = match found.await.ok().flatten() {
        None => None,
        Some((own, haves)) => {
            let args = json!({ "project": path, "haves": { "": haves } });
            let answer = ask(environment, "count_new_commits", args).await?;
            let behind = answer.as_u64().unwrap_or(0) as usize;
            Some(LaptopCopy { path: own, behind })
        }
    };
    Ok(Checked { check, laptop_copy })
}
