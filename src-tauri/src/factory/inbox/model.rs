//! The decision inbox (`DIB-decision-inbox.md`): the shape of an inbox item,
//! the facts the list is derived from, and the pure derivation of the list
//! (DIB-FR-RPGJ). The list stores nothing and writes nothing.

use std::collections::HashMap;

use serde::Serialize;

use crate::factory::orchestrator::model::{FactoryItem, FactoryPause, QueueProposal};
use crate::factory::orchestrator::status::RunFact;
use crate::factory::orchestrator::store::{StateFile, UnpublishedChangeRequest};
use crate::factory::spend::model::SpendScope;
use crate::flow_validation::model::FlowDocument;

use super::adapters::AdapterInputs;
use super::assemble::{assemble, Reads};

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
    FollowUp,
    Merge,
    HldGaps,
    ChangeSet,
    AgentNote,
}

impl InboxKind {
    /// Each kind, in the order of DIB-FR-WQQN.
    pub const ALL: [InboxKind; 13] = [
        Self::RunQuestion,
        Self::FailedRun,
        Self::CostGate,
        Self::Feature,
        Self::ChangeRequest,
        Self::BatchStart,
        Self::HldHunk,
        Self::QueueProposal,
        Self::FollowUp,
        Self::Merge,
        Self::HldGaps,
        Self::ChangeSet,
        Self::AgentNote,
    ];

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
            Self::FollowUp => "follow_up",
            Self::Merge => "merge",
            Self::HldGaps => "hld_gaps",
            Self::ChangeSet => "change_set",
            Self::AgentNote => "agent_note",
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
            | Self::QueueProposal
            | Self::FollowUp => InboxGroup::Approvals,
            Self::Merge => InboxGroup::Merges,
            Self::HldGaps | Self::ChangeSet | Self::AgentNote => InboxGroup::Reminders,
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
    /// DIB-FR-VRDP: RFC 3339 UTC while the agent of a run question waits for
    /// the answer, else `null`.
    pub live_until: Option<String>,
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
    /// The count of the specifications with no HLD line (HLI-FR-SQWE).
    pub off_hld_specifications: usize,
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
    /// DIB-FR-VBRZ: the unpublished change requests (FOR-FR-OBVS).
    pub unpublished: &'a [UnpublishedChangeRequest],
    /// The instant of the call, for an item that has no instant of its own.
    pub now: &'a str,
}

/// DIB-FR-RPGJ, DIB-FR-YAIQ, DIB-FR-WQQN, DIB-FR-SHUT: the inbox, in list
/// order: the union of the items of the inbound adapters. Each source reads,
/// no run holds an open tool-form escalation, and no run record holds a note
/// or a follow-up.
pub fn derive(inputs: &InboxInputs<'_>) -> Vec<InboxItem> {
    let live = HashMap::new();
    let entries = HashMap::new();
    let sources = AdapterInputs { base: inputs, live_questions: &live, run_entries: &entries };
    assemble(&sources, &Reads::default()).items
}
