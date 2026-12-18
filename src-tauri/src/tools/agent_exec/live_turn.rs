//! What a live protocol turn shares with its caller (`EAC-execute-agent-cli.md`
//! EAC-FR-KDWQ): the permission desk, where an ACP permission request waits for
//! the author, and the steering inbox of `../core/RST-run-steering.md`.
//!
//! A CLI launch reads neither. Only the protocol executors do.

use std::future::Future;
use std::pin::Pin;

/// The tool call a permission request is about (GXD-FR-PQRM).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermissionToolCall {
    pub title: String,
    /// The ACP tool kind, for example `edit` or `execute`.
    pub kind: String,
    /// The paths the tool call names.
    pub paths: Vec<String>,
    /// The command line of an `execute` tool call.
    pub command: Option<String>,
}

/// One option the agent offers (EAP-FR-WNTS).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermissionOption {
    pub option_id: String,
    pub name: String,
    /// `allow_once`, `allow_always`, `reject_once`, or `reject_always`.
    pub kind: String,
}

/// One permission request that waits for the author (EAP-FR-CBQE).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermissionAsk {
    /// Assigned by the executor, unique in the run.
    pub request_id: String,
    pub tool_call: PermissionToolCall,
    /// In the order the agent gave them.
    pub options: Vec<PermissionOption>,
}

/// The answer the author's choice gives, as a future.
pub type PermissionAnswer = Pin<Box<dyn Future<Output = Option<String>> + Send + 'static>>;

/// EAC-FR-KDWQ / GXD-FR-PQRM: where an ACP permission request waits.
pub trait PermissionDesk: Send + Sync {
    /// Record `ask` on the run, durably, and give the future of the author's
    /// choice: the id of the chosen option. `None` where no answer can come.
    fn ask(&self, ask: PermissionAsk) -> PermissionAnswer;

    /// The turn answered the request itself, for example `cancelled` when the
    /// turn stopped (EAP-FR-CBQE). The request is no longer pending.
    fn withdraw(&self, request_id: &str);
}

/// EAC-FR-KDWQ: the author's messages to a live turn
/// (`../core/RST-run-steering.md`). No executor reads it in this build: the
/// delivery of EAP-FR-VAPX and EAP-FR-IQKG comes with run steering.
pub trait SteeringInbox: Send + Sync {}
