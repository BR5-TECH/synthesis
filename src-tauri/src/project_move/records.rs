//! The records of the application beside the code (PMV-FR-OMFV … PMV-FR-WVFH).
//!
//! In the archive, each record has a name that starts with its **shelf**. A shelf
//! is one folder of the source, and the same folder of the destination. The
//! records are in their neutral form (`places.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::ids::{self, Ids};
use super::merge::{act, missing_lines, Act, Kind};
use super::places::To;
use super::{Diverged, Ground, MoveError};
use crate::fs::{EntryKind, FsAccess, OpenMode};
use crate::graduation::{QueueIndex, StoreBase};
use crate::streams::StreamStore;

/// PMV-FR-HYBO: the digests after the last move with each other side.
const LAST_MOVES: &str = "moves.json";
const DRAFTS: &str = ".synthesis/drafts";
/// How many commits a copy names to a host.
const NEWEST: usize = 10_000;
const DOCUMENTS: &str = "repository/comments/documents/";
const MEMORY: &str = "repository/memory.sqlite";
/// PMV-FR-RDDA: the key of the digest that [`MEMORY`] has on the destination, where
/// it belongs to another default agent. No record has this name.
const CLAIMED_MEMORY: &str = "repository/memory.sqlite of the destination";
const LOCAL: &str = ".synthesis";
/// The facts of a run that belong to the computer or to one CLI session there.
const RUN_FACTS: [&[&str]; 4] =
    [&["remote"], &["liveTurn"], &["checkpoint", "remote"], &["checkpoint", "resume"]];
/// The sections of `local.toml` that are facts of the computer.
const LOCAL_FACTS: [&[&str]; 3] =
    [&["devcontainer_probe"], &["docker_in_docker"], &["github_pending_claims"]];

/// What the archive says beside its files.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Contents {
    pub streams: Vec<Stream>,
    pub queue: QueueIndex,
    /// The id of each document that has a discussion, and its path in the project.
    pub documents: BTreeMap<String, String>,
    /// PMV-FR-VPTL: a digest of the comments and the drafts that the archive takes.
    /// The author can write these also while no run and no turn starts.
    pub written: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Stream {
    pub id: String,
    pub branch: String,
}

pub struct Shelves {
    ground: Ground,
    ids: Ids,
}

impl Shelves {
    pub fn new(ground: &Ground) -> Self {
        Self { ground: ground.clone(), ids: Ids::of(ground) }
    }

    /// The repository store of the project.
    pub fn folder_of(ground: &Ground) -> PathBuf {
        let identity = crate::repository_store::normalize_identity(&ground.anchor);
        crate::repository_store::store_dir_in(&ground.data, &identity)
    }

    pub fn repository(&self) -> PathBuf {
        Self::folder_of(&self.ground)
    }

    /// The hidden worktree of the drafts.
    pub fn store(&self) -> PathBuf {
        crate::synthesis_store::store_dir_in(&self.ground.short, &self.ground.anchor)
    }

    pub fn drafts(&self) -> PathBuf {
        crate::synthesis_store::store_root_in(&self.store(), &self.ground.offset).join(DRAFTS)
    }

    fn folder(&self, shelf: &str) -> Option<PathBuf> {
        let Ground { short, data, anchor, offset, .. } = &self.ground;
        Some(match shelf {
            "repository" => self.repository(),
            "drafts" => self.drafts(),
            "streams" => StreamStore::new(short.clone()).streams_root(),
            "updates" => StreamStore::new(short.clone()).updates_root(),
            "runs" => StoreBase::new(short.clone()).home("run").parent()?.to_path_buf(),
            "activity" => data.join(crate::agent_activity::ACTIVITY_DIRNAME),
            "factory" => crate::factory::orchestrator::store::folder_in(short, &self.ground.key()),
            "local" => crate::worktree::content_root_in(anchor, offset).join(LOCAL),
            _ => return None,
        })
    }

    /// Where a record of the archive is on this computer. A name that leaves its
    /// shelf has no place.
    pub fn path(&self, name: &str) -> Option<PathBuf> {
        let (shelf, rest) = name.split_once('/')?;
        let plain = |part: &str| !part.is_empty() && part != "." && part != ".." && part != ".git";
        let good =
            rest.split('/').all(plain) && !rest.contains(['\\', '\0']) && !rest.contains(':');
        good.then(|| self.folder(shelf).map(|folder| folder.join(self.ids.here(rest)))).flatten()
    }

