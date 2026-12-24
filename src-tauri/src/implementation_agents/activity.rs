//! What an implementation agent did, as it did it: the activity vocabulary each
//! adapter reads its agent into, and the sinks a turn reports through
//! (`EAC-execute-agent-cli.md` EAC-FR-32, EAC-FR-33, EAC-FR-VSNM).

use super::call;

/// What one line of a vendor's output means, in terms every vendor shares
/// (EAC-FR-33).
///
/// Normalized rather than passed through, because a reader watching a run should
/// not have to know that one CLI calls a tool call `item.started` and another
/// calls it a content block of type `tool_use`. The verbatim line is kept beside
/// this, so normalization never becomes the only account of what happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityKind {
    /// The command line the container was launched with. Not something a vendor
    /// emits — it is what the executor did, recorded first so a reader sees the
    /// invocation above the run it produced.
    Invocation,
    /// The task document handed to the agent on stdin. Also the executor's, and
    /// the other half of "what was this agent actually asked to do".
    Task,
    /// The CLI announced itself: its session, model, and what it can reach.
    Started,
    /// The agent's own thinking, where the vendor emits it.
    Reasoning,
    /// Prose the agent wrote.
    Message,
    /// One milestone snapshot of the served milestone tools (EAC-FR-ZNBD).
    /// The executor makes it from a message line. A vendor reader never does.
    Milestone,
    /// The agent asked for a tool.
    ToolCall,
    /// A tool answered.
    ToolResult,
    /// A shell command the agent ran.
    Command,
    /// The agent wrote to the working tree.
    FileChange,
    /// The CLI is retrying its own service.
    Retry,
    /// Token or cost accounting.
    Usage,
    /// The turn ended, however it ended.
    Finished,
    /// The CLI reported a failure.
    Error,
    /// Anything on stderr, which both pinned protocols define as diagnostics.
    Diagnostic,
    /// EAC-FR-NBVE: the plan a protocol agent reported (EAP-FR-PNWU).
    Plan,
    /// EAC-FR-NBVE: an author's message that was given to a live turn
    /// (`../core/RST-run-steering.md` RST-FR-SXBO).
    Steering,
    /// EAC-FR-NBVE: an ACP agent asked for permission (EAP-FR-WNTS).
    PermissionRequest,
    /// EAC-FR-NBVE: the answer to a permission request (EAP-FR-WNTS).
    PermissionDecision,
    /// EAC-FR-NBVE: a step of the git branch exchange
    /// (`../core/GBX-git-branch-exchange.md`).
    Exchange,
    /// A line no rule matched. Never dropped: an event this build does not know
    /// about is exactly what a reader needs to see when a vendor changes.
    Unrecognized,
}

impl ActivityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ActivityKind::Invocation => "invocation",
            ActivityKind::Task => "task",
            ActivityKind::Started => "started",
            ActivityKind::Reasoning => "reasoning",
            ActivityKind::Message => "message",
            ActivityKind::Milestone => "milestone",
            ActivityKind::ToolCall => "tool_call",
            ActivityKind::ToolResult => "tool_result",
            ActivityKind::Command => "command",
            ActivityKind::FileChange => "file_change",
            ActivityKind::Retry => "retry",
            ActivityKind::Usage => "usage",
            ActivityKind::Finished => "finished",
            ActivityKind::Error => "error",
            ActivityKind::Diagnostic => "diagnostic",
            ActivityKind::Plan => "plan",
            ActivityKind::Steering => "steering",
            ActivityKind::PermissionRequest => "permission_request",
            ActivityKind::PermissionDecision => "permission_decision",
            ActivityKind::Exchange => "exchange",
            ActivityKind::Unrecognized => "unrecognized",
        }
    }
}

/// The longest summary a normalized activity carries.
///
/// A summary is a row in a list. The whole of what the vendor wrote is kept
/// verbatim beside it, so nothing is lost by keeping this short.
pub const LIMIT_SUMMARY_LINE: usize = 300;

/// Collapse text to one bounded line, for a summary.
///
/// Shared rather than transcribed per vendor: how a row is shortened is a
/// property of the row, not of the CLI that filled it, and a vendor module that
/// reached into another's would break the one-file-per-protocol rule EAC-FR-11
/// and EAC-FR-12 rest on.
pub fn summary_line(text: &str) -> String {
    let flat: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= LIMIT_SUMMARY_LINE {
        return flat;
    }
    let kept: String = flat.chars().take(LIMIT_SUMMARY_LINE).collect();
    format!("{kept}…")
}

/// EAC-FR-ZNBD: the longest summary of a `milestone` activity.
pub const LIMIT_MILESTONE_SUMMARY: usize = 40960;

/// EAC-FR-ZNBD: a milestone snapshot as a summary. The snapshot is one line of
/// JSON already, so it is only bounded.
pub fn milestone_summary(text: &str) -> String {
    text.chars().take(LIMIT_MILESTONE_SUMMARY).collect()
}

