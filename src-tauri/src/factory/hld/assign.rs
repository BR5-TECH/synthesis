//! HLI-FR-EFVS to HLI-FR-XYYC: `assign_hld_feature_id(path, line, title)`.
//! It gives the next free ID to a titled list item or heading of an HLD file
//! that has none, and writes it as an ID marker (HLI-FR-PRNP).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::factory::error::{
    ERR_HLD_CHANGED, ERR_HLD_NOT_WRITTEN, ERR_NOT_A_FEATURE_LINE, ERR_UNKNOWN_HLD_FILE,
};
use crate::factory::orchestrator::store::lock_for;
use crate::factory::settings::{project_root, read_record};
use crate::factory::FactoryError;
use crate::logging::{log_info, log_warn, Domain, LogBuffer};

use super::index::{hld_paths, read_index};
use super::parse::{capability_at, titled_line, with_marker};
use super::specs::list_specification_links;
use super::HldIndex;

/// The prefix of a file whose features and headings give none.
const FALLBACK_PREFIX: &str = "FT";

/// HLI contract surface: the answer of `assign_hld_feature_id`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AssignedId {
    pub id: String,
}

/// The prefix and the number of an ID such as `FA-20`, or `None` where the
/// part after its last `-` is no number.
fn split_id(id: &str) -> Option<(&str, u64)> {
    let (prefix, number) = id.rsplit_once('-')?;
    (!prefix.is_empty()).then_some((prefix, number.parse().ok()?))
}

/// The most frequent prefix of `ids`. Of two with the same count, the first
/// one in the alphabet.
fn common_prefix<'a>(ids: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (prefix, _) in ids.filter_map(split_id) {
        *counts.entry(prefix).or_default() += 1;
    }
    let most = counts.values().copied().max()?;
    counts.into_iter().find(|(_, n)| *n == most).map(|(prefix, _)| prefix.to_string())
}

/// HLI-FR-OGPB: the prefix of a capability with no feature. `used` holds the
/// prefixes of the other capabilities.
fn new_prefix(capability: Option<&str>, used: &HashSet<String>) -> String {
    let heading = capability.unwrap_or_default();
    if let Some((code, _)) = heading.split_once(':') {
        let code = code.trim();
        let plain = code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        if plain && code.starts_with(|c: char| c.is_ascii_uppercase()) {
            return code.to_string();
        }
    }
    let letters: Vec<char> =
        heading.chars().filter(char::is_ascii_alphabetic).map(|c| c.to_ascii_uppercase()).collect();
    (2..=letters.len())
        .map(|n| letters[..n].iter().collect::<String>())
        .find(|prefix| !used.contains(prefix))
        .unwrap_or_else(|| FALLBACK_PREFIX.to_string())
}

/// HLI-FR-RIKY, HLI-FR-OGPB: the next free ID of `capability`. `cited` holds
/// each ID that the plan and the specifications cite, so the ID of a removed
/// feature is not used again. Pure.
pub fn next_id(index: &HldIndex, cited: &[String], capability: Option<&str>) -> String {
    let own = index.features().filter(|f| f.capability.as_deref() == capability);
    let prefix = common_prefix(own.map(|f| f.id.as_str())).unwrap_or_else(|| {
        let mut of: HashMap<&str, HashSet<String>> = HashMap::new();
        for f in index.features() {
            if let Some((prefix, _)) = split_id(&f.id) {
                let name = f.capability.as_deref().unwrap_or_default();
                of.entry(name).or_default().insert(prefix.to_string());
            }
        }
        new_prefix(capability, &of.into_values().flatten().collect())
    });
    let ids = index
        .features()
        .map(|f| f.id.as_str())
        .chain(index.duplicates.iter().map(|d| d.id.as_str()))
        .chain(cited.iter().map(String::as_str));
    let highest =
        ids.filter_map(split_id).filter(|(p, _)| *p == prefix).map(|(_, n)| n).max().unwrap_or(0);
    format!("{prefix}-{}", highest + 1)
}