    /// A record of this computer in its neutral form, or `None` where it is not
    /// there.
    fn neutral(&self, name: &str) -> Option<Vec<u8>> {
        let path = self.path(name)?;
        let bytes = self.ids.first_in(self.ground.fs.read_bytes(path).ok()?);
        Some(neutral(&self.ground, name, &bytes))
    }
}

fn kind_of(name: &str) -> Kind {
    if name.ends_with(".jsonl") {
        Kind::Log
    } else if name.contains("/attachments/") {
        Kind::Blob
    } else if name.starts_with("repository/delivery/layout/")
        || name.starts_with("repository/delivery/view/")
        || name.starts_with("local/")
    {
        Kind::View
    } else {
        Kind::Record
    }
}

/// PMV-FR-WVFH: the log of a run keeps its text, and it can be large.
fn is_run_log(name: &str) -> bool {
    name.starts_with("runs/") || name.starts_with("activity/")
}

fn neutral(ground: &Ground, name: &str, bytes: &[u8]) -> Vec<u8> {
    let bytes = match name {
        "local/local.toml" => without(bytes, &LOCAL_FACTS),
        _ if name.starts_with("runs/") && name.ends_with("/run.toml") => without(bytes, &RUN_FACTS),
        _ => bytes.to_vec(),
    };
    ground.places().rewrite(name, &bytes, To::Neutral)
}

/// A TOML record without some of its fields.
fn without(bytes: &[u8], fields: &[&[&str]]) -> Vec<u8> {
    let Some(mut record) =
        std::str::from_utf8(bytes).ok().and_then(|text| toml::from_str::<toml::Table>(text).ok())
    else {
        return bytes.to_vec();
    };
    let mut changed = false;
    for path in fields {
        let Some((last, above)) = path.split_last() else { continue };
        let mut table = Some(&mut record);
        for name in above {
            table =
                table.and_then(|table| table.get_mut(*name)).and_then(|value| value.as_table_mut());
        }
        changed |= table.is_some_and(|table| table.remove(*last).is_some());
    }
    match changed.then(|| toml::to_string(&record).ok()).flatten() {
        Some(text) => text.into_bytes(),
        None => bytes.to_vec(),
    }
}

// ---- The source ---------------------------------------------------------------

/// The files of a shelf below `rest`, as names of the archive.
fn files(fs: &FsAccess, folder: &Path, name: &str, into: &mut Vec<String>) {
    for entry in fs.list_dir(folder).unwrap_or_default() {
        let below = format!("{name}/{}", entry.name);
        match entry.kind {
            EntryKind::Dir => files(fs, &folder.join(&entry.name), &below, into),
            EntryKind::File => into.push(below),
            // A link would name a place of the source.
            EntryKind::Symlink | EntryKind::Other => {}
        }
    }
}

/// The folder of the drafts in the tree of the `synthesis` branch.
fn prefix_of(hidden: &git2::Repository, drafts: &Path) -> Option<String> {
    let real = |path: &Path| crate::repository_store::normalize_identity(path);
    let root = real(hidden.workdir()?);
    Some(real(drafts).strip_prefix(&root)?.trim_matches('/').to_string())
}

/// The drafts files that the `synthesis` branch does not carry: held drafts, and
/// the private files of each draft.
fn drafts_beside_git(store: &Path, drafts: &Path) -> Vec<String> {
    let Ok(repo) = git2::Repository::open(store) else { return Vec::new() };
    let Some(prefix) = prefix_of(&repo, drafts) else { return Vec::new() };
    let mut options = git2::StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(true)
        .recurse_ignored_dirs(true);
    let Ok(statuses) = repo.statuses(Some(&mut options)) else { return Vec::new() };
    statuses
        .iter()
        .filter(|entry| !entry.status().is_wt_deleted())
        .filter_map(|entry| entry.path().ok().map(str::to_string))
        .filter_map(|path| Some(path.strip_prefix(&prefix)?.strip_prefix('/')?.to_string()))
        .filter(|path| !path.ends_with('/'))
        .filter(|path| {
            !crate::scanning::is_atomic_tmp_name(path.rsplit('/').next().unwrap_or(path))
        })
        .collect()
}

fn queue_of(ground: &Ground) -> Result<QueueIndex, MoveError> {
    let base = StoreBase::new(ground.short.clone());
    let queue = crate::graduation::try_read_queue_index(&ground.fs, &base, &ground.key())?;
    Ok(queue)
}

