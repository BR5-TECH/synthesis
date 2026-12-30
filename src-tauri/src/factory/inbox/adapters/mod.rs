//! DIB-FR-YAIQ, DIB-FR-BWMG: the inbound adapters of the decision inbox.
//! Each adapter reads one source and returns the items of the kinds it owns.
//! An adapter stores nothing, writes nothing, and performs no decision. It
//! gives no item its group, its place in the order, or its id: the core
//! (`super::assemble`) does that.

use std::collections::HashMap;

use super::model::{
    ConflictEntry, DriftEntry, GoEntry, InboxInputs, InboxKind, ProposalRef, Recommendation,
    RecommendedAnswer, Rejected, Rejection, RequestEntry, WaitingConflicts, WaitingDrift,
};
use crate::factory::intake::model::WaitingRequest;
use crate::factory::merge_rule::model::MergeState;

mod conflicts;
mod cost_gate;
mod drift;
mod focus_proposals;
mod go;
mod hld;
mod intake;
mod queue_proposals;
mod run_entries;
mod runs;

pub use run_entries::{run_ids_of, unread_warnings, RunEntries};
pub use runs::live_question_of;

/// DIB-FR-YAIQ: the names of the adapters.
pub const RUN_QUESTIONS: &str = "run_questions";
pub const FAILED_RUNS: &str = "failed_runs";
pub const COST_GATE: &str = "cost_gate";
pub const INTAKE: &str = "intake";
pub const APPROVALS: &str = "approvals";
pub const HLD: &str = "hld";
pub const QUEUE_PROPOSALS: &str = "queue_proposals";
pub const FOCUS_PROPOSALS: &str = "focus_proposals";
pub const MERGES: &str = "merges";
pub const FOLLOW_UPS: &str = "follow_ups";
pub const CONFLICTS: &str = "conflicts";
pub const DRIFT: &str = "drift";

/// DIB-FR-VRDP: an open tool-form escalation of a `working` or `reviewing`
/// run (per GXD-FR-QPXW).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveQuestion {
    /// RFC 3339 UTC while the call waits for the author, else `None`.
    pub live_until: Option<String>,
}

/// What the adapters read: the facts of the snapshot, the open tool-form
/// escalations by run id, the notes and follow-ups of the run records by run id,
/// and the requests from outside whose questions wait.
pub struct AdapterInputs<'a> {
    pub base: &'a InboxInputs<'a>,
    pub live_questions: &'a HashMap<String, LiveQuestion>,
    pub run_entries: &'a HashMap<String, RunEntries>,
    pub waiting_requests: &'a [WaitingRequest],
    pub conflicts: Option<&'a WaitingConflicts>,
    pub drift: &'a [WaitingDrift],
}

