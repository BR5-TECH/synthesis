//! The HLD index of a project (`HLI-hld-index.md` HLI-FR-MNWL, HLI-FR-OBQV,
//! HLI-FR-KXUJ, HLI-FR-WQSZ). It reads the HLD files through `FsAccess` and
//! writes nothing.

use std::collections::HashSet;

use crate::fs::RootFs;
use crate::project_settings::factory_settings::{Component, FactorySettingsRecord};

use super::parse::parse_features;
use super::{HldDuplicate, HldFeature, HldFile, HldIndex, DEFAULT_HLD_PATH};

/// HLI-FR-MNWL: the HLD files of the settings, in their order. Where the
/// setting is unset, the files are `docs/HLD.md` where it exists, and none
/// otherwise.
pub fn hld_paths(root: &RootFs, record: &FactorySettingsRecord) -> Vec<String> {
    match &record.hld_paths {
        Some(paths) => paths.clone(),
        None if root.is_file(DEFAULT_HLD_PATH) => vec![DEFAULT_HLD_PATH.to_string()],
        None => Vec::new(),
    }
}

/// HLI-FR-OBQV: the component whose path holds `path`, or `None`. Where the
/// paths of several components hold it, the longest path wins.
pub fn component_of(path: &str, components: &[Component]) -> Option<String> {
    components
        .iter()
        .filter(|c| {
            let base = c.path.trim_end_matches('/');
            !base.is_empty()
                && (path == base || path.strip_prefix(base).is_some_and(|r| r.starts_with('/')))
        })
        .max_by_key(|c| c.path.trim_end_matches('/').len())
        .map(|c| c.name.clone())
}

/// HLI-FR-KXUJ, HLI-FR-WQSZ: the index of `files`, each a path and its text
/// (`None` where the file does not exist), in the order of the settings. The
/// first occurrence of an ID is the feature; each later one is a duplicate.
/// Pure.
pub fn index_of(files: Vec<(String, Option<String>)>, components: &[Component]) -> HldIndex {
    let mut seen: HashSet<String> = HashSet::new();
    let mut index = HldIndex::default();
    for (path, text) in files {
        let mut features = Vec::new();
        for f in text.as_deref().map(parse_features).unwrap_or_default() {
            if !seen.insert(f.id.clone()) {
                index.duplicates.push(HldDuplicate { id: f.id, path: path.clone(), line: f.line });
                continue;
            }
            features.push(HldFeature {
                id: f.id,
                title: f.title,
                capability: f.capability,
                line: f.line,
                text_hash: f.text_hash,
            });
        }
        index.files.push(HldFile {
            component: component_of(&path, components),
            missing: text.is_none(),
            path,
            features,
        });
    }
    index
}

/// HLI-FR-WQSZ: read the HLD files of `record` from `root` and index them. A
/// file that cannot be read as text is reported as missing, with its error in
/// `unreadable`.
pub fn read_index(root: &RootFs, record: &FactorySettingsRecord) -> (HldIndex, Vec<String>) {
    let mut unreadable = Vec::new();
    let files = hld_paths(root, record)
        .into_iter()
        .map(|path| {
            let text = if root.is_file(&path) {
                match root.read_text(&path) {
                    Ok(text) => Some(text),
                    Err(e) => {
                        unreadable.push(e.to_string());
                        None
                    }
                }
            } else {
                None
            };
            (path, text)
        })
        .collect();
    (index_of(files, &record.components), unreadable)
}