/// The streams of the project with their ids on this computer.
pub fn streams_of(ground: &Ground) -> Vec<Stream> {
    let store = StreamStore::new(ground.short.clone());
    crate::streams::streams_of(&ground.fs, &store, &ground.key())
        .into_iter()
        // A stream whose working copy is gone has only its branch.
        .filter(|stream| !stream.is_missing)
        .map(|stream| Stream { id: stream.id, branch: stream.branch })
        .collect()
}

/// The name of each record that goes along.
fn names(ground: &Ground, contents: &Contents) -> Vec<String> {
    let (shelves, fs) = (Shelves::new(ground), &ground.fs);
    let mut names = Vec::new();
    files(fs, &shelves.repository(), "repository", &mut names);
    names.retain(|name| {
        let file = name.trim_start_matches("repository/");
        file != crate::repository_store::IDENTITY_FILE
            && file != LAST_MOVES
            && file != ids::FILE
            && !file.starts_with("embeddings.sqlite")
    });
    let drafts = drafts_beside_git(&shelves.store(), &shelves.drafts());
    names.extend(drafts.into_iter().map(|file| format!("drafts/{file}")));
    for stream in &contents.streams {
        for shelf in ["streams", "updates"] {
            names.push(format!("{shelf}/{}.toml", stream.id));
        }
    }
    let base = StoreBase::new(ground.short.clone());
    for run in &contents.queue.runs {
        let id = &run.run_id;
        names.push(format!("runs/{id}/run.toml"));
        files(fs, &base.logs(&shelves.ids.here(id)), &format!("runs/{id}/logs"), &mut names);
        names.push(format!("activity/{id}.jsonl"));
    }
    if let Some(factory) = shelves.folder("factory") {
        files(fs, &factory, "factory", &mut names);
    }
    names.push("local/local.toml".to_string());
    for name in &mut names {
        *name = shelves.ids.first(name);
    }
    names.retain(|name| shelves.path(name).is_some_and(|path| fs.is_file(path)));
    names
}

/// The documents with a discussion, by the id that their path gives.
fn documents_of(ground: &Ground) -> BTreeMap<String, String> {
    let folder = Shelves::new(ground).repository().join("comments/documents");
    let held: BTreeSet<String> = ground
        .fs
        .list_dir(folder)
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry.kind == EntryKind::Dir)
        .map(|entry| entry.name)
        .collect();
    if held.is_empty() {
        return BTreeMap::new();
    }
    let index = git2::Repository::open(&ground.anchor).and_then(|repo| repo.index());
    let Ok(index) = index else { return BTreeMap::new() };
    let paths = index.iter().filter_map(|entry| String::from_utf8(entry.path).ok());
    paths
        .map(|path| (document_id(ground, &path), path))
        .filter(|(id, _)| held.contains(id))
        .collect()
}

fn document_id(ground: &Ground, path: &str) -> String {
    let whole = ground.anchor.join(path);
    crate::documents::id_of_path(&whole.to_string_lossy())
}

pub fn contents(ground: &Ground) -> Result<Contents, MoveError> {
    let mut queue = queue_of(ground)?;
    let places = ground.places();
    let ids = Ids::of(ground);
    queue.project_key = String::new();
    for run in &mut queue.runs {
        run.run_id = ids.first(&run.run_id);
        run.stream_id = ids.first(&run.stream_id);
        if let Some(hidden) = places.hide(&run.worktree_path) {
            run.worktree_path = ids.first(&hidden);
        }
    }
    let mut streams = streams_of(ground);
    for stream in &mut streams {
        stream.id = ids.first(&stream.id);
    }
    let mut contents =
        Contents { streams, queue, documents: documents_of(ground), written: String::new() };
    contents.written = written(ground, &contents)?;
    Ok(contents)
}

fn written(ground: &Ground, contents: &Contents) -> Result<String, MoveError> {
    let shelves = Shelves::new(ground);
    let mut all = String::new();
    for name in names(ground, contents) {
        if !name.starts_with("drafts/") && !name.starts_with("repository/comments/") {
            continue;
        }
        let Some(path) = shelves.path(&name) else { continue };
        let digest = ground.fs.sha256_file(path)?;
        all.push_str(&format!("{name}\0{digest}\n"));
    }
    Ok(crate::fs::sha256_bytes(all.as_bytes()))
}

/// A file of the application as a stream.
struct Reading<'a>(crate::fs::FileHandle<'a>);

impl Read for Reading<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf).map_err(|_| io::Error::other("the file was not read"))
    }
}

