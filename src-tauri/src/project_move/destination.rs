//! The destination of a move: where the project goes, and how it gets there
//! (PMV-FR-INMO … PMV-FR-NEWP).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use git2::Repository;
use serde::{Deserialize, Serialize};
use tauri::Manager as _;

use super::code::{self, Code};
use super::ids::Ids;
use super::parcel::Shelf;
use super::records::{self, Contents, Digests, Plan, Shelves};
use super::{Diverged, Ground, MoveError, ERR_BLOCKED, ERR_FAILED, ERR_OPEN_THERE};
use crate::environment::copy::Left;
use crate::environment::repository::{is_same, name_of};
use crate::fs::RootFs;
use crate::global_settings::GlobalSettingsStore;
use crate::project_scope::ProjectScopes;
use crate::runtime::AppHandle;
use crate::synthesis_store::{self as drafts, sync::JoinOutcome, BRANCH as STORE_BRANCH};

/// What the source says of itself.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Manifest {
    pub name: String,
    /// The content root in a worktree.
    pub offset: String,
    /// The project, and then its submodules.
    pub code: Vec<Code>,
    pub contents: Contents,
    /// The project slot, in its neutral form.
    pub settings: serde_json::Value,
    /// The MCP servers that have a secret.
    pub secrets: Vec<String>,
}

impl Manifest {
    /// PMV-FR-CWJQ: the other side is another computer, so each name of it that
    /// becomes a path or a ref is checked before the first use.
    pub fn check(&self) -> Result<(), MoveError> {
        let is_id = |id: &str| {
            !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
        };
        let contents = &self.contents;
        let ids = contents.streams.iter().map(|stream| stream.id.as_str());
        let runs = contents.queue.runs.iter();
        let mut ids = ids.chain(runs.flat_map(|run| [run.run_id.as_str(), run.stream_id.as_str()]));
        match code::are_safe(&self.code, &self.offset) && ids.all(is_id) {
            true => Ok(()),
            false => Err(MoveError::damaged()),
        }
    }

    fn project(&self) -> Result<&Code, MoveError> {
        self.code.first().ok_or_else(MoveError::damaged)
    }

    fn origin(&self) -> Option<&str> {
        self.code.first()?.remotes.get("origin").map(String::as_str)
    }
}

/// Where the project goes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Place {
    pub path: String,
    /// The move made the folder, so a move that fails removes it.
    pub made: bool,
    /// For each repository of the project, what it already has.
    pub haves: BTreeMap<String, Vec<String>>,
    pub free: Option<u64>,
    /// The project is in its place, and the author can work in it.
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Placed {
    pub path: String,
    /// PMV-FR-TRHG: what the author must do again there.
    pub left: Vec<Left>,
    /// PMV-FR-HYBO: what both sides have now.
    pub agreed: Digests,
}

const PLACE_FILE: &str = "place.json";

/// PMV-FR-MUGP: a clone of the same repository on this computer.
/// The one that already moved with `peer` comes first.
pub fn find(app: &AppHandle, manifest: &Manifest, peer: &str) -> Option<PathBuf> {
    let recents = app.state::<GlobalSettingsStore>().list_recent_projects().unwrap_or_default();
    let recents = recents.into_iter().filter(|r| !r.path.contains("://")).map(|r| r.path.into());
    let home = dirs::home_dir()?;
    let named = std::iter::once(manifest.name.clone())
        .chain((2..10).map(|number| format!("{}-{number}", manifest.name)))
        .map(|name| home.join(name));
    let mut clones: Vec<PathBuf> =
        recents.chain(named).filter(|path| is_clone_of(path, manifest)).collect();
    clones.sort_by_key(|path| {
        let ground = Ground::new(path, Path::new(&manifest.offset));
        !ground.is_ok_and(|ground| records::moved_with(&ground, peer))
    });
    clones.into_iter().next()
}

