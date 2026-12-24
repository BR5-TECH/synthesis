//! The implementation agent of a graduation run
//! (`specifications/core/IMA-implementation-agents.md`).
//!
//! A run knows its agent through one port and never through a vendor, a
//! protocol, a container, or a machine. An adapter can be local or remote.

pub mod activity;
pub mod call;
mod cancel;
pub mod live_turn;
pub mod protocol;
mod report;
mod turn;

pub use activity::{
    is_safe_kind, ActivityKind, AgentActivityEvent, AgentActivitySink, DurableActivity,
    DurableOutputFailure, DurableOutputSink,
};
pub use cancel::CancellationToken;
pub use live_turn::{
    steering_summary, PermissionAnswer, PermissionAsk, PermissionDesk, PermissionOption,
    PermissionToolCall, SteeringInbox, SteeringMessage, SteeringMode, SteeringWait,
};
pub use report::ProcessOutcome;
pub use turn::TurnKind;
