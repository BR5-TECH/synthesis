//! One version beside another (HIS-FR-03, HIS-FR-04, HIS-FR-05, HIS-FR-EPWC).

use std::path::Path;

use git2::{Oid, Repository};
use serde::Serialize;

use super::walk::{file_in, walk_of, Version, Walk};
use super::{Entity, EntityVersion, ERR_UNKNOWN_VERSION};
use crate::fs::{FsError, RootFs};
use crate::git::{looks_binary, marked_binary_by_attributes, normalize_eol, FileRevisions};

/// HIS-FR-03: which view reads the version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DetailKind {
    Text,
    Flow,
}

/// HIS-FR-04: the other side of the comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompareTo {
    Previous,
    Current,
    Version(String),
}

impl CompareTo {
    pub fn from_text(text: Option<&str>) -> CompareTo {
        match text {
            None | Some("previous") => CompareTo::Previous,
            Some("current") => CompareTo::Current,
            Some(hash) => CompareTo::Version(hash.to_string()),
        }
    }
}

/// HIS-FR-05: one artifact that the plan names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowReference {
    pub id: String,
    pub present: bool,
}

/// What `load_version_detail` returns.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionDetail {
    pub kind: DetailKind,
    pub version: EntityVersion,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<EntityVersion>,
    /// HIS-FR-04: whether the other side is `revisions.new`.
    pub other_is_newer: bool,
    pub revisions: FileRevisions,
    /// The Flow of the version. Absent for a text and for a deleted file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub references: Option<Vec<FlowReference>>,
}

/// One side of the comparison: its path in the repository and its bytes.
struct Side {
    spec: String,
    bytes: Option<Vec<u8>>,
}

pub(super) fn find(walk: &Walk, hash: &str) -> Result<usize, String> {
    let oid = Oid::from_str(hash.trim()).map_err(|_| ERR_UNKNOWN_VERSION.to_string())?;
    walk.versions
        .iter()
        .position(|version| version.oid == oid)
        .ok_or_else(|| ERR_UNKNOWN_VERSION.to_string())
}

pub(super) fn bytes_of(repo: &Repository, blob: Option<Oid>) -> Result<Option<Vec<u8>>, String> {
    blob.map(|blob| crate::git::objects::read_blob(repo, blob)).transpose()
}

fn side_of(repo: &Repository, version: &Version) -> Result<Side, String> {
    Ok(Side { spec: version.spec.clone(), bytes: bytes_of(repo, version.blob)? })
}

fn descends(repo: &Repository, from: &Version, to: &Version) -> bool {
    repo.graph_descendant_of(from.oid, to.oid).unwrap_or(false)
}

pub fn load_detail(
    root: &RootFs,
    entity_id: &str,
    hash: &str,
    compare_to: &CompareTo,
) -> Result<VersionDetail, String> {
    let entity = Entity::open(root, entity_id)?;
    let walk = walk_of(&entity)?;
    let repo = &entity.member().repo;
    let at = find(&walk, hash)?;
    let version = &walk.versions[at];
    let this = side_of(repo, version)?;

    let (old, new, other, other_is_newer) = match compare_to {
        CompareTo::Current => {
            let path =
                crate::fs::resolve_under(root.path(), entity_id).map_err(|e| e.to_string())?;
            let bytes = match root.read_bytes(&path) {
                Ok(bytes) => Some(bytes),
                Err(FsError::NotFound { .. }) => None,
                Err(e) => return Err(format!("failed to read {entity_id}: {e}")),
            };
            (this, Side { spec: entity.spec.clone(), bytes }, None, true)
        }
        CompareTo::Previous => {
            // The list holds the versions of every branch that HEAD holds, so
            // the next row can be of a line that this version does not follow.
            let older = walk.versions[at + 1..].iter().find(|older| descends(repo, version, older));
            let side = match (older, &version.before) {
                (Some(older), _) => side_of(repo, older)?,
                // The limit of the list cut the older version off.
                (None, Some((spec, blob))) => {
                    Side { spec: spec.clone(), bytes: bytes_of(repo, Some(*blob))? }
                }
                (None, None) => Side { spec: version.spec.clone(), bytes: None },
            };
            (side, this, older.map(|older| older.shown.clone()), false)
        }
        CompareTo::Version(hash) => {
            let to = find(&walk, hash)?;
            let other = &walk.versions[to];
            let side = side_of(repo, other)?;
            let other_is_newer =
                descends(repo, other, version) || (!descends(repo, version, other) && to < at);
            let shown = Some(other.shown.clone());
            if other_is_newer {
                (this, side, shown, true)
            } else {
                (side, this, shown, false)
            }
        }
    };

    let is_flow = crate::artifacts::resolved_type(root, entity_id)
        == Some(crate::scanning::ArtifactType::Flow);
    let body = match version.blob.filter(|_| is_flow) {
        Some(blob) => {
            bytes_of(repo, Some(blob))?.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        }
        None => None,
    };
    let references = is_flow
        .then(|| references_at(&entity, version.oid, body.as_deref().unwrap_or_default()))
        .transpose()?;
    Ok(VersionDetail {
        kind: if is_flow { DetailKind::Flow } else { DetailKind::Text },
        version: version.shown.clone(),
        other,
        other_is_newer,
        revisions: revisions(repo, old, new),
        body,
        references,
    })
}

/// HIS-FR-EPWC: the two sides on the terms of GTC-FR-16.
fn revisions(repo: &Repository, old: Side, new: Side) -> FileRevisions {
    let is_binary = [&old, &new].into_iter().any(|side| {
        side.bytes.as_deref().is_some_and(looks_binary)
            || marked_binary_by_attributes(repo, &side.spec)
    });
    if is_binary {
        return FileRevisions { old: None, new: None, is_binary: true };
    }
    let text = |side: Side| {
        side.bytes.map(|bytes| normalize_eol(String::from_utf8_lossy(&bytes).into_owned()))
    };
    FileRevisions { old: text(old), new: text(new), is_binary: false }
}

/// HIS-FR-05: each artifact the plan and its items name, once, in the order of
/// the file.
fn references_at(entity: &Entity, commit: Oid, body: &str) -> Result<Vec<FlowReference>, String> {
    let Ok(plan) = serde_json::from_str::<serde_json::Value>(body) else { return Ok(Vec::new()) };
    let items = plan.get("items").and_then(|items| items.as_array()).into_iter().flatten();
    let lists = std::iter::once(plan.get("references"))
        .chain(items.map(|item| item.get("artifactIds")))
        .filter_map(|list| list?.as_array());
    let mut ids: Vec<&str> = Vec::new();
    for id in lists.flatten().filter_map(|id| id.as_str()) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let member = entity.member();
    let commit = member.repo.find_commit(commit).map_err(|e| e.message().to_string())?;
    let tree = commit.tree().map_err(|e| e.message().to_string())?;
    Ok(ids
        .into_iter()
        .map(|id| {
            let spec = member.to_repo(id);
            FlowReference { id: id.to_string(), present: is_present(&tree, &spec) }
        })
        .collect())
}

/// Whether the commit holds a file at `spec`. The files of a submodule are in
/// another repository, so a path below its pointer counts as present.
fn is_present(tree: &git2::Tree<'_>, spec: &str) -> bool {
    file_in(tree, spec).is_some()
        || Path::new(spec).ancestors().skip(1).any(|above| {
            !above.as_os_str().is_empty()
                && tree
                    .get_path(above)
                    .is_ok_and(|entry| entry.kind() == Some(git2::ObjectType::Commit))
        })
}
