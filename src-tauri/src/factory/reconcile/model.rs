//! The shapes of Reconcile (`RCN-reconcile.md` contract surface) and the pure
//! rules over them: the deterministic findings (RCN-FR-UJVB, RCN-FR-MUTP), the
//! count of the items in sync (RCN-FR-OKWL), and the order of the list (RCN-FR-GKGH).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::factory::run_facts::AnswerFact;

/// RCN contract surface: the kind of a finding. The order of the variants is
/// the order of the list (RCN-FR-GKGH).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    HldHunk,
    OffHld,
    ChangedSincePlanned,
    /// Only a state file of an older version holds it. It is never open.
    InSync,
}

impl FindingKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HldHunk => "hld_hunk",
            Self::OffHld => "off_hld",
            Self::ChangedSincePlanned => "changed_since_planned",
            Self::InSync => "in_sync",
        }
    }
}

/// RCN contract surface: the proposal of an `hld_hunk` finding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalRef {
    pub proposal_id: String,
    pub path: String,
}

/// RCN contract surface: the evidence of a finding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub commits: Vec<String>,
    pub run_id: Option<String>,
    pub has_proof: bool,
    pub answers: Vec<AnswerFact>,
}

/// RCN contract surface `Finding`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    pub kind: FindingKind,
    pub feature_id: Option<String>,
    pub item_ids: Vec<String>,
    pub evidence: Evidence,
    pub proposal_ref: Option<ProposalRef>,
    pub merged_at: String,
}

/// RCN contract surface: the answer of `"list reconcile findings"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Findings {
    pub findings: Vec<Finding>,
    /// RCN-FR-OKWL: the count of the items in sync of the last pass.
    pub in_sync: usize,
}

/// RCN contract surface: the answer of `"start reconcile"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileStart {
    pub started: bool,
}

/// RCN-FR-YMXX: the payload of `"reconcile findings changed"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindingsChanged {
    pub open: usize,
    pub running: bool,
}

/// RCN-FR-FUYK: a finding as the Factory state keeps it. The answers of the
/// decision ledger are read from the run when the list is read, so the state
/// holds no question and no answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredFinding {
    pub id: String,
    pub kind: FindingKind,
    #[serde(default)]
    pub feature_id: Option<String>,
    pub item_ids: Vec<String>,
    #[serde(default)]
    pub commits: Vec<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub has_proof: bool,
    #[serde(default)]
    pub proposal_ref: Option<ProposalRef>,
    pub merged_at: String,
    /// RCN-FR-OMRR: a dismissed finding is closed.
    #[serde(default)]
    pub closed: bool,
}

/// RCN-FR-EBQW: a merge that waits for a reconcile pass.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingMerge {
    pub item_id: String,
    pub merged_at: String,
}

/// RCN-FR-EEIF: the pass that runs, with the merges that it covers and the
/// reconcile turn that it started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningPass {
    pub item_ids: Vec<String>,
    #[serde(default)]
    pub turn_id: Option<String>,
    pub started_at: String,
}

/// RCN-FR-FUYK: the Reconcile part of the Factory state of one project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub pending: Vec<PendingMerge>,
    #[serde(default)]
    pub pass: Option<RunningPass>,
    #[serde(default)]
    pub findings: Vec<StoredFinding>,
    /// RCN-FR-OKWL: the count of the items in sync of the last pass.
    #[serde(default)]
    pub in_sync: usize,
}

/// The facts of one merged item that the deterministic findings read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergedItem {
    pub item_id: String,
    /// The HLD parts that the item links, by name.
    pub cites: Vec<String>,
    /// RCN-FR-MUTP: the linked parts whose text changed after the approval.
    pub changed: Vec<String>,
    pub commits: Vec<String>,
    pub run_id: Option<String>,
    pub has_proof: bool,
    pub merged_at: String,
}

/// A new finding id.
pub fn new_finding_id() -> String {
    format!("rf{:x}", crate::stamp::unique_nanos())
}

fn finding(kind: FindingKind, item: &MergedItem) -> StoredFinding {
    StoredFinding {
        id: new_finding_id(),
        kind,
        feature_id: None,
        item_ids: vec![item.item_id.clone()],
        commits: item.commits.clone(),
        run_id: item.run_id.clone(),
        has_proof: item.has_proof,
        proposal_ref: None,
        merged_at: item.merged_at.clone(),
        closed: false,
    }
}

/// RCN-FR-UJVB, RCN-FR-MUTP: the deterministic findings of the merged items.
/// An item that links no HLD part gets one `off_hld` finding. Each changed
/// feature gets one `changed_since_planned` finding with the items that cite
/// it. Pure, apart from the new ids.
pub fn deterministic_findings(items: &[MergedItem]) -> Vec<StoredFinding> {
    let mut out: Vec<StoredFinding> = items
        .iter()
        .filter(|i| i.cites.is_empty())
        .map(|i| finding(FindingKind::OffHld, i))
        .collect();
    let mut by_feature: BTreeMap<&str, Vec<&MergedItem>> = BTreeMap::new();
    for item in items {
        for feature in &item.changed {
            by_feature.entry(feature).or_default().push(item);
        }
    }
    for (feature, merged) in by_feature {
        let latest = merged.iter().max_by(|a, b| a.merged_at.cmp(&b.merged_at)).copied();
        let Some(latest) = latest else { continue };
        out.push(StoredFinding {
            feature_id: Some(feature.to_string()),
            item_ids: merged.iter().map(|i| i.item_id.clone()).collect(),
            ..finding(FindingKind::ChangedSincePlanned, latest)
        });
    }
    out
}

/// Whether two findings say the same thing, so a pass that covers a merge
/// again adds no second finding.
pub fn same_finding(a: &StoredFinding, b: &StoredFinding) -> bool {
    a.kind == b.kind && a.feature_id == b.feature_id && a.item_ids == b.item_ids
}

/// RCN-FR-OKWL: the count of the items of the pass that are in sync: each item
/// with no open `off_hld` finding and no `hld_hunk` finding that rests on it.
pub fn in_sync_count(items: &[MergedItem], findings: &[StoredFinding]) -> usize {
    items
        .iter()
        .filter(|i| {
            !findings.iter().any(|f| {
                !f.closed
                    && matches!(f.kind, FindingKind::OffHld | FindingKind::HldHunk)
                    && f.item_ids.contains(&i.item_id)
            })
        })
        .count()
}

/// RCN-FR-GKGH: the order of the list: by kind, then by the time of the merge,
/// newest first. The id breaks a tie.
pub fn sort_findings(findings: &mut [Finding]) {
    findings.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| b.merged_at.cmp(&a.merged_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}
