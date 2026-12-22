//! The decision inbox (`DIB-decision-inbox.md`): the shape of an inbox item,
//! and the pure derivation of the list from its sources (DIB-FR-RPGJ). The
//! list stores nothing and writes nothing.

use std::collections::HashMap;

use serde::Serialize;

use crate::factory::orchestrator::model::{
    ApprovalState, FactoryItem, FactoryItemKind, FactoryPause, ItemStatus, PauseReason,
    QueueProposal,
};
use crate::factory::orchestrator::status::{latest_run, RunFact};
use crate::factory::orchestrator::store::StateFile;
use crate::factory::spend::model::SpendScope;
use crate::flow_validation::model::{FlowDocument, Hierarchy, Kind};
use crate::project_settings::factory_settings::AutonomyLevel;

/// DIB contract surface: the kind of an inbox item, in the order of
/// DIB-FR-WQQN.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxKind {
    RunQuestion,
    FailedRun,
    CostGate,
    Feature,
    ChangeRequest,
    BatchStart,
    HldHunk,
    QueueProposal,
    Merge,
    HldGaps,
}

impl InboxKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RunQuestion => "run_question",
            Self::FailedRun => "failed_run",
            Self::CostGate => "cost_gate",
            Self::Feature => "feature",
            Self::ChangeRequest => "change_request",
            Self::BatchStart => "batch_start",
            Self::HldHunk => "hld_hunk",
            Self::QueueProposal => "queue_proposal",
            Self::Merge => "merge",
            Self::HldGaps => "hld_gaps",
        }
    }

    /// DIB-FR-JBAS: the group of the kind.
    pub fn group(self) -> InboxGroup {
        match self {
            Self::RunQuestion | Self::FailedRun | Self::CostGate => InboxGroup::BlocksWork,
            Self::Feature
            | Self::ChangeRequest
            | Self::BatchStart
            | Self::HldHunk
            | Self::QueueProposal => InboxGroup::Approvals,
            Self::Merge => InboxGroup::Merges,
            Self::HldGaps => InboxGroup::Reminders,
        }
    }
}

/// DIB-FR-JBAS: the groups, in list order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxGroup {
    BlocksWork,
    Approvals,
    Merges,
    Reminders,
}

/// DIB contract surface: the source of a proposal item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProposalRef {
    pub kind: &'static str,
    pub id: String,
}

/// DIB contract surface `InboxItem`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxItem {
    pub id: String,
    pub kind: InboxKind,
    pub group: InboxGroup,
    pub title: String,
    pub item_id: Option<String>,
    pub item_ids: Vec<String>,
    pub feature_ids: Vec<String>,
    pub run_id: Option<String>,
    pub proposal_ref: Option<ProposalRef>,
    pub asked_by: Option<String>,
    pub waiting_count: usize,
    pub since: String,
    /// DIB-FR-OVFP: on a merge item alone, the verdict of the last review.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_verdict: Option<String>,
    /// DIB-FR-OVFP: on a merge item alone, the count of review verdicts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_count: Option<u32>,
    /// DIB-FR-OVFP / POD-FR-IRCO: on a merge item alone, whether the proof of
    /// delivery is saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof_attached: Option<bool>,
}

impl InboxItem {
    fn new(kind: InboxKind, id: String, title: String, since: String) -> Self {
        InboxItem {
            id,
            kind,
            group: kind.group(),
            title,
            item_id: None,
            item_ids: Vec::new(),
            feature_ids: Vec::new(),
            run_id: None,
            proposal_ref: None,
            asked_by: None,
            waiting_count: 0,
            since,
            review_verdict: None,
            review_count: None,
            proof_attached: None,
        }
    }
}

/// DIB-FR-OSKZ: a plan proposal of `MPR-map-plan-proposals.md` that holds a
/// waiting row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanProposalFact {
    pub id: String,
    pub created_at: String,
}

/// DIB-FR-EIXK: a proposal to an HLD file that holds hunks that wait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HunkFact {
    pub proposal_id: String,
    pub path: String,
    pub waiting: u32,
    pub created_at: String,
}

/// DIB-FR-VTNS: the counts of the gap analysis, with the features it names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GapFact {
    pub unplanned: Vec<String>,
    pub changed: Vec<String>,
}

/// Everything the list is derived from.
pub struct InboxInputs<'a> {
    pub document: &'a FlowDocument,
    pub items: &'a [FactoryItem],
    pub store: &'a StateFile,
    pub runs: &'a HashMap<String, RunFact>,
    pub pause: Option<&'a FactoryPause>,
    pub reached: &'a [SpendScope],
    pub plan_proposals: &'a [PlanProposalFact],
    pub hunks: &'a [HunkFact],
    pub gaps: &'a GapFact,
    pub queue_proposals: &'a [QueueProposal],
    /// The instant of the call, for an item that has no instant of its own.
    pub now: &'a str,
}

