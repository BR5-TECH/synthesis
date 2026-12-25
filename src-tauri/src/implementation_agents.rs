//! The implementation agent of a graduation run
//! (`specifications/core/IMA-implementation-agents.md`).
//!
//! A run knows its agent through one port and never through a vendor, a
//! protocol, a container, or a machine. An adapter can be local or remote.

pub mod a2a;
pub mod acp;
pub mod activity;
pub mod call;
mod cancel;
pub mod connected;
pub mod exchange_turn;
pub mod failure_text;
pub mod live_turn;
mod port;
pub mod protocol;
mod report;
pub mod resolver;
mod turn;
mod workspace;

pub use activity::{
    is_safe_kind, ActivityKind, AgentActivityEvent, AgentActivitySink, DurableActivity,
    DurableOutputFailure, DurableOutputSink,
};
pub use cancel::CancellationToken;
pub use exchange_turn::ExchangeScope;
pub use live_turn::{
    steering_summary, PermissionAnswer, PermissionAsk, PermissionDesk, PermissionOption,
    PermissionToolCall, SteeringInbox, SteeringMessage, SteeringMode, SteeringSender, SteeringWait,
};
pub use port::{
    refusal, AgentIdentity, AgentRole, ImplementationAgent, StartStep, SteeringWay, ToolCheck,
    ToolCheckFuture, ToolCheckOutcome, ToolCommand, ToolEnd, ToolRun, TurnFuture,
};
pub use report::{
    human_duration, DirectoryProblem, ExchangeFailure, FailureCause, ProcessOutcome, TurnFailure,
    TurnReport, TurnUsage,
};
pub use turn::{
    AgentTurn, AuthorChannel, TurnKind, TurnObservers, TurnWorkspace, SEMANTIC_REBASE_FILE_LIMIT,
    SEMANTIC_REBASE_TARGET,
};
pub use workspace::execution_directory;