fn is_clone_of(path: &Path, manifest: &Manifest) -> bool {
    if !crate::fs::probe_exists(&path.join(".git")) {
        return false;
    }
    let Ok(repo) = Repository::open(path) else { return false };
    let own = repo.find_remote("origin").ok().and_then(|r| r.url().ok().map(str::to_string));
    match (own.as_deref(), manifest.origin()) {
        (Some(own), Some(origin)) => is_same(own, origin),
        // With no `origin` on a side, a common first commit names the repository.
        _ => manifest.code.first().is_some_and(|code| {
            git2::Oid::from_str(&code.root).is_ok_and(|root| repo.find_commit(root).is_ok())
        }),
    }
}

/// PMV-FR-INMO: whether this computer has records of a project that was at `path`. A
/// move that fails removes each record of the folder that it made.
fn has_records(path: &Path, short: &Path, data: &Path) -> bool {
    // The folder is gone, so nothing can be opened there.
    let anchor = crate::changes::canonicalize_lenient(path);
    let identity = crate::repository_store::normalize_identity(&anchor);
    [drafts::store_dir_in(short, &anchor), crate::repository_store::store_dir_in(data, &identity)]
        .iter()
        .any(|folder| crate::fs::probe_exists(folder))
}

/// PMV-FR-INMO: a folder that is not there yet.
fn free_folder(manifest: &Manifest, folder: Option<&str>) -> Result<PathBuf, MoveError> {
    let missing = || MoveError::new(ERR_FAILED, "Choose a folder for the project.");
    let above = match folder {
        Some(folder) => PathBuf::from(folder),
        None => dirs::home_dir().ok_or_else(missing)?,
    };
    if !above.is_absolute() || !crate::fs::probe_is_dir(&above) {
        return Err(missing());
    }
    // The name comes from the other computer.
    let name = name_of(&manifest.name).unwrap_or_else(|| "project".to_string());
    let names = std::iter::once(name.clone()).chain((2..).map(|n| format!("{name}-{n}")));
    let (short, data) = (crate::fs::short_data_dir()?, crate::fs::app_data_dir()?);
    let mut free = names
        .map(|name| above.join(name))
        .filter(|path| !crate::fs::probe_exists(path) && !has_records(path, &short, &data));
    free.next().ok_or_else(missing)
}

fn is_open(app: &AppHandle, path: &Path) -> bool {
    let Some(scopes) = app.try_state::<ProjectScopes>() else { return false };
    let state = scopes.peek::<crate::project::ProjectState>(&path.to_string_lossy());
    state.is_some_and(|state| state.root().is_some())
}

/// The worktree in which the author works in a project that is closed.
fn active_of(app: &AppHandle, anchor: &Path) -> PathBuf {
    let store = app.state::<GlobalSettingsStore>();
    let stored = store.load_active_worktree(&anchor.to_string_lossy()).ok().flatten();
    stored
        .map(PathBuf::from)
        .filter(|path| crate::fs::probe_is_dir(path))
        .unwrap_or_else(|| anchor.into())
}

/// PMV-FR-HZLH … PMV-FR-MUGP: choose the place and give it a clone of `origin`,
/// where this computer can reach it.
pub async fn prepare(
    app: &AppHandle,
    manifest: Manifest,
    shelf: Shelf,
    (folder, new_folder): (Option<String>, bool),
    peer: String,
) -> Result<Place, MoveError> {
    let blocking = |work: Box<dyn FnOnce() -> Result<Place, MoveError> + Send>| async {
        let done = tauri::async_runtime::spawn_blocking(work).await;
        done.map_err(|_| MoveError::new(ERR_FAILED, "A step of the move ended early."))?
    };
    // The search reads each project of this computer.
    let (own, wanted) = (app.clone(), manifest.clone());
    let place = blocking(Box::new(move || {
        choose(&own, &wanted, &shelf, (folder.as_deref(), new_folder), &peer)
    }))
    .await?;
    let path = PathBuf::from(&place.path);
    let is_there = !place.made || crate::fs::probe_exists(&path.join(".git"));
    if !is_there && !clone(app, &manifest, &path).await {
        Repository::init(&path)?;
    }
    blocking(Box::new(move || look(path, place.made))).await
}

