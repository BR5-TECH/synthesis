//! What an implementation agent answers for one turn
//! (`IMA-implementation-agents.md` IMA-FR-ZNKT, IMA-FR-GEXQ, IMA-FR-BIDY).

use std::time::Instant;

use super::activity::DurableOutputFailure;
use super::failure_text;
use super::protocol::{AgentResponseEnvelope, EnvelopeInvalid, LimitName, SessionRef, TaskInvalid};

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

/// IMA-FR-GEXQ: what the agent reported that one turn used. Nothing is
/// estimated.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TurnUsage {
    pub input: u64,
    pub output: u64,
    /// SPL-FR-MKSC: US dollars, where the agent reported a cost.
    pub money: Option<f64>,
}

/// IMA-FR-ZNKT: how one turn ended.
#[derive(Clone, Debug, PartialEq)]
pub struct TurnReport {
    pub process_outcome: ProcessOutcome,
    pub exit_code: Option<i32>,
    /// Present only for [`ProcessOutcome::Completed`].
    pub response: Option<AgentResponseEnvelope>,
    /// Why the answer was refused. Present only for
    /// [`ProcessOutcome::InvalidStructuredOutput`].
    pub refusal: Option<EnvelopeInvalid>,
    /// The session to carry into a later turn. Never a credential.
    pub session: Option<SessionRef>,
    /// EAC-FR-30: the caller asked to resume a session and the agent did not
    /// continue it. [`Self::resume_refused_before_launch`] says if it ran.
    pub resume_unavailable: bool,
    pub usage: Option<TurnUsage>,
    /// EAC-FR-KBVA: the failure that the agent reported, masked, on one line.
    pub agent_failure: Option<String>,
    pub duration_ms: u64,
    /// IMA-FR-OSUH: the adapter could not confirm that a local process of the
    /// agent ended.
    pub may_still_run: bool,
}

impl TurnReport {
    /// A turn that ended as `process_outcome` after the time since `started`,
    /// with nothing else to report.
    pub fn ended(process_outcome: ProcessOutcome, started: Instant) -> Self {
        TurnReport {
            process_outcome,
            exit_code: None,
            response: None,
            refusal: None,
            session: None,
            resume_unavailable: false,
            usage: None,
            agent_failure: None,
            duration_ms: started.elapsed().as_millis() as u64,
            may_still_run: false,
        }
    }

    /// EAC-FR-30: a resume that cannot continue its session. Nothing ran.
    pub fn resume_unavailable(started: Instant) -> Self {
        TurnReport { resume_unavailable: true, ..Self::ended(ProcessOutcome::Terminated, started) }
    }

    /// EAC-FR-IGXZ / EAC-FR-30: the resume was refused before anything ran. A
    /// `resume_unavailable` turn that reports a session is one that the agent
    /// ran as a fresh session.
    pub fn resume_refused_before_launch(&self) -> bool {
        self.resume_unavailable && self.session.is_none()
    }
}

/// IMA-FR-BIDY: why a turn gave no report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnFailure {
    /// A stable code for a log field and for the run record. It holds no path,
    /// credential, or task text.
    pub code: String,
    pub cause: FailureCause,
    /// GXD-FR-WJOW: what the author reads.
    pub detail: String,
    /// The full text for the application log. `None` where it can hold
    /// credential material or output of a machine.
    pub log_text: Option<String>,
    pub may_still_run: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FailureCause {
    /// The agent did not start its work.
    NotStarted,
    /// REX-FR-REST: the machine that the agent runs on failed.
    MachineFailed,
    /// GBX-FR-BFVX: the agent worked, and its changes did not arrive.
    WorkNotDelivered,
    /// EAC-FR-ZVRP: the durable sink could not keep an activity.
    RecordNotKept(Box<DurableOutputFailure>),
}

impl TurnFailure {
    /// The agent did not start, for a reason that `error` holds in full.
    pub fn not_started(
        code: impl Into<String>,
        detail: impl Into<String>,
        error: &dyn std::fmt::Debug,
    ) -> Self {
        TurnFailure {
            code: code.into(),
            cause: FailureCause::NotStarted,
            detail: detail.into(),
            log_text: Some(format!("{error:?}")),
            may_still_run: false,
        }
    }

    /// The execution directory cannot be used (EAC-FR-06).
    pub fn directory(problem: DirectoryProblem) -> Self {
        Self::not_started(
            "execution_directory_invalid",
            "The run's working directory could not be used.",
            &problem,
        )
    }

    /// The task is over a limit (EAC-FR-08).
    pub fn too_large(limit: LimitName) -> Self {
        Self::not_started(
            "request_too_large",
            "The task of this turn is larger than the executor accepts.",
            &limit,
        )
    }

    /// The task document is not usable (EAC-FR-07).
    pub fn task_invalid(problem: TaskInvalid) -> Self {
        Self::not_started("task_invalid", "The task of this turn is not valid.", &problem)
    }

    /// EAC-FR-ZVRP: the durable sink could not keep an activity.
    pub fn record_not_kept(failure: DurableOutputFailure) -> Self {
        TurnFailure {
            code: "durable_output_failed".to_string(),
            detail: "The run's log could not be written, so the turn was stopped.".to_string(),
            log_text: Some(format!("{failure:?}")),
            may_still_run: !failure.container_removed,
            cause: FailureCause::RecordNotKept(Box::new(failure)),
        }
    }

    /// GBX-FR-BFVX: the changes of the agent did not arrive.
    pub fn work_not_delivered(failure: &ExchangeFailure) -> Self {
        TurnFailure {
            code: "exchange_failed".to_string(),
            cause: FailureCause::WorkNotDelivered,
            detail: failure_text::exchange_detail(&failure.code, failure.message.as_deref()),
            log_text: Some(format!("{failure:?}")),
            may_still_run: false,
        }
    }
}

/// Why an execution directory cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryProblem {
    Missing,
    NotADirectory,
    Inaccessible,
    /// Not expressible as a bind-mount source — a comma would be read as a
    /// second `--mount` option, and a non-UTF-8 path cannot be passed at all.
    Unmountable,
}

/// GBX-FR-BFVX, GBX-FR-NOQC: why the exchange failed after a turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExchangeFailure {
    /// An outcome code of `GBX-git-branch-exchange.md`.
    pub code: String,
    /// The remote's message, on one line, cut to 300 characters, masked.
    pub message: Option<String>,
}

/// A duration as a person reads it: "2 h", "1 h 5 min", "45 min",
/// "3 min 20 s", "12 s". Seconds are dropped from ten minutes and more.
pub fn human_duration(ms: u64) -> String {
    let seconds = ms / 1000;
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let rest = seconds % 60;
    if hours > 0 {
        if minutes == 0 {
            format!("{hours} h")
        } else {
            format!("{hours} h {minutes} min")
        }
    } else if minutes >= 10 || (minutes > 0 && rest == 0) {
        format!("{minutes} min")
    } else if minutes > 0 {
        format!("{minutes} min {rest} s")
    } else {
        format!("{rest} s")
    }
}
