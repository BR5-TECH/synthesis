//! HLI-FR-WWII, HLI-FR-WOLK: the link from a specification to the HLD. A
//! specification names the HLD features that it states on its HLD line,
//! `**HLD:** FA-7, FA-9`, before its first heading of level 2. The line is
//! optional, and `none` says that the specification needs no HLD feature.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use tauri::{AppHandle, Runtime};

use crate::fs::RootFs;
use crate::project_scope::ProjectStores as _;
use crate::scanning::{ArtifactType, CandidateStore, ProjectIndex};

/// HLI-FR-WOLK: one specification with the HLD features that it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecLink {
    pub path: String,
    pub title: String,
    /// The IDs of the HLD line in its order. Empty for `none`, and `None`
    /// where the specification has no HLD line.
    pub hld: Option<Vec<String>>,
}

const LINE: &str = "**HLD:**";

/// The title and the HLD line of a specification. Pure.
pub fn parse_head(text: &str) -> (Option<String>, Option<Vec<String>>) {
    let mut title = None;
    let mut fence = false;
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        if line.starts_with("## ") {
            break;
        }
        if title.is_none() {
            title = line.strip_prefix("# ").map(|t| t.trim().to_string());
        }
        if let Some(value) = line.strip_prefix(LINE) {
            return (title, Some(ids_of(value)));
        }
    }
    (title, None)
}

fn ids_of(value: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for id in value.split(',').map(|id| id.trim().trim_matches('`')) {
        if !id.is_empty() && !id.eq_ignore_ascii_case("none") && !ids.iter().any(|i| i == id) {
            ids.push(id.to_string());
        }
    }
    ids
}

/// What the head of one file held when it had this size and this time.
#[derive(Clone)]
struct Read {
    size: u64,
    modified: SystemTime,
    title: Option<String>,
    hld: Option<Vec<String>>,
}

/// The heads that were read, by the absolute path. The gap analysis runs on each
/// change of the Factory, and a corpus holds hundreds of specifications, so a
/// file that did not change is not read again.
fn cache() -> &'static Mutex<HashMap<PathBuf, Read>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Read>>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

fn head_of(root: &RootFs, path: &str) -> Option<(Option<String>, Option<Vec<String>>)> {
    let key = root.path().join(path);
    let info = root.file_info(path).ok()?;
    if let (Some(modified), Ok(cache)) = (info.modified, cache().lock()) {
        if let Some(read) = cache.get(&key) {
            if read.size == info.size && read.modified == modified {
                return Some((read.title.clone(), read.hld.clone()));
            }
        }
    }
    let (title, hld) = parse_head(&root.read_text(path).ok()?);
    if let (Some(modified), Ok(mut cache)) = (info.modified, cache().lock()) {
        let read = Read { size: info.size, modified, title: title.clone(), hld: hld.clone() };
        cache.insert(key, read);
    }
    Some((title, hld))
}

/// HLI-FR-QDVN: whether a path is in an OpenSpec change. A change is a proposal
/// and states nothing yet, so its files are no specifications here.
pub fn in_openspec_change(path: &str) -> bool {
    path.starts_with("openspec/changes/") || path.contains("/openspec/changes/")
}

/// HLI-FR-WOLK: `list_specification_links(root)`. A file that cannot be read is
/// left out.
pub fn list_specification_links<R: Runtime>(app: &AppHandle<R>, root: &RootFs) -> Vec<SpecLink> {
    let candidates = match app.try_project_store::<CandidateStore>() {
        Some(store) => store.candidates(root),
        None => ProjectIndex::build(root).candidates(),
    };
    let mut links: Vec<SpecLink> = candidates
        .iter()
        .filter(|c| c.artifact_type == Some(ArtifactType::Spec) && c.path.ends_with(".md"))
        .filter(|c| !in_openspec_change(&c.path))
        .filter_map(|c| {
            let (title, hld) = head_of(root, &c.path)?;
            Some(SpecLink {
                path: c.path.clone(),
                title: title.unwrap_or_else(|| c.name.clone()),
                hld,
            })
        })
        .collect();
    links.sort_by(|a, b| a.path.cmp(&b.path));
    links
}