/// The folder that an earlier try of this move made and did not fill. One that the
/// move completed is a project of the author now, also where the answer was lost.
fn begun(shelf: &Shelf) -> Option<Place> {
    let path = shelf.file(PLACE_FILE).ok()?;
    let place: Place = serde_json::from_slice(&shelf.fs().read_bytes(&path).ok()?).ok()?;
    if place.done {
        let _ = shelf.fs().delete_path(&path, false);
        return None;
    }
    Some(place).filter(|place| place.made)
}

/// Note the folder that the move made. A move that fails removes it.
fn note(shelf: &Shelf, place: &Place) -> Result<(), MoveError> {
    let text = serde_json::to_vec(place).map_err(|_| MoveError::damaged())?;
    Ok(shelf.fs().write_bytes_atomic(shelf.file(PLACE_FILE)?, &text)?)
}

fn choose(
    app: &AppHandle,
    manifest: &Manifest,
    shelf: &Shelf,
    (folder, new_folder): (Option<&str>, bool),
    peer: &str,
) -> Result<Place, MoveError> {
    shelf.sweep();
    // A move that starts again goes on in the folder that it made.
    if let Some(place) = begun(shelf) {
        if Repository::open(&place.path).is_ok() {
            return Ok(place);
        }
        discard(&place);
    }
    if let Some(path) = find(app, manifest, peer).filter(|_| !new_folder) {
        if is_open(app, &path) {
            return Err(MoveError::new(
                ERR_OPEN_THERE,
                "The copy on this computer is open in another window. Close it there and try again.",
            )
            .with_copy(&path));
        }
        let ground = Ground::new(&path, Path::new(&manifest.offset))?;
        let found = super::check::check(&ground, &active_of(app, &path), None);
        if !found.blockers.is_empty() {
            let message = "The copy on the destination has work that is not done or not committed.";
            let error =
                MoveError { blockers: found.blockers, ..MoveError::new(ERR_BLOCKED, message) };
            return Err(error.with_copy(&path));
        }
        return Ok(Place { path: path.to_string_lossy().into_owned(), ..Default::default() });
    }
    let path = free_folder(manifest, folder)?;
    let place =
        Place { path: path.to_string_lossy().into_owned(), made: true, ..Default::default() };
    note(shelf, &place)?;
    Ok(place)
}

/// Whether a clone of `origin` stands at `path`.
async fn clone(app: &AppHandle, manifest: &Manifest, path: &Path) -> bool {
    let Some(origin) = manifest.origin() else { return false };
    let mut tries = Vec::new();
    if let Some((url, token)) = with_token(app, origin) {
        tries.push((url, Some(token)));
    }
    tries.push((origin.to_string(), None));
    for (url, token) in tries {
        if crate::git::clone::clone(&url, path, token.as_deref(), true).await.is_ok() {
            // The remote keeps the URL that `configure` gives it.
            return true;
        }
        discard(&Place {
            path: path.to_string_lossy().into_owned(),
            made: true,
            ..Default::default()
        });
    }
    false
}

/// PMV-FR-DGKE: the HTTPS URL of a GitHub remote, and the token of this computer
/// for it.
fn with_token(app: &AppHandle, url: &str) -> Option<(String, String)> {
    let https = https_of(url)?;
    let store = app.try_state::<GlobalSettingsStore>()?;
    let tokens = app.try_state::<crate::github_tokens::GithubTokens>()?;
    let token = crate::github_tokens::resolve_remote_token(&store, &tokens, "", &https).ok()??;
    Some((https, token))
}

/// The HTTPS form of an SSH URL of a Git host. `user@host:path` and `ssh://`.
fn https_of(url: &str) -> Option<String> {
    if url.starts_with("https://") {
        return Some(url.to_string());
    }
    let host = crate::github_tokens::host::remote_host(url)?;
    let path = match url.strip_prefix("ssh://") {
        Some(rest) => rest.split_once('/')?.1,
        None if url.contains("://") => return None,
        None => url.split_once(':')?.1,
    };
    Some(format!("https://{host}/{}", path.trim_start_matches('/')))
}

