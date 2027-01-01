//! The HLD store of a project (`HLI-hld-index.md` HLI-FR-UNKB): the decisions
//! of the author, the last check of an agent, the text hash of each link, and
//! the last requirement number. It is one file of the storage root, so the team
//! shares it through the Synthesis branch. It holds no map of the links: a link
//! stands in its ticket alone.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::factory::error::ERR_HLD_NOT_WRITTEN;
use crate::factory::FactoryError;
use crate::fs::RootFs;

/// The store, relative to the storage root.
pub const STORE_PATH: &str = ".synthesis/hld/state.json";

/// HLI-FR-LWSD: what the author decided for a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartDecision {
    NoTicket,
    Gap,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    /// The name of the part (HLI-FR-QYDF).
    pub part: String,
    pub decision: PartDecision,
}

/// HLI-FR-PFNE: the kind of a finding of a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    NoTicket,
    Partial,
    Disagrees,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckFinding {
    pub kind: FindingKind,
    pub part: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
    pub text: String,
}

/// HLI-FR-PFNE, HLI-FR-RGZJ: the result of the last check, with the version of
/// each section that it covered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub at: String,
    /// Whether a check covered the whole HLD, so a new section is changed.
    #[serde(default)]
    pub whole: bool,
    /// The own hash of each covered section, by name.
    #[serde(default)]
    pub sections: BTreeMap<String, String>,
    #[serde(default)]
    pub findings: Vec<CheckFinding>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HldStore {
    #[serde(default)]
    pub decisions: Vec<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
    /// HLI-FR-AOLT: the text hash of each link, by [`link_key`].
    #[serde(default)]
    pub links: BTreeMap<String, String>,
    /// HLI-FR-CEQV: the last requirement number that was given.
    #[serde(default)]
    pub last_requirement: u64,
}

/// The key of the link of one item to one part.
pub fn link_key(item_id: &str, part: &str) -> String {
    format!("{item_id}|{part}")
}

impl HldStore {
    pub fn decision(&self, part: &str) -> Option<PartDecision> {
        self.decisions.iter().find(|d| d.part == part).map(|d| d.decision)
    }

    /// HLI-FR-LWSD: set or remove the decision for a part.
    pub fn decide(&mut self, part: &str, decision: Option<PartDecision>) {
        self.decisions.retain(|d| d.part != part);
        if let Some(decision) = decision {
            self.decisions.push(Decision { part: part.to_string(), decision });
            self.decisions.sort_by(|a, b| a.part.cmp(&b.part));
        }
    }
}

/// The store of `root`, the storage root. A missing file is an empty store. A
/// file that does not read is an error, so no write replaces it.
pub fn load(root: &RootFs) -> Result<HldStore, FactoryError> {
    if !root.is_file(STORE_PATH) {
        return Ok(HldStore::default());
    }
    let text = root
        .read_text(STORE_PATH)
        .map_err(|e| FactoryError::new(ERR_HLD_NOT_WRITTEN, e.to_string()))?;
    // A file with a conflict mark or a broken record must not be replaced by an
    // empty one, so it is an error.
    serde_json::from_str(&text).map_err(|e| FactoryError::new(ERR_HLD_NOT_WRITTEN, e.to_string()))
}

/// Change the store under one lock, and write it only where it changed.
pub fn update<T>(
    root: &RootFs,
    change: impl FnOnce(&mut HldStore) -> Result<T, FactoryError>,
) -> Result<(T, bool), FactoryError> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _held = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let before = load(root)?;
    let mut store = before.clone();
    let out = change(&mut store)?;
    if store == before {
        return Ok((out, false));
    }
    let failed = |e: String| FactoryError::new(ERR_HLD_NOT_WRITTEN, e);
    let text = serde_json::to_string_pretty(&store).map_err(|e| failed(e.to_string()))?;
    root.write_text_atomic(STORE_PATH, &format!("{text}\n")).map_err(|e| failed(e.to_string()))?;
    Ok((out, true))
}