/// One observed line, read (EAC-FR-33).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VendorActivity {
    pub kind: ActivityKind,
    /// One line a person can read, composed from the event's own fields. Never
    /// the whole event: that is carried verbatim beside it.
    pub summary: String,
}

/// What a reader does to each agent text block before it composes a summary
/// from it. The identity filter reads the line as it came (EAC-FR-33).
pub type TextFilter<'a> = &'a dyn Fn(&str) -> String;

/// One thing an agent CLI did, as it did it (EAC-FR-32).
///
/// Every field is safe to show and safe to keep: the text has been through
/// [`protocol::mask_secrets`] already, so nothing downstream has to mask
/// anything and nothing downstream is trusted to (EAC-FR-29).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentActivityEvent {
    /// RFC 3339 UTC, taken when the line arrived rather than when it is read.
    pub at: String,
    /// Which stream it came from, or the executor itself for the two events it
    /// writes about its own invocation.
    pub channel: &'static str,
    pub kind: &'static str,
    /// One line for a list.
    pub summary: String,
    /// The whole event, verbatim and masked — what the summary was read from,
    /// so a reader is never limited to this build's reading of it.
    pub payload: String,
    /// Whether `payload` is a prefix of what arrived.
    pub payload_truncated: bool,
}

/// Where a caller's live view of a run goes (EAC-FR-32).
///
/// The executor holds no store of its own: it knows what happened, and the
/// caller knows which piece of work it belongs to. A caller that supplies none
/// gets exactly the run it would have got before this existed.
pub trait AgentActivitySink: Send + Sync {
    fn activity(&self, event: AgentActivityEvent);
}

/// One safe activity a durable sink must keep (EAC-FR-VSNM, EAC-FR-DWGS).
///
/// It has **no payload field**: the verbatim event, the serialized task, and
/// the generated invocation stay out of it by shape (EAC-FR-IRKZ). What a call
/// ran and what came back stand in the bounded `detail` alone (EAC-FR-CNAK). Every text in it has been through
/// [`protocol::mask_secrets`] (EAC-FR-FKCN).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DurableActivity {
    /// Assigned once by the executor (EAC-FR-VSNM).
    pub record_id: String,
    /// RFC 3339 UTC, taken when the activity arrived.
    pub at: String,
    pub channel: &'static str,
    /// One of the safe kinds of [`is_safe_kind`].
    pub kind: &'static str,
    /// One masked line, bounded by [`LIMIT_SUMMARY_LINE`].
    pub summary: String,
    /// One opaque value for each call of this tool. A vendor can use the ID of
    /// a call again in its next turn, so a reader joins inside one turn.
    pub turn: String,
    /// EAC-FR-BAQS: the text of a message, where the summary does not hold all
    /// of it.
    pub text: Option<String>,
    /// The call that started the subagent the activity belongs to.
    pub parent_call_id: Option<String>,
    /// EAC-FR-XVPD.
    pub call: Option<call::CallFacts>,
    /// EAC-FR-CNAK.
    pub detail: Option<call::CallDetail>,
}

/// EAC-FR-ZVRP: why a durable sink could not keep an activity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DurableOutputFailure {
    pub code: String,
    /// One sentence. It names the act that clears the failure and carries no
    /// activity text.
    pub message: String,
    /// EAC-FR-ZVRP / EAC-FR-26: whether the container's removal was confirmed.
    /// A sink sets `true`; the executor sets what its removal established.
    pub container_removed: bool,
}

/// Who must keep a run (EAC-FR-VSNM).
///
/// The sink answers each activity once it is durable. The executor waits for
/// the answer, which is the bounded backpressure of EAC-FR-CXUE, and it ends
/// the run's delivery at the first failure (EAC-FR-DUTR).
pub trait DurableOutputSink: Send + Sync {
    fn record(&self, activity: DurableActivity) -> Result<(), DurableOutputFailure>;
}

/// EAC-FR-DWGS / EAC-FR-IRKZ: the kinds a durable sink may receive.
///
/// `invocation`, `task`, `reasoning`, and `unrecognized` are excluded. They
/// carry task input, invocation contents, internal reasoning, or an unread raw
/// protocol line.
pub fn is_safe_kind(kind: &str) -> bool {
    matches!(
        kind,
        "started"
            | "message"
            | "milestone"
            | "tool_call"
            | "tool_result"
            | "command"
            | "file_change"
            | "retry"
            | "usage"
            | "finished"
            | "error"
            | "diagnostic"
            | "plan"
            | "steering"
            | "permission_request"
            | "permission_decision"
            | "exchange"
    )
}

/// The verbatim event, bounded (EAC-FR-32).
///
/// Cut on a character boundary so a reader is never handed half a character,
/// and said to be cut, because an event silently shortened reads as a complete
/// one that happened to be small.
pub fn bounded_payload(text: &str) -> (String, bool) {
    if text.len() <= super::protocol::LIMIT_ACTIVITY_EVENT {
        return (text.to_string(), false);
    }
    let end = (0..=super::protocol::LIMIT_ACTIVITY_EVENT)
        .rev()
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(0);
    (text[..end].to_string(), true)
}
