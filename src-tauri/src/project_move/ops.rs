//! What one side does for a move. The laptop asks itself and the service of an
//! environment for the same steps (`PMV-project-move.md`, "Contract surface").
//!
//! Each step can be asked again: a lost link makes the laptop repeat it.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use git2::Repository;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::Manager as _;

use super::code;
use super::destination::{self, Arrived, Manifest, Place};
use super::hold::MoveHold;
use super::parcel::{Parcel, Shelf};
use super::records::{self, Digests};
use super::{Ground, MoveCheck, MoveError, ERR_BLOCKED, ERR_FAILED};
use crate::project::OpenProject as _;
use crate::project_scope::{context, ProjectStores as _};
use crate::runtime::AppHandle;
use crate::secret_vault::{Mutation, SecretPath};

/// The commands of the service for a move, which the laptop also asks of itself.
pub const COMMANDS: [&str; 12] = [
    "check_move",
    "count_new_commits",
    "hold_move",
    "describe_move",
    "prepare_move",
    "pack_move",
    "begin_parcel",
    "append_parcel",
    "read_parcel",
    "place_move",
    "finish_move",
    TAKE_SECRETS,
];

/// What the source sent, until the end of the move.
const SENT: &str = "sent.json";
pub const TAKE_SECRETS: &str = "take_move_secrets";
/// The arguments of a part whose body is the bytes themselves.
pub const ARGS_HEADER: &str = "x-synthesis-move";

/// One step of one move at a time: a step that is asked again waits for the first
/// one.
static STEPS: std::sync::LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    std::sync::LazyLock::new(Mutex::default);

async fn alone(id: &str) -> tokio::sync::OwnedMutexGuard<()> {
    let own = {
        let mut steps = STEPS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        steps.retain(|_, step| Arc::strong_count(step) > 1);
        steps.entry(id.to_string()).or_default().clone()
    };
    own.lock_owned().await
}

pub enum Answer {
    Json(Value),
    Bytes(Vec<u8>),
}

fn unknown() -> MoveError {
    MoveError::new(ERR_FAILED, "This step of a move is not known.")
}

fn closed() -> MoveError {
    MoveError::new(ERR_FAILED, "The project is not open any more. Open it and try again.")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct Args {
    /// The project on this side, which is open.
    project: String,
    /// The folder of the transfer.
    id: String,
    manifest: Manifest,
    folder: Option<String>,
    new_folder: bool,
    haves: BTreeMap<String, Vec<String>>,
    place: Place,
    parcels: Vec<Parcel>,
    parcel: Parcel,
    from: u64,
    peer: String,
    agreed: Option<Digests>,
    /// `finish_move`: the move did not succeed.
    failed: bool,
    /// `hold_move`.
    on: bool,
    secrets: Vec<(SecretPath, String)>,
}

/// What the source packed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Packed {
    /// The pack of each repository, by its path in the project.
    pub code: BTreeMap<String, Parcel>,
    pub records: Parcel,
}

/// The open project of the running code.
fn ground_of(app: &AppHandle) -> Result<(Ground, PathBuf), MoveError> {
    let state = app.open_project_state().ok_or_else(closed)?;
    let (anchor, root) = (state.anchor().ok_or_else(closed)?, state.root().ok_or_else(closed)?);
    let ground = Ground::new(Path::new(&anchor), &state.root_offset())?;
    // The worktree around the content root.
    let depth = ground.offset.components().count();
    let active = root.ancestors().nth(depth).unwrap_or(&root).to_path_buf();
    Ok((ground, active))
}

pub async fn run(
    app: &AppHandle,
    cmd: &str,
    args: Value,
    body: Vec<u8>,
) -> Result<Answer, MoveError> {
    let args: Args = serde_json::from_value(args).map_err(|_| unknown())?;
    let _alone = match args.id.is_empty() {
        true => None,
        false => Some(alone(&args.id).await),
    };
    if cmd == "prepare_move" {
        args.manifest.check()?;
        let shelf = Shelf::open(&crate::fs::short_data_dir()?, &args.id)?;
        let folder = (args.folder, args.new_folder);
        let place = destination::prepare(app, args.manifest, shelf, folder, args.peer);
        return answer(&place.await?);
    }
    let lfs: Vec<_> = match cmd {
        "place_move" => args.manifest.code.iter().filter(|code| code.lfs).cloned().collect(),
        _ => Vec::new(),
    };
    let (own, step) = (app.clone(), cmd.to_string());
    let done = tauri::async_runtime::spawn_blocking(move || {
        let project = args.project.clone();
        context::run_in(&project, || blocking(&own, &step, args, &body))
    })
    .await
    .map_err(|_| MoveError::new(ERR_FAILED, "A step of the move ended early."))??;
    match done {
        Answer::Json(placed) if !lfs.is_empty() => {
            let mut placed: destination::Placed =
                serde_json::from_value(placed).map_err(|_| unknown())?;
            placed.left.extend(destination::pull_lfs(app, &placed.path, &lfs).await);
            answer(&placed)
        }
        done => Ok(done),
    }
}

