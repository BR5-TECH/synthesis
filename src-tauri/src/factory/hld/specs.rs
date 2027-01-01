//! HLI-FR-WOLK, HLI-FR-QDVN: the specifications of a project. Synthesis keeps
//! no link between an HLD part and a specification.

use tauri::{AppHandle, Runtime};

use crate::fs::RootFs;
use crate::project_scope::ProjectStores as _;
use crate::scanning::{ArtifactType, CandidateStore, ProjectIndex};

/// HLI-FR-WOLK: one specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecLink {
    pub path: String,
    pub title: String,
}

/// The title of a specification: its first heading of level 1. Pure.
pub fn title_of(text: &str) -> Option<String> {
    let mut fence = false;
    for line in text.lines() {
        let start = line.trim_start();
        if start.starts_with("```") || start.starts_with("~~~") {
            fence = !fence;
        } else if !fence {
            if let Some(title) = line.strip_prefix("# ") {
                return Some(title.trim().to_string());
            }
        }
    }
    None
}

/// HLI-FR-QDVN: whether a path is in an OpenSpec change. A change is a proposal
/// and states nothing yet, so its files are no specifications here.
pub fn in_openspec_change(path: &str) -> bool {
    path.starts_with("openspec/changes/") || path.contains("/openspec/changes/")
}

/// HLI-FR-WOLK: `list_specification_links(root)`, in path order. A file that
/// cannot be read is left out.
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
            let title = title_of(&root.read_text(&c.path).ok()?);
            Some(SpecLink { path: c.path.clone(), title: title.unwrap_or_else(|| c.name.clone()) })
        })
        .collect();
    links.sort_by(|a, b| a.path.cmp(&b.path));
    links
}