struct Writing<'a>(crate::fs::FileHandle<'a>);

impl io::Write for Writing<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write_all(buf).map_err(|_| io::Error::other("the file was not written"))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn broken(_: impl std::fmt::Display) -> MoveError {
    MoveError::new(super::ERR_FAILED, "The records of the project were not packed.")
}

/// Write the archive of the records.
pub fn pack(ground: &Ground, contents: &Contents, into: &Path) -> Result<(), MoveError> {
    let shelves = Shelves::new(ground);
    let file = Writing(ground.fs.open_file(into, OpenMode::Truncate)?);
    let mut archive = tar::Builder::new(zstd::Encoder::new(file, 3).map_err(broken)?);
    for name in names(ground, contents) {
        let Some(path) = shelves.path(&name) else { continue };
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o600);
        // A log can be large, and it stays as it is.
        if kind_of(&name) == Kind::Log && (shelves.ids.is_empty() || is_run_log(&name)) {
            let size = ground.fs.file_info(&path)?.size;
            header.set_size(size);
            let file = Reading(ground.fs.open_file(&path, OpenMode::ReadOnly)?);
            archive.append_data(&mut header, &name, file.take(size)).map_err(broken)?;
        } else if let Some(bytes) = shelves.neutral(&name) {
            header.set_size(bytes.len() as u64);
            archive.append_data(&mut header, &name, bytes.as_slice()).map_err(broken)?;
        }
    }
    let Writing(mut file) = archive.into_inner().map_err(broken)?.finish().map_err(broken)?;
    file.sync()?;
    Ok(())
}

// ---- The destination -----------------------------------------------------------

/// Unpack an archive below `folder`, and give the names of its records on this
/// computer.
pub fn open(
    ground: &Ground,
    contents: &Contents,
    archive: &Path,
    folder: &Path,
) -> Result<Vec<String>, MoveError> {
    let shelves = Shelves::new(ground);
    let file = Reading(ground.fs.open_file(archive, OpenMode::ReadOnly)?);
    let mut archive =
        tar::Archive::new(zstd::Decoder::new(file).map_err(|_| MoveError::damaged())?);
    let mut names = Vec::new();
    for entry in archive.entries().map_err(|_| MoveError::damaged())? {
        let mut entry = entry.map_err(|_| MoveError::damaged())?;
        let name = entry.path().map_err(|_| MoveError::damaged())?;
        let name = name.to_string_lossy().replace('\\', "/");
        // The other side is another computer, so its names are checked here.
        if entry.header().entry_type() != tar::EntryType::Regular || shelves.path(&name).is_none() {
            return Err(MoveError::damaged());
        }
        let name = document_here(ground, contents, name);
        let mut file = ground.fs.open_file(folder.join(&name), OpenMode::Truncate)?;
        io::copy(&mut entry, &mut WritingTo(&mut file)).map_err(|_| MoveError::damaged())?;
        names.push(name);
    }
    Ok(names)
}

/// The id of a document comes from its path, so it is another one here.
fn document_here(ground: &Ground, contents: &Contents, name: String) -> String {
    let known = name
        .strip_prefix(DOCUMENTS)
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(id, file)| Some((contents.documents.get(id)?, file)));
    match known {
        Some((path, file)) => format!("{DOCUMENTS}{}/{file}", document_id(ground, path)),
        None => name,
    }
}

struct WritingTo<'a, 'b>(&'a mut crate::fs::FileHandle<'b>);

impl io::Write for WritingTo<'_, '_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write_all(buf).map_err(|_| io::Error::other("the file was not written"))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub type Digests = BTreeMap<String, String>;

/// What this side noted at the end of its last move with another one.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct LastMove {
    /// The records that both sides had.
    records: Digests,
    /// The logs that both sides had. Their lines decide a merge, so only a question
    /// about new work reads these.
    logs: Digests,
}

/// CLH-FR-CDLH: what a copy of the project on the laptop has now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Copy {
    /// The names that a move can have for the copy.
    pub peers: Vec<String>,
    /// The newest commits below each ref. The host does not know the last ones, and
    /// finds the others.
    pub commits: Vec<String>,
    /// Each record and log, by its name on both sides.
    pub records: Digests,
}

/// The name of a record on both sides: the id of a document comes from its path, which
/// differs.
fn common_name(name: &str, documents: &BTreeMap<String, String>) -> String {
    let known = name
        .strip_prefix(DOCUMENTS)
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(id, file)| Some((documents.get(id)?, file)));
    known.map_or_else(|| name.to_string(), |(path, file)| format!("{DOCUMENTS}{path}/{file}"))
}