fn answer(value: &impl Serialize) -> Result<Answer, MoveError> {
    serde_json::to_value(value).map(Answer::Json).map_err(|_| unknown())
}

fn blocking(app: &AppHandle, cmd: &str, args: Args, body: &[u8]) -> Result<Answer, MoveError> {
    let shelf = || Shelf::open(&crate::fs::short_data_dir()?, &args.id);
    match cmd {
        "check_move" => answer(&check(app)?),
        // The laptop asks again during a long move, so that the hold does not end.
        "hold_move" => {
            let hold = app.project_store::<MoveHold>();
            if !args.on {
                hold.release();
                crate::graduation::dispatch_pending(app);
                return answer(&Value::Null);
            }
            hold.hold(crate::compute::manager::system_now_ms());
            crate::synthesis_store::flush(app);
            let found = check(app)?;
            if !found.blockers.is_empty() {
                hold.release();
                return Err(blocked(found));
            }
            answer(&Value::Null)
        }
        "count_new_commits" => {
            let (ground, active) = ground_of(app)?;
            let haves = args.haves.get("").cloned().unwrap_or_default();
            answer(&code::count_new(&Repository::open(&ground.anchor)?, &active, &haves)?)
        }
        TAKE_SECRETS => {
            take_secrets(&args.project, args.secrets)?;
            answer(&Value::Null)
        }
        "describe_move" => answer(&describe(app)?),
        "pack_move" => answer(&pack(app, &args, &shelf()?)?),
        "begin_parcel" => answer(&json!({ "held": shelf()?.begin(&args.parcel)? })),
        "append_parcel" => {
            answer(&json!({ "held": shelf()?.append(&args.parcel, args.from, body)? }))
        }
        "read_parcel" => Ok(Answer::Bytes(shelf()?.read(&args.parcel.name, args.from)?)),
        "place_move" => {
            args.manifest.check()?;
            let shelf = shelf()?;
            let mut packs = BTreeMap::new();
            let mut records = PathBuf::new();
            for parcel in &args.parcels {
                let path = shelf.finish(parcel)?;
                match parcel.name.strip_prefix("code-") {
                    Some(at) => {
                        let at = at.split('-').next().and_then(|at| at.parse::<usize>().ok());
                        let at = at.ok_or_else(MoveError::damaged)?;
                        let code = args.manifest.code.get(at).ok_or_else(MoveError::damaged)?;
                        packs.insert(code.path.clone(), path);
                    }
                    None => records = path,
                }
            }
            let arrived =
                Arrived { shelf, place: args.place, packs, records, peer: args.peer.clone() };
            answer(&destination::place(app, &args.manifest, &arrived)?)
        }
        "finish_move" => {
            // The source notes what both sides have, and each side cleans up.
            if let (Some(agreed), Ok((ground, _))) = (args.agreed, ground_of(app)) {
                let sent =
                    shelf().and_then(|shelf| Ok(shelf.fs().read_bytes(shelf.file(SENT)?)?));
                let sent = sent.ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
                records::note_move(&ground, &args.peer, agreed, sent.unwrap_or_default())?;
            }
            if let Ok(shelf) = Shelf::open(&crate::fs::short_data_dir()?, &args.id) {
                match args.failed {
                    true => destination::drop_place(&shelf),
                    false => shelf.remove(),
                }
            }
            answer(&Value::Null)
        }
        _ => Err(unknown()),
    }
}

pub fn blocked(found: MoveCheck) -> MoveError {
    let message = "Work is in progress or not committed. Finish it before the move.";
    MoveError { blockers: found.blockers, ..MoveError::new(ERR_BLOCKED, message) }
}

/// PMV-FR-JCIW.
fn check(app: &AppHandle) -> Result<MoveCheck, MoveError> {
    let (ground, active) = ground_of(app)?;
    Ok(super::check::check(&ground, &active, Some(app)))
}