/// DIB-FR-YAIQ: one inbound adapter.
pub struct Adapter {
    pub name: &'static str,
    /// DIB-FR-BWMG: the kinds the adapter owns. The core keeps no item of
    /// another kind from it.
    pub kinds: &'static [InboxKind],
    pub items: fn(&AdapterInputs<'_>) -> Vec<InboundItem>,
}

/// DIB-FR-YAIQ: the registry. A new source of decisions adds one entry.
pub const ADAPTERS: [Adapter; 12] = [
    Adapter { name: RUN_QUESTIONS, kinds: &[InboxKind::RunQuestion], items: runs::run_questions },
    Adapter { name: FAILED_RUNS, kinds: &[InboxKind::FailedRun], items: runs::failed_runs },
    Adapter { name: COST_GATE, kinds: &[InboxKind::CostGate], items: cost_gate::items },
    Adapter { name: INTAKE, kinds: &[InboxKind::RequestQuestion], items: intake::items },
    Adapter { name: APPROVALS, kinds: &[InboxKind::Go], items: go::items },
    Adapter { name: HLD, kinds: &[InboxKind::HldHunk], items: hld::items },
    Adapter {
        name: QUEUE_PROPOSALS,
        kinds: &[InboxKind::QueueProposal],
        items: queue_proposals::items,
    },
    Adapter {
        name: FOCUS_PROPOSALS,
        kinds: &[InboxKind::FocusProposal],
        items: focus_proposals::items,
    },
    Adapter { name: MERGES, kinds: &[InboxKind::Merge], items: runs::merges },
    Adapter { name: FOLLOW_UPS, kinds: &[InboxKind::FollowUp], items: run_entries::follow_ups },
    Adapter { name: CONFLICTS, kinds: &[InboxKind::Conflict], items: conflicts::items },
    Adapter { name: DRIFT, kinds: &[InboxKind::Drift], items: drift::items },
];

/// What an adapter returns for one item: every field of an `InboxItem`
/// except the group and the id, which the core gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboundItem {
    pub kind: InboxKind,
    /// DIB-FR-SHUT: the source of the item. The core joins it to the kind to
    /// make the id. `None` for a kind that has one item at most.
    pub source: Option<String>,
    pub title: String,
    pub item_id: Option<String>,
    pub item_ids: Vec<String>,
    pub feature_ids: Vec<String>,
    pub run_id: Option<String>,
    pub proposal_ref: Option<ProposalRef>,
    pub from: Option<String>,
    pub request: Option<RequestEntry>,
    pub conflict: Option<ConflictEntry>,
    pub drift: Option<DriftEntry>,
    pub asked_by: Option<String>,
    pub waiting_count: usize,
    pub live_until: Option<String>,
    pub since: String,
    pub review_verdict: Option<String>,
    pub review_count: Option<u32>,
    pub proof_attached: Option<bool>,
    pub pull_request_state: Option<crate::graduation::PullRequestState>,
    pub go: Option<GoEntry>,
    pub merge: Option<MergeState>,
    pub recommendation: Option<Recommendation>,
    pub reject: Option<Rejection>,
}

impl InboundItem {
    pub fn new(kind: InboxKind, source: Option<String>, title: String, since: String) -> Self {
        InboundItem {
            kind,
            source,
            title,
            item_id: None,
            item_ids: Vec::new(),
            feature_ids: Vec::new(),
            run_id: None,
            proposal_ref: None,
            from: None,
            request: None,
            conflict: None,
            drift: None,
            asked_by: None,
            waiting_count: 0,
            live_until: None,
            since,
            review_verdict: None,
            review_count: None,
            proof_attached: None,
            pull_request_state: None,
            go: None,
            merge: None,
            recommendation: None,
            reject: None,
        }
    }
}

/// DIB-FR-ZAAZ: the longest reason of a recommendation, in characters.
const REASON_CHARS: usize = 200;

/// DIB-FR-ZAAZ: `text` as one line of a reason.
fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= REASON_CHARS {
        return line;
    }
    format!("{}…", line.chars().take(REASON_CHARS - 1).collect::<String>())
}

/// DIB-FR-ZAAZ: `answer`, with its reason in one line. `about` is what the
/// decision changes, where the reason does not say it.
fn recommend(answer: RecommendedAnswer, reason: &str, about: &str) -> Option<Recommendation> {
    let reason = one_line(reason);
    let reason = if reason.is_empty() { "An agent proposes it.".to_string() } else { reason };
    let basis = crate::fs::sha256_bytes(format!("{reason}\n{about}").as_bytes());
    Some(Recommendation { answer, reason, basis })
}

/// DIB-FR-ZAAZ: `accept`, because an agent proposes the item.
fn accept(reason: &str, about: &str) -> Option<Recommendation> {
    recommend(RecommendedAnswer::Accept, reason, about)
}

/// DIB-FR-XORQ: a rejection that does `of`. `about` is what the author decides on.
fn reject(of: Rejected, about: &str) -> Option<Rejection> {
    let (archives, shelves) = match &of {
        Rejected::Work { archive, shelve } => (archive.len(), shelve.len()),
        Rejected::Proposal | Rejected::Rows(_) => (0, 0),
    };
    let basis = crate::fs::sha256_bytes(format!("{of:?}\n{about}").as_bytes());
    Some(Rejection { archives, shelves, basis, of })
}

/// The name of a plan item, or an empty text.
fn name_of(doc: &crate::flow_validation::model::FlowDocument, id: &str) -> String {
    doc.items.iter().find(|i| i.id == id).map(|i| i.name.clone()).unwrap_or_default()
}
