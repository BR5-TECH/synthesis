//! The walk that finds the versions of a file (HIS-FR-NQTE to HIS-FR-OAZH).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use git2::{Commit, Delta, Oid, Repository, Tree};
use serde::Serialize;

use super::Entity;
use crate::fs::RootFs;

/// HIS-FR-BXJM: the most versions a list holds, and the most commits it reads.
pub const MAX_VERSIONS: usize = 200;
pub const MAX_COMMITS: usize = 20_000;

/// HIS-FR-09: how many lists stay in memory.
const KEPT_LISTS: usize = 8;

/// HIS-FR-KFYR: what a version did to the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionStatus {
    Added,
    Modified,
    Renamed,
    Deleted,
}

/// HIS contract surface `EntityVersion`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityVersion {
    pub hash: String,
    pub short_hash: String,
    /// The first line of the message.
    pub commit_message: String,
    pub author: String,
    /// The commit time in Unix seconds, UTC.
    pub timestamp: i64,
    /// The project-relative path of the file in this version.
    pub path: String,
    pub status: VersionStatus,
    /// Whether `HEAD` holds this content at the present path.
    pub is_current: bool,
}

/// What `list_versions_for_entity` returns.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityVersions {
    pub versions: Vec<EntityVersion>,
    /// More versions exist than the list holds.
    pub truncated: bool,
    /// Older commits were not read, so older versions can exist.
    pub unread: bool,
    /// Absent when `HEAD` is detached or the branch has no commit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// One version with what the module needs to read it.
#[derive(Clone, Debug)]
pub(super) struct Version {
    pub oid: Oid,
    /// The path in the repository, in this version.
    pub spec: String,
    /// The content, or `None` for a version that deleted the file.
    pub blob: Option<Oid>,
    /// The path and the content in the first parent, for a version whose next
    /// older version the limit cut off.
    pub before: Option<(String, Oid)>,
    pub shown: EntityVersion,
}

/// The walk of one path from one `HEAD` commit.
#[derive(Debug, Default)]
pub(super) struct Walk {
    pub versions: Vec<Version>,
    pub truncated: bool,
    pub unread: bool,
}

type Key = (std::path::PathBuf, Oid, String);
static KEPT: Mutex<Vec<(Key, Arc<Walk>)>> = Mutex::new(Vec::new());

/// The versions of `entity_id`, for the command.
pub fn list_versions_in(root: &RootFs, entity_id: &str) -> Result<EntityVersions, String> {
    let entity = Entity::open(root, entity_id)?;
    let walk = walk_of(&entity)?;
    Ok(EntityVersions {
        versions: walk.versions.iter().map(|version| version.shown.clone()).collect(),
        truncated: walk.truncated,
        unread: walk.unread,
        branch: entity.member().branch(),
    })
}

/// HIS-FR-09: the walk of `entity` from the present `HEAD`, from memory where
/// this `HEAD` was walked before.
pub(super) fn walk_of(entity: &Entity) -> Result<Arc<Walk>, String> {
    let member = entity.member();
    // HIS-FR-OAZH: a branch with no commit has no version.
    let Some(head) = member.head_id() else { return Ok(Arc::default()) };
    let key: Key = (member.repo.path().to_path_buf(), head, entity.spec.clone());
    if let Some((_, kept)) = lists().iter().find(|(known, _)| *known == key) {
        return Ok(kept.clone());
    }
    let limits = (MAX_VERSIONS, MAX_COMMITS);
    let walk = Arc::new(walk_from(entity, head, limits)?);
    let mut kept = lists();
    kept.retain(|(known, _)| *known != key);
    kept.insert(0, (key, walk.clone()));
    kept.truncate(KEPT_LISTS);
    Ok(walk)
}

fn lists() -> std::sync::MutexGuard<'static, Vec<(Key, Arc<Walk>)>> {
    KEPT.lock().unwrap_or_else(|error| error.into_inner())
}

fn failed(error: git2::Error) -> String {
    format!("failed to walk the history: {}", error.message())
}

/// The content of `spec` in `tree`, or `None` where the tree holds no file there.
/// A symbolic link is no file: its content is only the name of another one.
pub(super) fn file_in(tree: &Tree<'_>, spec: &str) -> Option<Oid> {
    let entry = tree.get_path(Path::new(spec)).ok()?;
    let is_link = entry.filemode() == i32::from(git2::FileMode::Link);
    (entry.kind() == Some(git2::ObjectType::Blob) && !is_link).then(|| entry.id())
}

/// The path that a commit has to look for, and whether the commit holds it.
struct Wanted {
    spec: String,
    held: bool,
}

