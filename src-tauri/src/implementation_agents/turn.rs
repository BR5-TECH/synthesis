//! What the application hands an implementation agent for one turn
//! (`IMA-implementation-agents.md` IMA-FR-PJWI).

use std::path::PathBuf;
use std::sync::Arc;

use super::exchange_turn::ExchangeScope;
use super::protocol::AgentTaskRequest;
use super::{
    AgentActivitySink, CancellationToken, DurableOutputSink, PermissionDesk, SteeringInbox,
};
use crate::tools::author_tools::AuthorDesk;
use crate::tools::milestone_tool::MilestoneState;
use crate::tools::pull_request_tools::PullRequestDesk;

/// EAC-FR-IRRD: the closed set of turn kinds a caller may name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TurnKind {
    /// A turn that does the work the prompt asks for (EAC-FR-IRRD).
    #[default]
    Work,
    /// A turn that judges what a work turn wrote.
    Review,
    /// A semantic-rebase turn, which serves a stream update. The one kind
    /// EAC-FR-41 masks.
    SemanticRebase,
    /// The turn of a merge run that reconciles the merge. It resolves the
    /// author's `work` selections and is not masked.
    MergeWork,
    /// The turn of a merge run that judges the reconciled merge. It resolves the
    /// author's `review` selections and is not masked.
    MergeReview,
    /// EAC-FR-IRRD / AIC-FR-TGJV: a turn that writes pull request text, such as
    /// the one turn of a PR summary run. It resolves the author's
    /// `pr_maintenance` selections and is not masked.
    PrMaintenance,
    /// GXD-FR-KOEX: the proof turn of `POD-proof-of-delivery.md`. It resolves
    /// the author's `work` selections and is not masked.
    Proof,
    /// EAC-FR-IRRD / GRL-FR-VCTL: a turn of a drift run. It resolves the
    /// author's `drift_check` selections and is not masked.
    DriftCheck,
}

impl TurnKind {
    /// EAC-FR-HRTK: whether a CLI launch of this kind of turn attaches the
    /// served milestone tools.
    pub fn announces_milestones(self) -> bool {
        matches!(self, Self::Work | Self::Review | Self::MergeWork | Self::MergeReview)
    }

    /// The identifier `../core/AIC-agentic-integrations.md` holds an effort
    /// against, and the one a log record names.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Review => "review",
            Self::SemanticRebase => "semantic_rebase",
            Self::MergeWork => "merge_work",
            Self::MergeReview => "merge_review",
            Self::PrMaintenance => "pr_maintenance",
            Self::Proof => "proof",
            Self::DriftCheck => "drift_check",
        }
    }
}

/// One turn of an implementation agent. It names no vendor, model, effort,
/// image, credential, container, or machine.
pub struct AgentTurn {
    pub kind: TurnKind,
    pub task: AgentTaskRequest,
    /// EAC-FR-25: held by the caller.
    pub cancellation: CancellationToken,
    pub workspace: TurnWorkspace,
    pub author: AuthorChannel,
    pub observers: TurnObservers,
}

/// Where the agent works, and what the application knows of that place.
#[derive(Default)]
pub struct TurnWorkspace {
    /// An existing directory. After an answered work turn it holds the changes
    /// of the agent (IMA-FR-VLRO).
    pub directory: PathBuf,
    /// GXD-FR-SHNW: the queue of the run, or `None` for a turn of no run. An
    /// adapter with a local place can share that place in the queue.
    pub queue_key: Option<String>,
    /// GBX-FR-MRUE: the exchange branch of the run, for an adapter that moves
    /// the code through one.
    pub exchange: Option<ExchangeScope>,
    /// EAC-FR-40: a directory that the agent reads and does not write.
    pub read_only_bundle: Option<PathBuf>,
}

/// How the agent and the author reach each other during the turn.
#[derive(Default)]
pub struct AuthorChannel {
    /// RST: the author's messages to the live turn.
    pub steering: Option<Arc<dyn SteeringInbox>>,
    /// GXD-FR-PQRM: where a permission request waits for the author.
    pub permissions: Option<Arc<dyn PermissionDesk>>,
    /// GXD-FR-NCCQ.
    pub author_desk: Option<Arc<dyn AuthorDesk>>,
    /// GXD-FR-XHRB.
    pub pull_request_desk: Option<PullRequestDesk>,
    /// GXD-FR-XEFV: the milestones that the turn starts from.
    pub milestone_seed: Option<MilestoneState>,
    /// GXD-FR-HAQW: the IDs that a milestone item may name.
    pub addressable_ids: Vec<String>,
}

/// Who watches the turn, and who must keep it. A sink receives and cannot
/// supply.
#[derive(Default)]
pub struct TurnObservers {
    pub activity: Option<Arc<dyn AgentActivitySink>>,
    pub durable_output: Option<Arc<dyn DurableOutputSink>>,
}

/// EAC-FR-40: where the agent sees the read-only bundle of its turn.
pub const SEMANTIC_REBASE_TARGET: &str = "/rebase";
/// EAC-FR-08: the ceiling on any one file within the bundle, checked before any
/// container exists.
///
/// The bundle **whole** carries no ceiling, and a mount is never refused for
/// its total size: it is the caller's own generated material rather than a
/// payload anybody composed, its file count is the size of a change set, and
/// the agent reads it one file at a time out of three path-keyed mirrors (per
/// `../core/GRB-graduation-rebase.md` GRB-FR-YPEX). What this executor guards is
/// what one read can cost, and that is this limit.
pub const SEMANTIC_REBASE_FILE_LIMIT: u64 = 1024 * 1024;