/// The records and the logs of the project as they are now.
fn work_of(ground: &Ground) -> Result<Vec<(String, String, Kind)>, MoveError> {
    let mut all = Vec::new();
    for kind in [Kind::Record, Kind::Log] {
        all.extend(digests_of(ground, kind)?.into_iter().map(|(name, at)| (name, at, kind)));
    }
    Ok(all)
}

/// What the project at `ground` has, for the question of a host.
pub fn copy_of(ground: &Ground, peers: Vec<String>) -> Result<Copy, MoveError> {
    let documents = contents(ground)?.documents;
    let records = work_of(ground)?;
    let records = records.iter().map(|(name, at, _)| (common_name(name, &documents), at.clone()));
    let mut records: Digests = records.collect();
    // A draft that is shared here can be a held one there.
    let shelves = Shelves::new(ground);
    let mut drafts = Vec::new();
    files(&ground.fs, &shelves.drafts(), "drafts", &mut drafts);
    for name in drafts {
        let name = shelves.ids.first(&name);
        if let Some(bytes) = shelves.neutral(&name) {
            records.entry(name).or_insert_with(|| crate::fs::sha256_bytes(&bytes));
        }
    }
    let main = git2::Repository::open(&ground.anchor)?;
    let mut commits = newest(&main)?;
    for (_, own) in super::code::submodules(&main) {
        commits.extend(newest(&own)?);
    }
    Ok(Copy { peers, commits, records })
}

fn newest(repo: &git2::Repository) -> Result<Vec<String>, MoveError> {
    let mut walk = repo.revwalk()?;
    walk.set_sorting(git2::Sort::TIME)?;
    walk.push_glob("refs/*")?;
    walk.push_head()?;
    let found: Result<Vec<_>, _> = walk.take(NEWEST).collect();
    Ok(found?.iter().map(ToString::to_string).collect())
}

/// The logs that the source sends. It reads them together with the archive, because
/// work after that is not on the other side.
pub fn sent(ground: &Ground) -> Result<Digests, MoveError> {
    digests_of(ground, Kind::Log)
}

/// The logs that the source has too: each one here with no line more than there.
pub fn received(ground: &Ground, folder: &Path, names: &[String]) -> Result<Digests, MoveError> {
    let shelves = Shelves::new(ground);
    let mut logs = digests_of(ground, Kind::Log)?;
    let there: BTreeSet<&String> = names.iter().collect();
    logs.retain(|name, _| {
        let read = |path: PathBuf| ground.fs.read_text(path).ok();
        let here = shelves.path(name).and_then(read);
        let there = there.contains(name).then(|| read(folder.join(name))).flatten();
        let (Some(here), Some(there)) = (here, there) else { return false };
        let there = if is_run_log(name) { there } else { shelves.ids.here(&there) };
        missing_lines(&there, &here).is_empty()
    });
    Ok(logs)
}

/// Whether a move brought the project at `ground` here from the environment, or there.
pub fn moved_with_environment(ground: &Ground, environment: &str) -> bool {
    last_moves(ground).keys().any(|peer| peer.split('|').next() == Some(environment))
}

fn last_moves(ground: &Ground) -> BTreeMap<String, LastMove> {
    let path = Shelves::new(ground).repository().join(LAST_MOVES);
    let bytes = ground.fs.read_bytes(path).unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Whether the last move of this project with that peer ended.
pub fn moved_with(ground: &Ground, peer: &str) -> bool {
    last_moves(ground).contains_key(peer)
}

/// The digest of each record of one kind, as it is now.
fn digests_of(ground: &Ground, kind: Kind) -> Result<Digests, MoveError> {
    let shelves = Shelves::new(ground);
    let all = names(ground, &contents(ground)?).into_iter().filter(|name| kind_of(name) == kind);
    Ok(all
        .filter_map(|name| {
            let digest = crate::fs::sha256_bytes(&shelves.neutral(&name)?);
            Some((name, digest))
        })
        .collect())
}

/// The end of a move on the destination: the memory gets its owner, and then both
/// sides note `agreed`, which this answers with.
pub fn note_arrival<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    ground: &Ground,
    peer: &str,
    mut agreed: Digests,
    logs: Digests,
) -> Result<Digests, MoveError> {
    settle_memory(app, ground, &mut agreed);
    note_move(ground, peer, agreed.clone(), logs)?;
    Ok(agreed)
}