/// HLI-FR-RIKY: each HLD ID that the plan and the specifications cite. A plan
/// that cannot be read refuses the operation, because an ID that it cites
/// could be given again.
fn cited_ids<R: Runtime>(
    app: &AppHandle<R>,
    root: &crate::fs::RootFs,
) -> Result<Vec<String>, FactoryError> {
    let plan = super::ops::read_plan(app)?;
    let mut ids: Vec<String> = plan
        .map(|(document, _)| document.items.into_iter().filter_map(|i| i.hld).flatten().collect())
        .unwrap_or_default();
    ids.extend(list_specification_links(app, root).into_iter().filter_map(|s| s.hld).flatten());
    Ok(ids)
}

/// HLI-FR-EFVS, HLI-FR-SHXJ: `assign_hld_feature_id(path, line, title)` on the
/// calling thread. `line` is 1-based.
pub fn assign_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    path: &str,
    line: usize,
    title: &str,
) -> Result<AssignedId, FactoryError> {
    let started = Instant::now();
    let run = || {
        // HLI-FR-FSMX: the main branch write check, before the file is written.
        crate::git::write_guard::commands::require_project_branch_write(
            app,
            "assign_hld_feature_id",
        )
        .map_err(|reason| FactoryError::passed_on(&reason))?;
        let root = project_root(app)?;
        // Two calls at the same time never give one ID twice, and an accepted
        // hunk of the same file is not lost.
        let ids = lock_for(&format!("hld_ids:{}", root.path().display()));
        let _ids = ids.lock().unwrap_or_else(|p| p.into_inner());
        let _file = crate::prompt_proposals::artifact_lock(path);
        let record = read_record(&root)?;
        if !hld_paths(&root, &record).iter().any(|p| p == path) || !root.is_file(path) {
            return Err(FactoryError::new(ERR_UNKNOWN_HLD_FILE, "This file is no HLD file."));
        }
        let changed =
            || FactoryError::new(ERR_HLD_CHANGED, "The HLD changed since you read it. Try again.");
        let text = root.read_text(path).map_err(|_| changed())?;
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        let at = line.checked_sub(1).filter(|at| *at < lines.len()).ok_or_else(changed)?;
        let found = capability_at(&text, line)
            .and_then(|capability| Some((capability, titled_line(&lines[at])?)));
        let Some((capability, titled)) = found else {
            return Err(FactoryError::new(
                ERR_NOT_A_FEATURE_LINE,
                "Only a heading or a list item that starts with bold text can be a feature.",
            ));
        };
        if titled.title != title.trim() {
            return Err(changed());
        }
        if let Some(id) = titled.id {
            return Ok((id, false));
        }
        let (index, _) = read_index(&root, &record);
        let id = next_id(&index, &cited_ids(app, &root)?, capability.as_deref());
        lines[at] = with_marker(&lines[at], titled.marker_at, &id);
        root.write_text_atomic(path, &lines.join("\n")).map_err(|_| {
            FactoryError::new(ERR_HLD_NOT_WRITTEN, "The HLD file could not be written.")
        })?;
        Ok((id, true))
    };
    match run() {
        Ok((id, written)) => {
            log_info(
                app,
                buffer,
                &[Domain::Backend],
                "hld feature id assigned",
                crate::log_fields! {
                    "id" => &id,
                    "written" => written,
                    "ms" => started.elapsed().as_millis() as u64,
                },
            );
            Ok(AssignedId { id })
        }
        Err(error) => {
            log_warn(
                app,
                buffer,
                &[Domain::Backend],
                "hld index operation refused",
                crate::log_fields! {
                    "operation" => "assign_hld_feature_id",
                    "code" => &error.code,
                    "ms" => started.elapsed().as_millis() as u64,
                },
            );
            Err(error)
        }
    }
}
