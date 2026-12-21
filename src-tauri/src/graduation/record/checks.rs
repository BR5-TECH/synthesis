//! What a run keeps of the checks of its turns
//! (`../ai/GRL-graduation-loop.md` GRL-FR-ICGH, GRL-FR-DWRG, GRL-FR-ZTQI;
//! `GXD-graduation-execution.md` GXD-FR-KUHG).

use std::collections::BTreeMap;

use super::*;

/// GRL-FR-ICGH: on which Git tree each check last ran.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckTrees {
    /// The tree that stands for every check with no tree of its own, after an
    /// answer that named none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unnamed: Option<String>,
    #[serde(default)]
    pub named: BTreeMap<String, String>,
}

/// GRL-FR-ZTQI: the names of the checks one accepted answer reported.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckNames {
    pub ran: Vec<String>,
    pub carried: Vec<String>,
}

/// GRL-FR-DWRG: the paths that changed since a check ran.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedSinceCheck {
    pub changed_paths: Vec<String>,
    /// How many more there are than `changed_paths` names.
    pub changed_paths_omitted: u32,
}

/// GRL-FR-DWRG: the checks of one tree, and what changed since. No name stands
/// for every check that no other entry names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarlierChecks {
    pub checks: Vec<String>,
    #[serde(flatten)]
    pub changed: ChangedSinceCheck,
}

/// GRL-FR-ZTQI: one check that an answer took from an earlier turn.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriedCheck {
    pub name: String,
    #[serde(flatten)]
    pub changed: ChangedSinceCheck,
}

/// GRL-FR-ZTQI: what a review is told about the checks of the answer it judges.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedChecks {
    pub ran: Vec<String>,
    pub carried: Vec<CarriedCheck>,
}