fn describe(app: &AppHandle) -> Result<Manifest, MoveError> {
    let (ground, active) = ground_of(app)?;
    let primary = Repository::open(&ground.anchor)?;
    let active = Repository::open(&active)?;
    let mut all = vec![code::describe(&primary, &active, "")?];
    // An author's branch is checked out there, and not the one of a stream.
    let of_stream = |name: &str| {
        name.starts_with(&format!("refs/heads/{}", crate::synthesis_store::WORK_PREFIX))
    };
    if of_stream(&all[0].head) {
        all[0].head = code::describe(&primary, &primary, "")?.head;
    }
    for (path, own) in code::submodules(&primary) {
        all.push(code::describe(&own, &own, &path)?);
    }
    let name = ground.anchor.file_name().map(|name| name.to_string_lossy().into_owned());
    let store = app.state::<crate::global_settings::GlobalSettingsStore>();
    let slot = store.project_slot(&ground.key());
    let slot = slot.map_err(|_| MoveError::new(ERR_FAILED, "The settings were not read."))?;
    Ok(Manifest {
        name: name.unwrap_or_default(),
        offset: ground.offset.to_string_lossy().replace('\\', "/"),
        code: all,
        contents: records::contents(&ground)?,
        settings: neutral_settings(&ground, slot),
        secrets: secrets_of(&ground.key()).into_iter().map(|(path, _)| path.join("/")).collect(),
    })
}

/// PMV-FR-TRHG: the slot without the facts of this computer.
fn neutral_settings(ground: &Ground, mut slot: Value) -> Value {
    let places = ground.places();
    let ids = super::ids::Ids::of(ground);
    super::places::in_json(&mut slot, &|text| Some(ids.first(&places.hide(text)?)));
    let is_place = |value: &Value| value.as_str().is_some_and(super::places::is_neutral);
    if let Some(sources) = slot.get_mut("documentSources").and_then(Value::as_array_mut) {
        sources.retain(|source| is_place(&source["path"]));
    }
    // Another worktree of the author does not go along.
    if !slot["activeWorktree"].as_str().is_some_and(super::places::is_copy) {
        slot["activeWorktree"] = Value::Null;
    }
    slot["exportPreference"] = Value::Null;
    slot
}

/// What goes into the archive and the packs. The same content gives the same
/// files, so a move that starts again does not pack again.
fn pack(app: &AppHandle, args: &Args, shelf: &Shelf) -> Result<Packed, MoveError> {
    let (ground, _) = ground_of(app)?;
    let primary = Repository::open(&ground.anchor)?;
    let mut packed = Packed::default();
    let none = Vec::new();
    let submodules: BTreeMap<String, Repository> = code::submodules(&primary).into_iter().collect();
    for (at, part) in args.manifest.code.iter().enumerate() {
        let repo = match part.path.is_empty() {
            true => &primary,
            false => submodules.get(&part.path).ok_or_else(closed)?,
        };
        let haves = args.haves.get(&part.path).unwrap_or(&none);
        // Another state of the destination needs another pack.
        let state = crate::fs::sha256_bytes(haves.join(" ").as_bytes());
        let name = format!("code-{at}-{}", &state[..8]);
        let path = shelf.file(&name)?;
        if shelf.fs().is_file(&path) || code::pack(repo, part, haves, shelf.fs(), &path)? {
            packed.code.insert(part.path.clone(), shelf.describe(&name)?);
        }
    }
    let records = shelf.file("records-out")?;
    records::pack(&ground, &args.manifest.contents, &records)?;
    packed.records = shelf.describe("records-out")?;
    let sent = serde_json::to_vec(&records::sent(&ground, &args.manifest.code)?);
    let sent = sent.map_err(|_| MoveError::damaged())?;
    shelf.fs().write_bytes_atomic(shelf.file(SENT)?, &sent)?;
    Ok(packed)
}

// ---- Secrets -------------------------------------------------------------------------

/// PMV-FR-ALGR: the secrets of the MCP servers of a project, with the path below
/// the project.
pub fn secrets_of(project: &str) -> Vec<(SecretPath, String)> {
    let mut found = Vec::new();
    for owner in ["mcp", "personal_mcp"] {
        let prefix = vec!["projects".to_string(), project.to_string(), owner.to_string()];
        let below = crate::secret_vault::global().read_below(&prefix).unwrap_or_default();
        found.extend(below.into_iter().map(|(path, secret)| (path[2..].to_vec(), secret)));
    }
    found
}

/// PMV-FR-ALGR: put them to the project on this side.
fn take_secrets(project: &str, secrets: Vec<(SecretPath, String)>) -> Result<(), MoveError> {
    let is_ours =
        |path: &SecretPath| path.len() > 1 && matches!(path[0].as_str(), "mcp" | "personal_mcp");
    let mutations: Vec<Mutation> = secrets
        .into_iter()
        .filter(|(path, _)| is_ours(path))
        .map(|(path, secret)| {
            let whole = ["projects".to_string(), project.to_string()].into_iter().chain(path);
            Mutation::Set { path: whole.collect(), secret }
        })
        .collect();
    if mutations.is_empty() {
        return Ok(());
    }
    crate::secret_vault::global()
        .apply_secret_mutations(&mutations)
        .map_err(|_| MoveError::new(ERR_FAILED, "The secrets of the MCP servers were not stored."))
}