/// PMV-FR-RDDA: the memory that came with the move goes to the default agent of
/// this computer. The file then differs from the one of the source, and nobody
/// changed it, so `agreed` holds both digests.
fn settle_memory<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    ground: &Ground,
    agreed: &mut Digests,
) {
    let shelves = Shelves::new(ground);
    let digest = || shelves.neutral(MEMORY).map(|bytes| crate::fs::sha256_bytes(&bytes));
    let arrived = digest();
    // A file that changed here since the last move keeps its difference.
    if arrived.is_none() || agreed.get(MEMORY) != arrived.as_ref() {
        return;
    }
    crate::agent_memory::claim_moved(app, &shelves.repository());
    if let Some(claimed) = digest().filter(|claimed| Some(claimed) != arrived.as_ref()) {
        agreed.insert(CLAIMED_MEMORY.into(), claimed);
    }
}

/// PMV-FR-HYBO: note what both sides have now.
pub fn note_move(
    ground: &Ground,
    peer: &str,
    records: Digests,
    logs: Digests,
) -> Result<(), MoveError> {
    let repository = Shelves::new(ground).repository();
    crate::repository_store::ensure_store_in(
        &ground.data,
        &crate::repository_store::normalize_identity(&ground.anchor),
        &ground.fs,
    )
    .map_err(|_| MoveError::new(super::ERR_FAILED, "The records of the project have no folder."))?;
    let mut moves = last_moves(ground);
    moves.insert(peer.to_string(), LastMove { records, logs });
    let text = serde_json::to_vec(&moves).map_err(broken)?;
    ground.fs.write_bytes_atomic(repository.join(LAST_MOVES), &text)?;
    Ok(())
}

/// How many records are only here (CLH-FR-CDLH). A copy has a record where it has the
/// same version now, or where it got this version with a move and still has the record.
// Only the service asks this.
#[cfg_attr(not(feature = "windowless"), allow(dead_code))]
pub fn only_here(ground: &Ground, copies: &[Copy]) -> Result<usize, MoveError> {
    let documents = contents(ground)?.documents;
    let moves = last_moves(ground);
    let is_new = |(name, digest, kind): &(String, String, Kind)| {
        let common = common_name(name, &documents);
        !copies.iter().any(|copy| {
            let Some(there) = copy.records.get(&common) else { return false };
            let mut last = copy.peers.iter().filter_map(|peer| moves.get(peer));
            let came = |last: &LastMove| match kind {
                Kind::Log => last.logs.get(name) == Some(digest),
                _ => {
                    last.records.get(name) == Some(digest)
                        || (name == MEMORY && last.records.get(CLAIMED_MEMORY) == Some(digest))
                }
            };
            there == digest || last.any(came)
        })
    };
    Ok(work_of(ground)?.iter().filter(|one| is_new(one)).count())
}

/// What the archive does to the records of this computer.
pub struct Plan {
    acts: Vec<(String, Act)>,
    /// PMV-FR-HYBO: what both sides have after this. A record that only one side
    /// has is not in it.
    pub agreed: Digests,
}

/// The drafts of the branch here, compared with the branch of the source.
struct Branch {
    prefix: String,
    /// The drafts here, those of the source, and those from which both sides came.
    trees: [Option<git2::Oid>; 3],
    repo: git2::Repository,
}

impl Branch {
    fn of(shelves: &Shelves, source: Option<git2::Oid>) -> Option<Self> {
        let repo = git2::Repository::open(shelves.store()).ok()?;
        let prefix = prefix_of(&repo, &shelves.drafts())?;
        let own = repo.head().ok()?.target()?;
        let base = source.and_then(|source| repo.merge_base(own, source).ok());
        let tree = |commit: git2::Oid| Some(repo.find_commit(commit).ok()?.tree_id());
        let trees = [tree(own), source.and_then(tree), base.and_then(tree)];
        Some(Self { prefix, trees, repo })
    }

    /// Whether the source wrote its version of a shared draft on the one that is
    /// here, or on the one that its branch brings here.
    fn is_base_of(&self, file: &str) -> bool {
        let path = format!("{}/{file}", self.prefix);
        let blob = |tree: &Option<git2::Oid>| {
            Some(self.repo.find_tree((*tree)?).ok()?.get_path(Path::new(&path)).ok()?.id())
        };
        let [own, source, base] = self.trees.each_ref().map(blob);
        own.is_some() && (own == source || own == base)
    }
}

