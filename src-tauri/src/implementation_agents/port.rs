//! The port through which the application runs a turn on an implementation
//! agent (`IMA-implementation-agents.md` IMA-FR-RQZD).

use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use super::{AgentTurn, CancellationToken, TurnFailure, TurnKind, TurnReport};

/// What one turn returns, boxed so that the port is object-safe.
pub type TurnFuture<'a> =
    Pin<Box<dyn Future<Output = Result<TurnReport, TurnFailure>> + Send + 'a>>;

/// What one tool check returns, boxed as [`TurnFuture`] is.
pub type ToolCheckFuture<'a> =
    Pin<Box<dyn Future<Output = Result<ToolCheckOutcome, TurnFailure>> + Send + 'a>>;

/// An agent that does one turn of a graduation run. It can be local or remote.
pub trait ImplementationAgent: Send + Sync {
    /// Who the agent is, as a run record stores it (GXD-FR-LTVQ).
    fn identity(&self) -> AgentIdentity;

    /// IMA-FR-LTAM: how a message of the author reaches the agent.
    fn steering(&self) -> SteeringWay;

    /// IMA-FR-WQCP: whether the agent can start `role`, from stored state
    /// alone. The refusal is a code of GSU.
    fn check_start(&self, role: AgentRole, step: StartStep) -> Result<(), String>;

    /// IMA-FR-JZOB, GBX-FR-MRUE: whether the agent reads the code from a pushed branch, and
    /// not from the directory of the turn. A file that Git ignores does not reach
    /// such an agent.
    fn reads_pushed_code(&self) -> bool {
        false
    }

    /// Runs one turn. After an answered turn of a work kind, the changes of
    /// the agent are in the directory of the turn (IMA-FR-VLRO).
    fn run_turn(&self, turn: AgentTurn) -> TurnFuture<'_>;

    /// IMA-FR-JYFX: runs one fixed tool check where the agent works. An agent
    /// with no environment of its own has nothing to check.
    fn check_tool(&self, check: ToolCheck) -> ToolCheckFuture<'_> {
        let _ = check;
        Box::pin(async { Ok(ToolCheckOutcome::NotApplicable) })
    }
}

/// Who an agent is. A run record keeps it as `liveTurn.backend` and as
/// `workBackend`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AgentIdentity {
    #[serde(rename = "cli")]
    Cli { vendor: String },
    #[serde(rename = "protocol", rename_all = "camelCase")]
    Protocol { backend_id: String, name: String, protocol: String, transport: String },
}

impl AgentIdentity {
    /// The CLI that the agent is, which names its sessions (DIB-FR-VRDP).
    pub fn cli_vendor(&self) -> Option<&str> {
        match self {
            Self::Cli { vendor } => Some(vendor),
            Self::Protocol { .. } => None,
        }
    }
}

/// GXD-FR-IOWL: how a message of the author reaches the agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteeringWay {
    /// As a new prompt, in each turn.
    Prompt,
    /// When the agent reads its messages, in a turn whose author tools reached
    /// it (RST-FR-PPUU).
    OnRead,
}

/// IMA-FR-HTJC: what a run binds an agent to: the selection key of a turn
/// kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentRole {
    Work,
    Review,
    SemanticRebase,
    PrMaintenance,
    DriftCheck,
}

impl AgentRole {
    /// The key that the selections of the author are held against
    /// (`AIC-agentic-integrations.md`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Review => "review",
            Self::SemanticRebase => "semantic_rebase",
            Self::PrMaintenance => "pr_maintenance",
            Self::DriftCheck => "drift_check",
        }
    }
}

impl TurnKind {
    /// EAC-FR-IRRD: the role whose agent runs this kind of turn. A merge kind
    /// has no selection of its own.
    pub fn role(self) -> AgentRole {
        match self {
            Self::Work | Self::MergeWork | Self::Proof => AgentRole::Work,
            Self::Review | Self::MergeReview => AgentRole::Review,
            Self::SemanticRebase => AgentRole::SemanticRebase,
            Self::PrMaintenance => AgentRole::PrMaintenance,
            Self::DriftCheck => AgentRole::DriftCheck,
        }
    }
}

/// IMA-FR-WQCP: the two steps of a start check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartStep {
    /// The settings of the agent.
    Configuration,
    /// What the agent needs on this machine.
    Machine,
}

/// EAC-FR-WYYZ: the tool checks. `openspec --version` is the one; a caller
/// cannot name a program or an argument of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolCommand {
    OpenSpecVersion,
}

#[derive(Clone, Debug)]
pub struct ToolCheck {
    pub command: ToolCommand,
    pub cancellation: CancellationToken,
}

/// What a tool check answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolCheckOutcome {
    Ran(ToolRun),
    /// OFP-FR-RKMB: the environment of the agent cannot run the check.
    Skipped,
    /// IMA-FR-JYFX: the agent has no environment of its own.
    NotApplicable,
}

/// How a tool check ended, its exit status, its standard output up to 4 KiB,
/// and the last 4 KiB of its standard error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolRun {
    pub end: ToolEnd,
    pub exit_status: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolEnd {
    Exited,
    TimedOut,
    Cancelled,
    /// An end by a signal.
    Terminated,
}

/// GSU-FR-SQRC, GSU-FR-LWDT: the refusals of a start check. A refusal that
/// names more carries it after a colon.
pub mod refusal {
    pub const VENDOR_IMAGE_UNCONFIGURED: &str = "vendor_image_unconfigured";
    pub const VENDOR_EXECUTION_UNSUPPORTED: &str = "vendor_execution_unsupported";
    pub const DOCKER_BACKEND_UNVERIFIED: &str = "docker_backend_unverified";
    /// GSU-FR-RQDS: Docker-in-Docker is enabled and its socket is not a usable
    /// Unix socket: `docker_socket_unavailable: <path>`.
    pub const DOCKER_SOCKET_UNAVAILABLE: &str = "docker_socket_unavailable";
}
