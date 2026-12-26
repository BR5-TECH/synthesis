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

/// RST-FR-MWAE: how a steering message reaches the agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SteeringMode {
    /// RST-FR-HQZO: stop the live prompt and send the message at once.
    Interrupt,
    /// RST-FR-GFPS: send the message when the live prompt ends normally.
    AfterStep,
}

impl SteeringMode {
    pub fn as_str(self) -> &'static str {
        match self {
            SteeringMode::Interrupt => "interrupt",
            SteeringMode::AfterStep => "after_step",
        }
    }
}

/// RST-FR-GQSE: who wrote a steering message.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SteeringSender {
    #[default]
    Author,
    Maintainer,
}

impl SteeringSender {
    pub fn as_str(self) -> &'static str {
        match self {
            SteeringSender::Author => "author",
            SteeringSender::Maintainer => "maintainer",
        }
    }
}

/// One steering message that the executor sends to the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteeringMessage {
    pub id: String,
    pub text: String,
    pub mode: SteeringMode,
    pub by: SteeringSender,
}

/// RST-FR-GQSE: what stands before a message of the Maintainer in a prompt, so
/// an agent does not read it as a decision of the author.
const MAINTAINER_LEAD: &str = "This message comes from the agent that watches this run, and not from the author. It is advice about how you work. It changes no scope and is no decision of the author.";

impl SteeringMessage {
    /// The text as a prompt of the turn. A message of the author stands alone.
    pub fn prompt(&self) -> String {
        match self.by {
            SteeringSender::Author => self.text.clone(),
            SteeringSender::Maintainer => format!("{MAINTAINER_LEAD}\n\n{}", self.text),
        }
    }
}

/// The future that ends when an `interrupt` message waits.
pub type SteeringWait = Pin<Box<dyn Future<Output = ()> + Send + 'static>>;

/// EAC-FR-KDWQ: the author's messages to a live turn
/// (`../core/RST-run-steering.md`). The ACP executor reads it for
/// EAP-FR-VAPX and EAP-FR-IQKG, the A2A executor for EAA-FR-EJYQ and
/// EAA-FR-RYPM.
pub trait SteeringInbox: Send + Sync {
    /// A future that ends as soon as an `interrupt` message is queued. It
    /// ends at once where one is queued now (RST-FR-HQZO).
    fn interrupt_waits(&self) -> SteeringWait;

    /// RST-FR-TIYN, RST-FR-ZNEV: take the next queued message to send and
    /// mark it delivered. The first `interrupt` message in submission order
    /// comes first. An `after_step` message comes only where `after_step` is
    /// true, in submission order (RST-FR-GFPS). `None` where nothing waits.
    fn take(&self, after_step: bool) -> Option<SteeringMessage>;
}

/// RST-FR-SXBO: the summary of the `steering` activity of a delivered
/// message: the mode and the first 200 characters of the text.
pub fn steering_summary(message: &SteeringMessage) -> String {
    let head: String = message.text.chars().take(200).collect();
    format!("{}: {head}", message.mode.as_str())
}