fn look(path: PathBuf, made: bool) -> Result<Place, MoveError> {
    // The key of a project is its path with no link in it.
    let path = crate::changes::canonicalize_lenient(&path);
    let repo = Repository::open(&path)?;
    let mut haves = BTreeMap::from([(String::new(), code::haves(&repo)?)]);
    for (path, own) in code::submodules(&repo) {
        haves.insert(path, code::haves(&own)?);
    }
    let free = crate::fs::probe_free_space(&path);
    Ok(Place { path: path.to_string_lossy().into_owned(), made, haves, free, done: false })
}

/// PMV-FR-GSXS: remove what the move made. A clone that was there stays.
pub fn drop_place(shelf: &Shelf) {
    let place = shelf.file(PLACE_FILE).ok().and_then(|path| shelf.fs().read_bytes(path).ok());
    if let Some(place) = place.and_then(|bytes| serde_json::from_slice::<Place>(&bytes).ok()) {
        discard(&place);
    }
    shelf.remove();
}

fn discard(place: &Place) {
    let path = Path::new(&place.path);
    if !place.made || !crate::fs::probe_exists(path) {
        return;
    }
    let ground = Ground::new(path, Path::new(""));
    if let (Ok(ground), Ok(_)) = (&ground, Repository::open(path)) {
        // The working copies of a new folder are of this move alone.
        for stream in records::streams_of(ground) {
            let store = crate::streams::StreamStore::new(ground.short.clone());
            let _ = ground.fs.delete_owned_tree(store.worktree(&stream.id));
            let _ = ground.fs.delete_path(store.record(&stream.id), false);
        }
        let shelves = Shelves::new(ground);
        for folder in [shelves.store(), shelves.repository()] {
            if ground.fs.exists(&folder) {
                let _ = ground.fs.delete_owned_tree(&folder);
            }
        }
    }
    let Some(above) = path.parent() else { return };
    let fs = crate::fs::FsAccess::builder().author_root(above).build();
    if let Ok(fs) = fs {
        let _ = fs.delete_author_tree(path);
    }
}

pub struct Arrived {
    pub shelf: Shelf,
    pub place: Place,
    /// The pack of each repository that has one, by its path in the project.
    pub packs: BTreeMap<String, PathBuf>,
    pub records: PathBuf,
    /// The other side, as this one names it.
    pub peer: String,
}