fn name_of(doc: &FlowDocument, id: &str) -> String {
    doc.items.iter().find(|i| i.id == id).map(|i| i.name.clone()).unwrap_or_default()
}

/// The nearest ancestor of `kind`, or `None`.
fn ancestor_of(hierarchy: &Hierarchy<'_>, id: &str, kind: Kind) -> Option<String> {
    hierarchy
        .ancestors(id)
        .into_iter()
        .find(|a| hierarchy.kind(a) == Some(kind))
        .map(str::to_string)
}

/// The HLD features that the items cite, with no repeat.
fn features_of(items: &[&FactoryItem]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        for f in &item.hld {
            if !out.contains(f) {
                out.push(f.clone());
            }
        }
    }
    out
}

/// One item per group key (a milestone or a feature, or none), in the order
/// the keys first appear.
fn grouped<'a>(
    items: impl Iterator<Item = &'a FactoryItem>,
    key: impl Fn(&FactoryItem) -> Option<String>,
) -> Vec<(Option<String>, Vec<&'a FactoryItem>)> {
    let mut out: Vec<(Option<String>, Vec<&FactoryItem>)> = Vec::new();
    for item in items {
        let k = key(item);
        match out.iter_mut().find(|(x, _)| *x == k) {
            Some((_, list)) => list.push(item),
            None => out.push((k, vec![item])),
        }
    }
    out
}

/// DIB-FR-FSBB: the earliest approval instant of the items, or the instant of
/// the call where no item has one.
fn since_of(store: &StateFile, items: &[&FactoryItem], now: &str) -> String {
    items
        .iter()
        .filter_map(|i| store.approval(&i.item_id).map(|a| a.at.clone()))
        .min()
        .unwrap_or_else(|| now.to_string())
}

fn group_item(
    kind: InboxKind,
    doc: &FlowDocument,
    key: Option<String>,
    members: &[&FactoryItem],
    since: String,
) -> InboxItem {
    let id = format!("{}:{}", kind.as_str(), key.as_deref().unwrap_or("-"));
    let title = key.as_deref().map(|k| name_of(doc, k)).unwrap_or_default();
    let mut item = InboxItem::new(kind, id, title, since);
    item.item_id = key;
    item.item_ids = members.iter().map(|i| i.item_id.clone()).collect();
    item.feature_ids = features_of(members);
    item
}

/// DIB-FR-VRDP, DIB-FR-IJDO, DIB-FR-OVFP: the items of the runs.
fn run_items(inputs: &InboxInputs<'_>, out: &mut Vec<InboxItem>) {
    for item in inputs.items {
        let kind = match item.status {
            ItemStatus::AwaitingAuthor => InboxKind::RunQuestion,
            ItemStatus::Failed => InboxKind::FailedRun,
            ItemStatus::AwaitingMerge => InboxKind::Merge,
            _ => continue,
        };
        let Some((run_id, run)) = latest_run(inputs.store, &item.item_id, inputs.runs) else {
            continue;
        };
        let since = match kind {
            InboxKind::RunQuestion => {
                run.asked_at.clone().unwrap_or_else(|| run.updated_at.clone())
            }
            _ => run.updated_at.clone(),
        };
        let mut entry = InboxItem::new(
            kind,
            format!("{}:{run_id}", kind.as_str()),
            name_of(inputs.document, &item.item_id),
            since,
        );
        entry.item_id = Some(item.item_id.clone());
        entry.item_ids = vec![item.item_id.clone()];
        entry.feature_ids = item.hld.clone();
        entry.run_id = Some(run_id);
        if kind == InboxKind::RunQuestion {
            entry.asked_by = run.asked_by.clone();
        }
        // DIB-FR-OVFP: a merge names the review verdict and the proof.
        if kind == InboxKind::Merge {
            entry.review_verdict = run.review_verdict.clone();
            entry.review_count = Some(run.review_count);
            entry.proof_attached = Some(run.proof_saved);
        }
        if kind == InboxKind::FailedRun {
            entry.waiting_count =
                inputs.items.iter().filter(|i| i.waits_on.contains(&item.item_id)).count();
        }
        out.push(entry);
    }
}

