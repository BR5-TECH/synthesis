//! FOR-FR-MKHV, FOR-FR-PGML, FOR-FR-NUES, FOR-FR-EXVF: the scope fingerprint
//! of each item, and the stories of a feature.
//!
//! The fingerprint reads the stories of a feature, the prompt of a draft,
//! or the files of an OpenSpec change. The hash itself is pure over those
//! texts. The order, the edges, the priority, the milestone or the release,
//! and the agent profiles of an item are not part of it (FOR-FR-NUES).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::factory::hld::ChangeRequestRef;
use crate::flow_validation::model::{Item, Kind};
use crate::fs::{EntryKind, RootFs};

use super::model::{FeatureStories, StoriesSource};
use super::plan::{Plan, PlanSource};
use super::status::change_request_of;
use super::store::{AdhocRecord, StateFile};

/// The folder of the OpenSpec changes, relative to the project root.
pub(crate) const OPENSPEC_CHANGES: &str = "openspec/changes";
/// A bound on the files of one change that the fingerprint reads.
const MAX_CHANGE_FILES: usize = 2000;

fn sha_of_parts(parts: &[&str]) -> String {
    let text = serde_json::to_string(parts).unwrap_or_default();
    crate::fs::sha256_bytes(text.as_bytes())
}

/// FOR-FR-MKHV: the fingerprint of a feature from its name, its description,
/// its stories, and its HLD citation.
pub fn feature_fingerprint(item: &Item, stories: &str) -> String {
    let hld = item.hld.clone().unwrap_or_default().join("\n");
    sha_of_parts(&[&item.name, item.description.as_deref().unwrap_or(""), stories, &hld])
}

/// FOR-FR-PGML: the fingerprint of a task or a defect from its name and the
/// hash of the text of its change request.
pub fn task_fingerprint(item: &Item, change_request_hash: &str) -> String {
    sha_of_task(&item.name, change_request_hash)
}

/// [`task_fingerprint`] of a task with this name.
pub fn sha_of_task(name: &str, change_request_hash: &str) -> String {
    sha_of_parts(&[name, change_request_hash])
}

fn is_markdown(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

/// FOR-FR-MKHV, FOR-FR-EXVF: the stories of a feature. A Flow feature keeps
/// them in the first Markdown artifact of its `artifactIds`, or in its
/// description where it has no Markdown artifact. A GitHub feature keeps them
/// in its issue body, which is its description.
pub fn stories_of(root: &RootFs, source: &PlanSource, item: &Item) -> FeatureStories {
    let description = item.description.clone().unwrap_or_default();
    if *source == PlanSource::Github {
        return FeatureStories { text: description, source: StoriesSource::Issue, path: None };
    }
    let path =
        item.artifact_ids.as_deref().unwrap_or_default().iter().find(|p| is_markdown(p)).cloned();
    let Some(path) = path else {
        // FOR-FR-EXVF: the description of a Flow feature is `file` with no path.
        return FeatureStories { text: description, source: StoriesSource::File, path: None };
    };
    let text = crate::fs::resolve_under(root.path(), &path)
        .ok()
        .and_then(|abs| root.read_text(abs).ok())
        .unwrap_or_default();
    FeatureStories { text, source: StoriesSource::File, path: Some(path) }
}

/// The files of a folder, relative to it, sorted, at most `MAX_CHANGE_FILES`.
fn files_under(root: &RootFs, dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let Ok(entries) = root.list_dir(dir.join(&rel)) else { continue };
        for entry in entries {
            let child = rel.join(&entry.name);
            match entry.kind {
                EntryKind::Dir => stack.push(child),
                EntryKind::File => out.push(child),
                _ => {}
            }
            if out.len() >= MAX_CHANGE_FILES {
                break;
            }
        }
    }
    out.sort();
    out
}

/// FOR-FR-PGML: the sha256 of the files of an OpenSpec change: each path
/// with the hash of its bytes, in path order. A change with no folder hashes
/// as no file.
pub fn openspec_change_hash(root: &RootFs, change: &str) -> String {
    let Ok(dir) = crate::fs::resolve_under(root.path(), format!("{OPENSPEC_CHANGES}/{change}"))
    else {
        return crate::fs::sha256_bytes(b"");
    };
    let mut lines = String::new();
    for rel in files_under(root, &dir) {
        let hash = root.sha256_file(dir.join(&rel)).unwrap_or_default();
        lines.push_str(&format!("{}\0{hash}\n", rel.to_string_lossy()));
    }
    crate::fs::sha256_bytes(lines.as_bytes())
}

/// The text of the Markdown files of an OpenSpec change, in path order.
pub fn openspec_change_text(root: &RootFs, change: &str) -> String {
    let Ok(dir) = crate::fs::resolve_under(root.path(), format!("{OPENSPEC_CHANGES}/{change}"))
    else {
        return String::new();
    };
    let files = files_under(root, &dir).into_iter();
    files
        .filter(|rel| is_markdown(&rel.to_string_lossy()))
        .filter_map(|rel| root.read_text(dir.join(rel)).ok())
        .collect::<Vec<_>>()
        .join("\n")
}

/// FOR-FR-PGML: the hash of the text of a change request: the prompt checksum
/// of its draft, or the hash of the files of its OpenSpec change. A draft
/// whose prompt cannot be read hashes as no text.
pub fn change_request_hash(root: &RootFs, change_request: &ChangeRequestRef) -> String {
    match change_request {
        ChangeRequestRef::Draft { draft_id } => crate::drafts::read_draft_prompt(root, draft_id)
            .map(|p| crate::fs::sha256_bytes(p.content.as_bytes()))
            .unwrap_or_else(|_| crate::fs::sha256_bytes(b"")),
        ChangeRequestRef::Openspec { change } => openspec_change_hash(root, change),
    }
}

/// The scope fingerprint of one item, or `None` for a container.
pub fn fingerprint_of(
    root: &RootFs,
    plan: &Plan,
    store: &StateFile,
    item: &Item,
) -> Option<String> {
    match item.kind {
        Kind::Feature => {
            Some(feature_fingerprint(item, &stories_of(root, &plan.source, item).text))
        }
        Kind::Task | Kind::Defect => {
            let cr = change_request_of(item, plan.state(&item.id), store);
            let hash = cr.map(|c| change_request_hash(root, &c)).unwrap_or_default();
            Some(task_fingerprint(item, &hash))
        }
        Kind::Milestone | Kind::Epic => None,
    }
}

/// FOR-FR-PGML: the scope fingerprint of an ad-hoc item: the sha256 of its
/// name and the text of its draft.
pub fn adhoc_fingerprint(root: &RootFs, adhoc: &AdhocRecord) -> String {
    let draft = ChangeRequestRef::Draft { draft_id: adhoc.draft_id.clone() };
    sha_of_parts(&[&adhoc.name, &change_request_hash(root, &draft)])
}

/// The scope fingerprint of each feature, task, defect, and ad-hoc item.
pub fn fingerprints(root: &RootFs, plan: &Plan, store: &StateFile) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = plan
        .document
        .items
        .iter()
        .filter_map(|i| fingerprint_of(root, plan, store, i).map(|f| (i.id.clone(), f)))
        .collect();
    for adhoc in &store.adhoc {
        out.insert(adhoc.id.clone(), adhoc_fingerprint(root, adhoc));
    }
    out
}