/// Put the code and the records in their places. Each comparison comes before
/// the first change, so a move that diverged changes nothing.
pub fn place(app: &AppHandle, manifest: &Manifest, arrived: &Arrived) -> Result<Placed, MoveError> {
    let path = PathBuf::from(&arrived.place.path);
    let repo = Repository::open(&path)?;
    let ground = Ground::new(&path, Path::new(&manifest.offset))?;
    let made = arrived.place.made;
    let fs = arrived.shelf.fs();
    let project = manifest.project()?;
    if let Some(pack) = arrived.packs.get("") {
        code::receive(&repo, fs, pack)?;
    }
    code::verify(&repo, project)?;
    let unpacked = arrived.shelf.file("records")?;
    crate::repository_store::ensure_store_in(
        &ground.data,
        &crate::repository_store::normalize_identity(&ground.anchor),
        &ground.fs,
    )
    .map_err(|_| MoveError::new(ERR_FAILED, "The records of the project have no folder."))?;
    let ids = Ids::settle(&ground, &manifest.contents)?;
    let names = records::open(&ground, &manifest.contents, &arrived.records, &unpacked)?;

    // What differs.
    let mut submodules = Vec::new();
    let mut diverged: Vec<Diverged> = Vec::new();
    let forward =
        match made {
            true => None,
            false => {
                let (forward, differs) = code::compare(&repo, project)?;
                diverged.extend(differs);
                for part in &manifest.code[1..] {
                    let Ok(own) = Repository::open(code::folder_of(&repo, &part.path)?) else {
                        continue;
                    };
                    if let Some(pack) = arrived.packs.get(&part.path) {
                        code::receive(&own, fs, pack)?;
                    }
                    let (forward, differs) = code::compare(&own, part)?;
                    diverged.extend(differs.into_iter().map(|one| Diverged {
                        name: format!("{} in {}", one.name, part.path),
                        ..one
                    }));
                    submodules.push((part.path.clone(), forward));
                }
                diverged.extend(drafts_differ(&repo, &ground, project, &arrived.peer)?);
                let tip = tip_of(project);
                let (_, differs) = records::plan(&ground, &unpacked, &names, &arrived.peer, tip)?;
                diverged.extend(differs);
                Some(forward)
            }
        };
    if !diverged.is_empty() {
        return Err(code::diverged(diverged).with_copy(&path));
    }

    // The code.
    code::configure(&repo, project)?;
    prefer_https(app, &repo)?;
    match &forward {
        None => code::settle_new(&repo, project)?,
        Some(forward) => forward.apply(&repo)?,
    }
    for part in &manifest.code[1..] {
        if let Some((_, forward)) = submodules.iter().find(|(path, _)| *path == part.path) {
            forward.apply(&Repository::open(code::folder_of(&repo, &part.path)?)?)?;
            continue;
        }
        let (own, _) = code::open_submodule(&repo, &part.path)?;
        if let Some(pack) = arrived.packs.get(&part.path) {
            code::receive(&own, fs, pack)?;
        }
        code::verify(&own, part)?;
        code::configure(&own, part)?;
        code::settle_new(&own, part)?;
    }
    code::follow_parents(&repo)?;
    // PMV-FR-NEWP.
    for stream in &manifest.contents.streams {
        let own = records::Stream { id: ids.here(&stream.id), ..stream.clone() };
        working_copy(&ground, &repo, &own)?;
    }
    join_drafts(&repo, &ground, project, &arrived.peer, &names)?;
    // The branch of the drafts changed, so the records are compared again.
    let (plan, differs) =
        records::plan(&ground, &unpacked, &names, &arrived.peer, tip_of(project))?;
    if !differs.is_empty() {
        return Err(code::diverged(differs).with_copy(&path));
    }
    plan.apply(&ground, &unpacked, &manifest.contents)?;
    let logs = records::received(&ground, &unpacked, &names)?;
    let agreed = records::note_arrival(app, &ground, &arrived.peer, plan.agreed, logs)?;
    let store = app.state::<GlobalSettingsStore>();
    let left = settle_settings(&store, &ground, manifest)?;
    // The next move finds this copy, also where the author did not open it yet.
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
    let _ = store.record_recent_project(&name.unwrap_or_default(), &path.to_string_lossy());
    if made {
        note(
            &arrived.shelf,
            &Place { done: true, haves: BTreeMap::new(), ..arrived.place.clone() },
        )?;
    }
    Ok(Placed { path: arrived.place.path.clone(), left, agreed })
}

/// PMV-FR-AXCP: get the files of Git LFS from the remote. Where they do not come,
/// the files stay pointers, and the author reads that.
pub async fn pull_lfs(app: &AppHandle, path: &str, code: &[Code]) -> Option<Left> {
    let mut missing = 0;
    for part in code {
        let token = part.remotes.get("origin").and_then(|url| with_token(app, url));
        let token = token.map(|(_, token)| token);
        let mut folders = vec![Path::new(path).join(&part.path)];
        if part.path.is_empty() {
            // Each work stream has files of its own.
            let ground = Ground::new(Path::new(path), Path::new(""));
            folders.extend(ground.iter().flat_map(working_copies));
        }
        for folder in folders {
            if !crate::git::clone::pull_lfs(&folder, token.as_deref()).await {
                missing += 1;
            }
        }
    }
    (missing > 0).then(|| Left { name: String::new(), reason: "lfs_not_there".to_string() })
}

fn working_copies(ground: &Ground) -> Vec<PathBuf> {
    let store = crate::streams::StreamStore::new(ground.short.clone());
    records::streams_of(ground).iter().map(|stream| store.worktree(&stream.id)).collect()
}