/// HIS-FR-NQTE, HIS-FR-KFYR, HIS-FR-VLSO, HIS-FR-BXJM. `limits` are the most
/// versions and the most commits.
///
/// Each commit has its own path, which its children give it. So a rename on one
/// side of a merge does not change the path that the other side looks for.
pub(super) fn walk_from(
    entity: &Entity,
    head: Oid,
    limits: (usize, usize),
) -> Result<Walk, String> {
    let member = entity.member();
    let repo = &member.repo;
    let mut walk = repo.revwalk().map_err(failed)?;
    // No sorting: libgit2 then reads by commit time and only as far as this loop
    // goes. Each sorted walk reads the whole history before its first commit.
    walk.push(head).map_err(failed)?;
    let mut wanted: HashMap<Oid, Wanted> =
        HashMap::from([(head, Wanted { spec: entity.spec.clone(), held: true })]);
    let mut out = Walk::default();
    for (read, oid) in walk.enumerate() {
        if read == limits.1 {
            out.unread = true;
            break;
        }
        let oid = oid.map_err(failed)?;
        let commit = repo.find_commit(oid).map_err(failed)?;
        let tree = commit.tree().map_err(failed)?;
        let spec = wanted.remove(&oid).map_or_else(|| entity.spec.clone(), |wanted| wanted.spec);
        let now = file_in(&tree, &spec);
        let mut parents = Vec::new();
        for parent in commit.parents() {
            let tree = parent.tree().map_err(failed)?;
            let file = file_in(&tree, &spec);
            parents.push((parent.id(), tree, file));
        }
        let differs = if parents.is_empty() {
            now.is_some()
        } else {
            parents.iter().all(|(_, _, before)| *before != now)
        };
        let mut earlier = None;
        if differs {
            if out.versions.len() == limits.0 {
                out.truncated = true;
                break;
            }
            let is_new = parents.iter().all(|(_, _, before)| before.is_none());
            if let (true, Some((_, before, _))) = (is_new, parents.first()) {
                earlier = renamed_from(repo, before, &tree, &member.prefix, &spec)?;
            }
            let status = match (now, is_new, &earlier) {
                (None, ..) => VersionStatus::Deleted,
                (Some(_), true, Some(_)) => VersionStatus::Renamed,
                (Some(_), true, None) => VersionStatus::Added,
                (Some(_), false, _) => VersionStatus::Modified,
            };
            let before = parents.first().and_then(|(_, tree, file)| match &earlier {
                Some(path) => file_in(tree, path).map(|blob| (path.clone(), blob)),
                None => file.map(|blob| (spec.clone(), blob)),
            });
            let path = member.to_project(&spec).unwrap_or_else(|| spec.clone());
            let shown = shown(&commit, path, status);
            out.versions.push(Version { oid, spec: spec.clone(), blob: now, before, shown });
        }
        for (parent, tree, _) in &parents {
            let next = earlier.as_ref().unwrap_or(&spec);
            let held = file_in(tree, next).is_some();
            // A path that the parent holds wins over one that it does not hold.
            if wanted.get(parent).is_none_or(|known| held && !known.held) {
                wanted.insert(*parent, Wanted { spec: next.clone(), held });
            }
        }
    }
    let head = repo.find_commit(head).and_then(|commit| commit.tree()).map_err(failed)?;
    let current = file_in(&head, &entity.spec);
    for version in &mut out.versions {
        version.shown.is_current = current.is_some() && version.blob == current;
    }
    Ok(out)
}

/// HIS-FR-VLSO: the path of the file that the commit moved to `spec`.
fn renamed_from<'r>(
    repo: &'r Repository,
    before: &Tree<'r>,
    now: &Tree<'r>,
    prefix: &str,
    spec: &str,
) -> Result<Option<String>, String> {
    let diff = crate::git::tree_diff(repo, Some(before), now, prefix, &[])?;
    let found = diff.deltas().find(|delta| {
        delta.status() == Delta::Renamed && delta.new_file().path() == Some(Path::new(spec))
    });
    Ok(found.and_then(|delta| delta.old_file().path().map(crate::changes::to_forward)))
}

fn shown(commit: &Commit<'_>, path: String, status: VersionStatus) -> EntityVersion {
    let hash = commit.id().to_string();
    EntityVersion {
        short_hash: short(&hash),
        hash,
        commit_message: String::from_utf8_lossy(commit.message_bytes())
            .lines()
            .next()
            .unwrap_or_default()
            .to_string(),
        author: String::from_utf8_lossy(commit.author().name_bytes()).into_owned(),
        timestamp: commit.time().seconds(),
        path,
        status,
        is_current: false,
    }
}

pub(super) fn short(hash: &str) -> String {
    hash.chars().take(7).collect()
}