/// Compare the unpacked records with those of this computer. `drafts` is the
/// commit of the branch of the drafts on the source. It changes nothing.
pub fn plan(
    ground: &Ground,
    folder: &Path,
    names: &[String],
    peer: &str,
    drafts: Option<git2::Oid>,
) -> Result<(Plan, Vec<Diverged>), MoveError> {
    let shelves = Shelves::new(ground);
    let moves = last_moves(ground);
    let last = moves.get(peer).map(|last| &last.records);
    let held: BTreeSet<String> =
        drafts_beside_git(&shelves.store(), &shelves.drafts()).into_iter().collect();
    let branch = Branch::of(&shelves, drafts);
    let mut all: BTreeSet<&String> = names.iter().collect();
    all.extend(last.into_iter().flat_map(Digests::keys).filter(|name| *name != CLAIMED_MEMORY));
    // PMV-FR-RDDA: the two forms of the memory after the last move are one version.
    let claimed = last.and_then(|last| Some((last.get(CLAIMED_MEMORY)?, last.get(MEMORY)?)));
    let one_version = |name: &str, digest: String| match claimed {
        Some((claimed, sent)) if name == MEMORY && *claimed == digest => sent.clone(),
        _ => digest,
    };
    let there: BTreeSet<&String> = names.iter().collect();
    let (mut acts, mut diverged, mut agreed) = (Vec::new(), Vec::new(), Digests::new());
    for name in all {
        let kind = kind_of(name);
        let digest = |bytes: Vec<u8>| crate::fs::sha256_bytes(&bytes);
        let mine = match kind {
            // The lines decide, and not the digest.
            Kind::Log => shelves.path(name).filter(|p| ground.fs.is_file(p)).map(|_| "here".into()),
            _ => shelves.neutral(name).map(|bytes| one_version(name, digest(bytes))),
        };
        let theirs = match (there.contains(name), kind) {
            (false, _) => None,
            (true, Kind::Log) => Some("there".to_string()),
            (true, _) => Some(one_version(name, digest(ground.fs.read_bytes(folder.join(name))?))),
        };
        let mut before = last.and_then(|last| last.get(name)).cloned();
        let shared = name.strip_prefix("drafts/").filter(|file| !held.contains(*file));
        if shared.is_some_and(|file| branch.as_ref().is_some_and(|b| b.is_base_of(file))) {
            before = mine.clone();
        }
        let act = match (shared, &theirs) {
            // PMV-FR-MUGP: the branch carries a shared draft, and its removal too. The
            // archive names only what the source did not share.
            (Some(_), None) => Act::Keep,
            _ => act(kind, before.as_deref(), mine.as_deref(), theirs.as_deref()),
        };
        if act == Act::Conflict {
            diverged.push(name_of(&shelves, folder, name));
        }
        if let (Kind::Record, Some(theirs)) = (kind, &theirs) {
            // Where only this side changed it, both still know the version before that.
            let is_older = act == Act::Keep && before.as_ref() == Some(theirs);
            if act == Act::Take || mine.as_ref() == Some(theirs) || is_older {
                agreed.insert(name.clone(), theirs.clone());
            }
        }
        acts.push((name.clone(), act));
    }
    if let Some((claimed, _)) = claimed.filter(|(_, sent)| agreed.get(MEMORY) == Some(sent)) {
        agreed.insert(CLAIMED_MEMORY.into(), claimed.clone());
    }
    diverged.dedup();
    Ok((Plan { acts, agreed }, diverged))
}

/// The words with which the author knows a record.
fn name_of(shelves: &Shelves, folder: &Path, name: &str) -> Diverged {
    let of = |kind: &str, name: String| Diverged {
        kind: kind.to_string(),
        name,
        source: None,
        destination: None,
    };
    let Some(file) = name.strip_prefix("drafts/") else {
        let words = match name.split('/').nth(if name.starts_with("repository/") { 1 } else { 0 }) {
            Some("drafts") => "publication of a draft",
            Some("streams" | "updates") => "work stream",
            Some("runs") => "implementation run",
            Some("factory") => "Factory",
            Some("delivery") => "Delivery map",
            _ => "record of the project",
        };
        return of("record", words.to_string());
    };
    // The folder of the draft holds its record.
    let title = Path::new(file).ancestors().skip(1).find_map(|above| {
        let record = above.join("draft.toml");
        [folder.join("drafts").join(&record), shelves.drafts().join(&record)].iter().find_map(
            |at| {
                let table: toml::Table = shelves.ground.fs.read_toml(at).ok()?;
                table.get("name")?.as_str().map(str::to_string)
            },
        )
    });
    of("draft", title.unwrap_or_else(|| file.split('/').next().unwrap_or(file).to_string()))
}