/// PMV-FR-DGKE: a host with a GitHub token has no SSH key for GitHub.
fn prefer_https(app: &AppHandle, repo: &Repository) -> Result<(), MoveError> {
    if cfg!(feature = "desktop") {
        return Ok(());
    }
    for name in repo.remotes()?.iter().filter_map(|name| name.ok().flatten()) {
        let url = repo.find_remote(name)?.url().map(str::to_string).unwrap_or_default();
        if let Some((https, _)) = with_token(app, &url).filter(|(https, _)| *https != url) {
            repo.remote_set_url(name, &https)?;
        }
    }
    Ok(())
}

fn working_copy(
    ground: &Ground,
    repo: &Repository,
    stream: &records::Stream,
) -> Result<(), MoveError> {
    let store = crate::streams::StreamStore::new(ground.short.clone());
    let path = store.worktree(&stream.id);
    if !stream.id.chars().all(|c| c.is_ascii_alphanumeric()) || stream.id.is_empty() {
        return Err(MoveError::damaged());
    }
    if ground.fs.exists(&path) {
        return Ok(());
    }
    drafts::repo::ensure_dir(&ground.fs, &store.streams_root())
        .map_err(|_| MoveError::new(ERR_FAILED, "A work stream has no folder."))?;
    let branch = repo.find_branch(&stream.branch, git2::BranchType::Local)?.into_reference();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&branch));
    repo.worktree(&stream.id, &path, Some(&options))?;
    crate::worktree::normalize_worktree_commondir(repo, &stream.id)
        .map_err(|_| MoveError::new(ERR_FAILED, "A work stream was not made."))
}

// ---- The branch of the drafts ----------------------------------------------------

/// The remote name under which the tip of the source stands for a moment.
const SOURCE: &str = "synthesis-move";

fn tip_of(project: &Code) -> Option<git2::Oid> {
    let tip = project.refs.get(&format!("refs/heads/{STORE_BRANCH}"))?;
    git2::Oid::from_str(tip).ok()
}

/// PMV-FR-CFOI: whether Git can join the drafts of both sides. It changes
/// nothing.
fn drafts_differ(
    repo: &Repository,
    ground: &Ground,
    project: &Code,
    peer: &str,
) -> Result<Option<Diverged>, MoveError> {
    let (Some(theirs), Some(ours)) = (tip_of(project), drafts::repo::local_tip(repo)) else {
        return Ok(None);
    };
    if ours == theirs || repo.graph_descendant_of(ours, theirs)? {
        return Ok(None);
    }
    let differs = Diverged {
        kind: "drafts".to_string(),
        name: "Drafts and notes".to_string(),
        source: None,
        destination: None,
    };
    if repo
        .merge_commits(&repo.find_commit(ours)?, &repo.find_commit(theirs)?, None)?
        .has_conflicts()
    {
        return Ok(Some(differs));
    }
    // A draft that is held here and that the source changed on its branch.
    let Ok(store) = Repository::open(Shelves::new(ground).store()) else { return Ok(None) };
    let unchanged = Plan::unchanged_drafts(ground, peer);
    let base = repo.merge_base(ours, theirs).ok();
    let tree = |oid: git2::Oid| repo.find_commit(oid).and_then(|commit| commit.tree());
    let before = base.map(tree).transpose()?;
    let changes = repo.diff_tree_to_tree(before.as_ref(), Some(&tree(theirs)?), None)?;
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true);
    let held: Vec<String> = store
        .statuses(Some(&mut options))?
        .iter()
        .filter_map(|entry| entry.path().ok().map(str::to_string))
        .filter(|path| !unchanged.iter().any(|file| path.ends_with(file.as_str())))
        .collect();
    let touches = changes.deltas().any(|delta| {
        let path = delta.new_file().path().map(|path| path.to_string_lossy().replace('\\', "/"));
        path.is_some_and(|path| held.contains(&path))
    });
    Ok(touches.then_some(differs))
}