/// DIB-FR-RPGJ, DIB-FR-WQQN, DIB-FR-SHUT: the inbox, in list order.
pub fn derive(inputs: &InboxInputs<'_>) -> Vec<InboxItem> {
    let doc = inputs.document;
    let hierarchy = Hierarchy::new(&doc.items);
    let mut out: Vec<InboxItem> = Vec::new();
    run_items(inputs, &mut out);

    // DIB-FR-NVLC.
    if let Some(pause) = inputs.pause.filter(|p| p.reason == PauseReason::CostGate) {
        let mut entry = InboxItem::new(
            InboxKind::CostGate,
            "cost_gate".into(),
            String::new(),
            pause.at.clone(),
        );
        let names: Vec<String> = inputs
            .reached
            .iter()
            .map(|s| match s {
                SpendScope::Milestone { item_id } => name_of(doc, item_id),
                SpendScope::Release { name } => name.clone(),
                SpendScope::Project => String::new(),
            })
            .collect();
        entry.title = names.join(", ");
        entry.item_ids = inputs
            .reached
            .iter()
            .filter_map(|s| match s {
                SpendScope::Milestone { item_id } => Some(item_id.clone()),
                _ => None,
            })
            .collect();
        out.push(entry);
    }

    // DIB-FR-OSKZ: the plan proposals, then the features that wait for an
    // approval, by milestone. DIB-FR-FSBB: a plan proposal item has an empty
    // title.
    for p in inputs.plan_proposals {
        let mut entry = InboxItem::new(
            InboxKind::Feature,
            format!("feature:plan:{}", p.id),
            String::new(),
            p.created_at.clone(),
        );
        entry.proposal_ref = Some(ProposalRef { kind: "plan", id: p.id.clone() });
        out.push(entry);
    }
    // DIB-FR-HNCP: work that GitHub reports as done waits for no approval.
    let waiting_approval =
        |i: &&FactoryItem| i.approval != ApprovalState::Approved && !i.delivered_outside;
    let features =
        inputs.items.iter().filter(|i| i.kind == FactoryItemKind::Feature).filter(waiting_approval);
    for (key, members) in
        grouped(features, |i| ancestor_of(&hierarchy, &i.item_id, Kind::Milestone))
    {
        let since = since_of(inputs.store, &members, inputs.now);
        out.push(group_item(InboxKind::Feature, doc, key, &members, since));
    }

    // DIB-FR-UJNE: the change requests that wait for an approval, by feature.
    let requests = inputs
        .items
        .iter()
        // DIB-FR-UJNE: an ad-hoc item makes no change request item.
        .filter(|i| {
            !matches!(i.kind, FactoryItemKind::Feature | FactoryItemKind::Adhoc)
                && i.change_request.is_some()
        })
        .filter(waiting_approval);
    for (key, members) in grouped(requests, |i| ancestor_of(&hierarchy, &i.item_id, Kind::Feature))
    {
        let since = since_of(inputs.store, &members, inputs.now);
        out.push(group_item(InboxKind::ChangeRequest, doc, key, &members, since));
    }

    // DIB-FR-WLAM: the ready items that the author starts, by milestone.
    let ready = inputs.items.iter().filter(|i| {
        i.status == ItemStatus::Ready && i.level != AutonomyLevel::NextGate && !i.delivered_outside
    });
    for (key, members) in grouped(ready, |i| ancestor_of(&hierarchy, &i.item_id, Kind::Milestone)) {
        let since = since_of(inputs.store, &members, inputs.now);
        out.push(group_item(InboxKind::BatchStart, doc, key, &members, since));
    }

    // DIB-FR-EIXK, DIB-FR-FSBB: the title is the project-relative path of the
    // HLD file.
    for h in inputs.hunks.iter().filter(|h| h.waiting > 0) {
        let mut entry = InboxItem::new(
            InboxKind::HldHunk,
            format!("hld_hunk:{}", h.proposal_id),
            h.path.clone(),
            h.created_at.clone(),
        );
        entry.proposal_ref = Some(ProposalRef { kind: "prompt", id: h.proposal_id.clone() });
        entry.waiting_count = 0;
        out.push(entry);
    }

    // DIB-FR-HEOW.
    for q in inputs.queue_proposals {
        let mut entry = InboxItem::new(
            InboxKind::QueueProposal,
            format!("queue_proposal:{}", q.id),
            String::new(),
            q.at.clone(),
        );
        entry.asked_by = Some(q.agent_id.clone());
        entry.proposal_ref = Some(ProposalRef { kind: "queue", id: q.id.clone() });
        let mut ids: Vec<String> = Vec::new();
        for step in &q.change {
            for id in step.item_ids() {
                if !ids.iter().any(|x| x == id) {
                    ids.push(id.to_string());
                }
            }
        }
        // The title names the first item that the change moves.
        entry.title = ids.first().map(|id| name_of(doc, id)).unwrap_or_default();
        entry.item_ids = ids;
        out.push(entry);
    }

    // DIB-FR-VTNS: one reminder, while a gap stands.
    if !inputs.gaps.unplanned.is_empty() || !inputs.gaps.changed.is_empty() {
        let mut entry = InboxItem::new(
            InboxKind::HldGaps,
            "hld_gaps".into(),
            String::new(),
            inputs.now.to_string(),
        );
        entry.title = format!(
            "{} unplanned, {} changed since planned",
            inputs.gaps.unplanned.len(),
            inputs.gaps.changed.len()
        );
        entry.feature_ids =
            inputs.gaps.unplanned.iter().chain(inputs.gaps.changed.iter()).cloned().collect();
        out.push(entry);
    }

    // DIB-FR-WQQN: by group, then by kind, then the oldest first.
    out.sort_by(|a, b| (a.group, a.kind, &a.since, &a.id).cmp(&(b.group, b.kind, &b.since, &b.id)));
    out
}
