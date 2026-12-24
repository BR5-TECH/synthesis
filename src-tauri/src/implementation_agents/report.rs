//! What an implementation agent answers for one turn
//! (`IMA-implementation-agents.md` IMA-FR-ZNKT, IMA-FR-GEXQ, IMA-FR-BIDY).

/// How the process itself ended (EAC-FR-22).
///
/// Kept on a separate axis from the agent's own `outcome`, so "the agent says
/// it could not do this" never becomes indistinguishable from "Docker was not
/// installed" — opposite instructions to a caller deciding whether to retry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessOutcome {
    /// Exited cleanly *and* answered in the protocol. The only outcome that
    /// carries a `response`.
    Completed,
    NonZeroExit,
    InvalidStructuredOutput,
    Timeout,
    Cancelled,
    Terminated,
}

impl ProcessOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            ProcessOutcome::Completed => "completed",
            ProcessOutcome::NonZeroExit => "non_zero_exit",
            ProcessOutcome::InvalidStructuredOutput => "invalid_structured_output",
            ProcessOutcome::Timeout => "timeout",
            ProcessOutcome::Cancelled => "cancelled",
            ProcessOutcome::Terminated => "terminated",
        }
    }
}