/// Bring the branch of the drafts, and its hidden worktree, to this computer.
fn join_drafts(
    repo: &Repository,
    ground: &Ground,
    project: &Code,
    peer: &str,
    names: &[String],
) -> Result<(), MoveError> {
    let Some(tip) = tip_of(project) else { return Ok(()) };
    let failed = || MoveError::new(ERR_FAILED, "The drafts of the project were not joined.");
    if drafts::repo::local_tip(repo).is_none() {
        repo.branch(STORE_BRANCH, &repo.find_commit(tip)?, false)?;
    }
    let store = Shelves::new(ground).store();
    drafts::repo::ensure_worktree(&ground.fs, repo, &store).map_err(|_| failed())?;
    let hidden = Repository::open(&store)?;
    // The archive or the branch has the next version of these.
    let folder = Shelves::new(ground).drafts();
    let kept: Vec<(PathBuf, Vec<u8>)> = Plan::unchanged_drafts(ground, peer)
        .into_iter()
        .map(|file| folder.join(file))
        .filter_map(|path| Some((path.clone(), ground.fs.read_bytes(path).ok()?)))
        .collect();
    for (path, _) in &kept {
        ground.fs.delete_path(path, false)?;
    }
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.safe().recreate_missing(true);
    hidden.checkout_head(Some(&mut checkout))?;
    let source = format!("refs/remotes/{SOURCE}/{STORE_BRANCH}");
    hidden.reference(&source, tip, true, "move of the project")?;
    let shelf = crate::fs::RootFs::new(Shelves::folder_of(ground), ground.fs.clone());
    let book = drafts::conflicts::ledger::Book::new(Some(shelf));
    let joined = drafts::sync::join_remote(&hidden, SOURCE, &book);
    if let Ok(mut reference) = hidden.find_reference(&source) {
        let _ = reference.delete();
    }
    let done = matches!(
        joined,
        Ok(JoinOutcome::UpToDate | JoinOutcome::FastForwarded | JoinOutcome::Merged)
    );
    let shelves = Shelves::new(ground);
    let comes_again: Vec<PathBuf> = names
        .iter()
        .filter(|name| name.starts_with("drafts/"))
        .filter_map(|name| shelves.path(name))
        .collect();
    // A draft that is still held on the source comes with the archive.
    for (path, bytes) in kept.iter().filter(|(path, _)| !done || comes_again.contains(path)) {
        ground.fs.write_bytes_atomic(path, bytes)?;
    }
    match done {
        true => Ok(()),
        false => Err(failed()),
    }
}

// ---- Settings ----------------------------------------------------------------------

/// PMV-FR-TRHG: the settings of the source, without what this computer does not
/// have.
fn settle_settings(
    store: &GlobalSettingsStore,
    ground: &Ground,
    manifest: &Manifest,
) -> Result<Vec<Left>, MoveError> {
    let failed = |_| MoveError::new(ERR_FAILED, "The settings of the project were not written.");
    let mut left = Vec::new();
    let mut note = |name: &str, reason: &str| {
        left.push(Left { name: name.to_string(), reason: reason.to_string() });
    };
    let mut settings = manifest.settings.clone();
    let places = ground.places();
    let ids = Ids::of(ground);
    super::places::in_json(&mut settings, &|text| Some(ids.here(&places.show(text)?)));
    let tokens = store.load_github_token_registry().unwrap_or_default();
    let token = settings["githubTokenId"].as_str().map(str::to_string);
    if token.is_some_and(|id| !tokens.iter().any(|token| token.id == id)) {
        settings["githubTokenId"] = serde_json::Value::Null;
        note("GitHub token", "token_not_there");
    }
    let trusted = settings["mcpTrust"].as_object().map_or(0, |trust| trust.len());
    if trusted > 0 {
        note(&trusted.to_string(), "mcp_needs_trust");
    }
    store.take_project_slot(&ground.key(), settings).map_err(failed)?;

    let known: Vec<String> = store
        .load_compute_providers()
        .unwrap_or_default()
        .into_iter()
        .map(|provider| provider.id)
        .collect();
    let content = crate::worktree::content_root_in(&ground.anchor, &ground.offset);
    let root = RootFs::new(content, ground.fs.clone());
    let gone = crate::project_settings::executor_pool::keep_known(&root, &known).map_err(failed)?;
    if gone > 0 {
        note(&gone.to_string(), "executor_not_there");
    }
    Ok(left)
}

#[cfg(test)]
mod tests;