impl Plan {
    /// Put the records in their places (PMV-FR-NEVP, PMV-FR-WVFH).
    pub fn apply(
        &self,
        ground: &Ground,
        folder: &Path,
        contents: &Contents,
    ) -> Result<(), MoveError> {
        let shelves = Shelves::new(ground);
        let (fs, places) = (&ground.fs, ground.places());
        for (name, act) in &self.acts {
            let Some(place) = shelves.path(name) else { continue };
            let unpacked = folder.join(name);
            match act {
                Act::Keep | Act::Conflict => {}
                Act::Remove => fs.delete_path(&place, false)?,
                Act::Take if is_run_log(name) && kind_of(name) == Kind::Log => {
                    copy(fs, &unpacked, &place, OpenMode::Truncate)?;
                }
                Act::Take => {
                    let bytes = places.rewrite(name, &fs.read_bytes(&unpacked)?, To::Here);
                    fs.write_bytes_atomic(&place, &shelves.ids.here_in(bytes))?;
                }
                Act::Join => {
                    let here = fs.read_text(&place)?;
                    let there = fs.read_text(&unpacked)?;
                    let there = if is_run_log(name) { there } else { shelves.ids.here(&there) };
                    let lines = missing_lines(&here, &there);
                    if !lines.is_empty() {
                        fs.append_lines(&place, &lines)?;
                    }
                }
            }
        }
        self.queue(ground, contents)
    }

    /// The order of the runs of both sides. A run that both have takes the entry
    /// of the side whose record counts.
    fn queue(&self, ground: &Ground, contents: &Contents) -> Result<(), MoveError> {
        let base = StoreBase::new(ground.short.clone());
        let ids = Ids::of(ground);
        let mut queue = queue_of(ground)?;
        queue.project_key = ground.key();
        let taken: BTreeSet<&str> = self
            .acts
            .iter()
            .filter(|(_, act)| *act == Act::Take)
            .filter_map(|(name, _)| name.strip_prefix("runs/")?.strip_suffix("/run.toml"))
            .collect();
        for run in &contents.queue.runs {
            let (mut run, is_taken) = (run.clone(), taken.contains(run.run_id.as_str()));
            if let Some(path) = ground.places().show(&run.worktree_path) {
                run.worktree_path = ids.here(&path);
            }
            run.run_id = ids.here(&run.run_id);
            run.stream_id = ids.here(&run.stream_id);
            match queue.runs.iter_mut().find(|own| own.run_id == run.run_id) {
                Some(own) if is_taken => *own = run,
                Some(_) => {}
                None => queue.runs.push(run),
            }
        }
        if queue.runs.is_empty() {
            return Ok(());
        }
        crate::graduation::write_queue_index(&ground.fs, &base, &queue).map_err(|_| {
            MoveError::new(super::ERR_FAILED, "The order of the runs was not written.")
        })
    }

    /// The held drafts here that the last move brought and nobody changed: the
    /// branch or the archive brings their next version.
    pub fn unchanged_drafts(ground: &Ground, peer: &str) -> Vec<String> {
        let shelves = Shelves::new(ground);
        let moves = last_moves(ground);
        let Some(last) = moves.get(peer) else { return Vec::new() };
        drafts_beside_git(&shelves.store(), &shelves.drafts())
            .into_iter()
            .filter(|file| {
                let name = format!("drafts/{file}");
                let now = shelves.neutral(&name).map(|bytes| crate::fs::sha256_bytes(&bytes));
                kind_of(&name) == Kind::Record
                    && now.is_some()
                    && now.as_ref() == last.records.get(&name)
            })
            .collect()
    }
}

fn copy(fs: &FsAccess, from: &Path, to: &Path, mode: OpenMode) -> Result<(), MoveError> {
    let mut source = fs.open_file(from, OpenMode::ReadOnly)?;
    let mut target = fs.open_file(to, mode)?;
    let mut part = vec![0; 1024 * 1024];
    loop {
        let read = source.read(&mut part)?;
        if read == 0 {
            return Ok(target.sync()?);
        }
        target.write_all(&part[..read])?;
    }
}

#[cfg(test)]
mod tests;
