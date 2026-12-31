//! What a graduation run is, and what it records (`GRD-graduation.md`).

use super::*;

mod answers;
mod assist;
mod branch_update;
mod checks;
mod escalation;
mod ledger;
mod listing;
mod notes;
mod proof;
mod pull_request;
mod rest;
mod review;
mod route;
pub use answers::*;
pub use assist::*;
pub use branch_update::*;
pub use checks::*;
pub use escalation::*;
pub use ledger::*;
pub use listing::*;
pub use notes::*;
pub use proof::*;
pub use pull_request::*;
pub use rest::*;
pub use review::*;
pub use route::*;

// ---------------------------------------------------------------------------
// The state machine (GRD-FR-QJHM)
// ---------------------------------------------------------------------------

/// GRD-FR-QJHM: the eleven states a run stands in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraduationRunState {
    /// Waiting for its stream.
    #[default]
    Queued,
    /// A work turn holds the stream.
    Working,
    /// A review turn is judging what the work turn wrote.
    Reviewing,
    /// GRD-FR-YTVE: the work is committed, and the proof turn writes the proof
    /// of delivery (`POD-proof-of-delivery.md`).
    Proving,
    /// GRD-FR-WTGN: the work is done, and the pull request of the run is made
    /// or is open.
    Waiting,
    /// An escalation, or a review that did not settle, waits on the author.
    AwaitingAuthor,
    /// A condition the author clears.
    Blocked,
    /// Stopped, or resting on a retryable failure.
    Interrupted,
    /// Terminal: the work is committed on the stream, and no open pull request
    /// waits for a merge.
    Completed,
    /// Terminal.
    Discarded,
    /// Terminal.
    Failed,
}

impl GraduationRunState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Working => "working",
            Self::Reviewing => "reviewing",
            Self::Proving => "proving",
            Self::Waiting => "waiting",
            Self::AwaitingAuthor => "awaiting_author",
            Self::Blocked => "blocked",
            Self::Interrupted => "interrupted",
            Self::Completed => "completed",
            Self::Discarded => "discarded",
            Self::Failed => "failed",
        }
    }

    /// GRD-FR-QJHM: the three states a run never leaves.
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Discarded | Self::Failed)
    }

    /// GRD-FR-BNTC: a run holds its queue from its first dispatch until it is
    /// `completed` or `discarded`. It holds it while it works, while it is
    /// `waiting` (GRD-FR-WTGN), and while it rests in `blocked`, `awaiting_author`, `interrupted` and `failed`. The
    /// kinds of run that a failure frees are in [`holds_queue_in`].
    ///
    /// A `queued` run is not listed: it holds the queue only after a first
    /// dispatch, which the run itself records (`GraduationRun::holds_queue`).
    pub fn holds_queue(self) -> bool {
        matches!(
            self,
            Self::Working
                | Self::Reviewing
                | Self::Proving
                | Self::Waiting
                | Self::Blocked
                | Self::AwaitingAuthor
                | Self::Interrupted
                | Self::Failed
        )
    }

    /// GRD-FR-KKKN: a run holds a project slot wherever it holds its queue,
    /// except in `failed` and `waiting`, which hold the queue and no slot.
    pub fn holds_slot(self) -> bool {
        self.holds_queue() && !matches!(self, Self::Failed | Self::Waiting)
    }

    /// GRD-FR-QJHM: whether the state is one the run's own loop is driving.
    pub fn is_agent_work(self) -> bool {
        matches!(self, Self::Working | Self::Reviewing | Self::Proving)
    }

    /// GRD-FR-DPQX: whether the work of the run is done: it is `completed` or
    /// `waiting`.
    pub fn work_is_done(self) -> bool {
        matches!(self, Self::Completed | Self::Waiting)
    }

    /// GRD-FR-DXWL: a task a run that has not ended and whose work is not done
    /// holds is locked (GRD-FR-DPQX).
    pub fn locks_task(self) -> bool {
        !self.is_terminal() && !self.work_is_done()
    }

    /// GRD-FR-EGWS: the states a stream's queue starts a run from.
    pub fn waits_in_queue(self) -> bool {
        matches!(self, Self::Queued)
    }
}

// ---------------------------------------------------------------------------
// The captured prompt (GRD-FR-FTBQ)
// ---------------------------------------------------------------------------

/// GRD-FR-FTBQ: the prompt a run answers, as it stood when the author judged it
/// finished.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedGraduationInput {
    #[serde(rename = "draftId")]
    pub task_id: String,
    /// The task's name at capture.
    #[serde(rename = "draftName")]
    pub task_name: String,
    /// The whole text of the task's one prompt at capture.
    pub prompt: String,
    /// sha256 of the captured bytes.
    pub prompt_checksum: String,
    /// RFC 3339 UTC.
    pub captured_at: String,
}

// ---------------------------------------------------------------------------
// Stopping (GRD-FR-XVUD, GRD-FR-IKVE)
// ---------------------------------------------------------------------------

/// GRD-FR-XVUD: why a run stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraduationInterruptionReason {
    /// The author's own stop, through Pause or through a discard.
    AuthorPause,
    ApplicationShutdown,
    ProjectChanged,
    /// GRD-FR-PUXO: a stop whose cause was not recorded. Records written
    /// before the causes below existed hold it too, so it stays readable.
    RetryableFailure,
    /// A required log stream could not be written (GRD-FR-IKVE).
    LogPersistenceFailed,
    /// GRD-FR-XVUD: the record said the run was working and no loop was behind
    /// it, so the application stopped without stopping the run.
    ExecutionAbandoned,
    /// GXD-FR-UZHX: the turn reached the project's execution timeout.
    ExecutionTimeout,
    /// GXD-FR-UZHX: the agent process exited with a non-zero code.
    AgentExited,
    /// GXD-FR-UZHX: the agent process was terminated from outside.
    AgentTerminated,
    /// GXD-FR-UZHX: the agent finished, but its answer could not be read.
    UnreadableAnswer,
    /// GXD-FR-UZHX: the turn could not be launched.
    LaunchFailed,
    /// GBX-FR-BFVX: the git branch exchange failed after a protocol turn.
    ExchangeFailed,
    /// REX-FR-REST: the remote machine of the turn failed.
    RemoteFailed,
    /// GRD-FR-JSKF: the Maintainer restarts the turn.
    MaintainerRestart,
}

impl GraduationInterruptionReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AuthorPause => "author_pause",
            Self::ApplicationShutdown => "application_shutdown",
            Self::ProjectChanged => "project_changed",
            Self::RetryableFailure => "retryable_failure",
            Self::LogPersistenceFailed => "log_persistence_failed",
            Self::ExecutionAbandoned => "execution_abandoned",
            Self::ExecutionTimeout => "execution_timeout",
            Self::AgentExited => "agent_exited",
            Self::AgentTerminated => "agent_terminated",
            Self::UnreadableAnswer => "unreadable_answer",
            Self::LaunchFailed => "launch_failed",
            Self::ExchangeFailed => "exchange_failed",
            Self::RemoteFailed => "remote_failed",
            Self::MaintainerRestart => "maintainer_restart",
        }
    }

    /// GRU-FR-BLSS / GLG-FR-RLQZ: whether the stop is a failure, as opposed to
    /// a stop the author or the application made on purpose.
    pub fn is_failure(self) -> bool {
        !matches!(
            self,
            Self::AuthorPause
                | Self::ApplicationShutdown
                | Self::ProjectChanged
                | Self::MaintainerRestart
        )
    }
}

/// GRD-FR-XVUD: why an interrupted run stopped and what it waits for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationInterruption {
    pub reason: GraduationInterruptionReason,
    /// RFC 3339 UTC.
    pub at: String,
    /// A short, author-facing explanation. Never a credential and never file
    /// content.
    #[serde(default)]
    pub detail: String,
    /// GRD-FR-CYIB: when the author resumed a paused run; null otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_requested_at: Option<String>,
}

/// A run that ended on a failure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationFailure {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

/// GRD-FR-QJHM: what blocks a run, and the act that clears it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationBlocker {
    pub code: String,
    pub message: String,
    /// What the author does about it, in their own terms.
    pub clears_by: String,
    /// GRU-FR-LBPR: which consecutive attempt this code blocked the run on,
    /// counted from one. A record written before this field existed reads as
    /// zero, which a surface renders as no attempt at all.
    #[serde(default)]
    pub attempt: u32,
    /// GRD-FR-UJII, OFP-FR-TBHX: the OpenSpec code under an OpenSpec blocker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
    /// OFP-FR-EOAD: the CLI state of `openspec_image_cli_unavailable`, or the
    /// detail of the cause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// OFP-FR-TBHX, OFP-FR-WRDX: the diagnostics of an OpenSpec blocker.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<crate::openspec::CliDiagnostic>,
}

// ---------------------------------------------------------------------------
// The checkpoint (GXD-FR-GMDI)
// ---------------------------------------------------------------------------

/// GXD-FR-GMDI: what a stopped run is continued from.
///
/// Normalized and carrying no secret: no credential, no session of a turn that
/// is not resumable, and no byte of a project file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationCheckpoint {
    /// REX-FR-CKPT: the machine and the session of a remote turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<super::remote_run::RemoteCheckpoint>,
    /// GXD-FR-GMDI: the pass the run stands at.
    ///
    /// **This is the one place the pass is counted.** It advances at exactly one
    /// moment — a review that answers `revise` and starts another pass — so a
    /// run that resumed after an interruption, or that the author answered an
    /// escalation for, continues the pass it was in rather than spending the
    /// one it has left. A record written before this field existed reads as
    /// zero, which [`GraduationRun::pass`] reads as the first pass.
    #[serde(default)]
    pub pass: u32,
    /// What the working copy holds against the base commit.
    #[serde(default)]
    pub changed_paths: Vec<String>,
    /// What the repository's own ignore rules keep out of that change set.
    ///
    /// Most of it is build output and is exactly where it should be. The part
    /// that matters is authored work: a file the turn wrote that a rule hides
    /// is reviewed by nobody and committed by nothing, so a module whose
    /// submodules are hidden this way lands broken. An ignored directory reads
    /// as one entry with a trailing separator.
    #[serde(default)]
    pub hidden_paths: Vec<String>,
    /// How many more there were than the bound carries.
    #[serde(default)]
    pub hidden_paths_omitted: u32,
    /// GRL-FR-GQAB: what the next work turn is to act on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_instruction: Option<String>,
    /// GRL-FR-DNKA: the work turn's own account of what it did and did not do.
    ///
    /// Held for **every** work turn that completed, whichever outcome it
    /// reported: a turn that reported a failure carries that failure's message,
    /// and a turn that reported success carries its summary on the same terms.
    /// An agent-reported failure is material rather than an outcome, so the run
    /// goes to review like any other either way.
    ///
    /// The account the review most needs is the one a **successful** turn gives:
    /// a turn that wrote real work and knows it left some of what was asked
    /// undone reports success, that being the only outcome that does not
    /// misdescribe what it wrote, and says the rest here.
    ///
    /// `default` so a checkpoint written before this field existed reads as no
    /// account rather than failing to load, which is the safe reading — a run
    /// resumed across the change is reviewed on the change set alone, exactly as
    /// it would have been.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_account: Option<String>,
    /// Answers waiting to be delivered into the turn that asked.
    #[serde(default)]
    pub pending_escalation_answers: Vec<GraduationEscalationAnswer>,
    /// GXD-FR-NWSL: the run's decision ledger, in the order the author gave
    /// the answers.
    ///
    /// Append-only (GXD-FR-HRDM), and carried by every turn of the run
    /// (GXD-FR-BTIN). `default` so a record written before this field existed
    /// reads as an empty ledger.
    #[serde(default)]
    pub decisions: Vec<GraduationDecision>,
    /// GXD-FR-WRVH: the findings of every review verdict that asked for
    /// revision, in order, each with its pass. Append-only.
    #[serde(default)]
    pub review_history: Vec<ReviewHistoryEntry>,
    /// GXD-FR-MCKO: the findings ledger. A record without it has none open
    /// (GXD-FR-HAAE).
    #[serde(default)]
    pub findings: Vec<FindingRecord>,
    /// GRL-FR-TVXI: consecutive unreadable verdicts.
    #[serde(default)]
    pub verdict_refusals: u32,
    /// GXD-FR-GMDI: the pass this run's current budget window starts from.
    ///
    /// One for a new run, and a record written before this field existed reads
    /// as zero, which [`GraduationCheckpoint::floor`] reads as the first pass.
    /// Continue after an exhausted budget moves the floor to the next pass, so
    /// the run gets a whole budget again and repeats no completed pass
    /// (GRL-FR-XBUE).
    #[serde(default)]
    pub pass_floor: u32,
    /// GXD-FR-PWYD: the highest pass the current window allows.
    ///
    /// Recomputed at every dispatch from the settings then held (GRL-FR-KWNP),
    /// so it is what a surface renders as the run's pass bound. Zero before the
    /// first dispatch, which is no bound yet rather than a bound of none.
    #[serde(default)]
    pub pass_limit: u32,
    /// GXD-FR-TJRV: the phase the run resumes at, `work` or `review`.
    ///
    /// A run blocked in the review resumes there rather than at the start of
    /// the pass: the work did not change while the run was blocked, so a work
    /// turn would spend a container to decide again what nobody reported a
    /// problem with. A record written before this field existed reads as
    /// `None`, which resumes at the work turn — the behaviour it was written
    /// under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_part: Option<String>,
    /// GRL-FR-QZFB: the code of the blocker last raised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_code: Option<String>,
    /// GRL-FR-QZFB: how many times in a row `blocked_code` was raised.
    #[serde(default)]
    pub block_attempts: u32,
    /// The vendor session a resumed turn continues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<GraduationResumeRef>,
    /// GRL-FR-HWLD: the correction a refused answer waits for. Saved before the
    /// correction turn is dispatched, and cleared when that turn has ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_correction: Option<GraduationAnswerCorrection>,
    /// GRD-FR-HWKB: the answer of a completed work turn whose container could
    /// not be confirmed removed. Settled first after Continue (GRD-FR-VTQS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_answer: Option<KeptAnswer>,
    /// GRL-FR-BVTS / GXD-FR-UREF: the open check gate, saved before the step it
    /// names is dispatched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_gate: Option<GraduationCheckGate>,
    /// GRL-FR-ICGH / GXD-FR-KUHG: the Git trees the check record stands for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_trees: Option<CheckTrees>,
    /// GRL-FR-XWOU: the digest of the report the open episode started with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_report: Option<String>,
    /// GRL-FR-ZTQI / GXD-FR-KUHG: the checks the accepted answer reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported_checks: Option<CheckNames>,
    /// OFP-FR-WACS: the OpenSpec CLI version the image probe found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openspec_image_cli: Option<OpenSpecImageCli>,
    /// GRD-FR-OERK: the cause whose check correction the turn after Continue
    /// from `checks_not_passed` carries. Cleared once that turn has answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continue_check_correction: Option<GraduationCheckCause>,
    /// OPU-FR-BKZX: the plan update state of an apply run.
    #[serde(
        default,
        skip_serializing_if = "crate::graduation::plan_updates::PlanCheckpoint::is_empty"
    )]
    pub plan: crate::graduation::plan_updates::PlanCheckpoint,
    /// RBU-FR-LVSE: the branch update state of the run.
    #[serde(default, skip_serializing_if = "BranchUpdateState::is_empty")]
    pub branch_update: BranchUpdateState,
}

// ---------------------------------------------------------------------------
// The run (GRD contract surface)
// ---------------------------------------------------------------------------

/// GRD-FR-BSNI: where a direct run works, pinned when the author confirmed.
///
/// Recorded once and never changed. The worktree is the author's own, so the
/// record names it by the path it stood at and the branch it held.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectTarget {
    /// Absolute path of the pinned worktree.
    pub worktree_path: String,
    /// The directory's basename.
    pub worktree_name: String,
    /// The branch the worktree held at confirmation.
    pub branch: String,
}

/// GRD-FR-XRDY: why a queued direct run is not dispatched.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetHold {
    /// `target_branch_changed`.
    pub code: String,
    /// The branch the run pinned.
    pub expected_branch: String,
    /// The branch the worktree holds now; absent where it is detached or gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual_branch: Option<String>,
}

/// GRD-FR-XRDY: the one code a target hold carries.
pub const HOLD_TARGET_BRANCH_CHANGED: &str = "target_branch_changed";

/// GRD-FR-ZVNO: the prefix of the queue key of an ordinary worktree's queue.
pub const WORKTREE_QUEUE_PREFIX: &str = "worktree:";

/// GRD-FR-ZVNO: the queue key of the queue an ordinary worktree owns.
pub fn worktree_queue_key(worktree_path: &str) -> String {
    format!("{WORKTREE_QUEUE_PREFIX}{worktree_path}")
}

/// Whether a queue key names an ordinary worktree rather than a stream.
pub fn is_worktree_queue_key(key: &str) -> bool {
    key.starts_with(WORKTREE_QUEUE_PREFIX)
}

/// One graduation run, whole.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationRun {
    pub id: String,
    /// GRD-FR-PZAK: the stream this run runs in, recorded once and never
    /// changed. It outlives the stream.
    ///
    /// Empty for a direct run on an ordinary worktree. A direct run on a
    /// stream's working copy names that stream (GRD-FR-PZAK).
    #[serde(default)]
    pub stream_id: String,
    #[serde(default)]
    pub stream_name: String,
    /// GRD-FR-BSNI: where a direct run works. Absent on a stream run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_target: Option<DirectTarget>,
    /// GRD-FR-XRDY: why dispatch is withheld from this queued direct run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_hold: Option<TargetHold>,
    /// The project whose run order holds it.
    #[serde(default)]
    pub project_key: String,
    pub state: GraduationRunState,
    /// GRD-FR-HQPD: what this run does with work standing uncommitted in its
    /// stream when it is dispatched. Chosen when the run was enqueued.
    #[serde(default)]
    pub standing_work: StandingWork,
    /// RPR-FR-DKQQ: the branch this run's pull request targets. Recorded once
    /// when the run is enqueued and never changed (RPR-FR-SRXY). `None` for a
    /// run that ends in no pull request and for a record written before the
    /// field existed.
    #[serde(default)]
    pub target_branch: Option<String>,
    /// RPR-FR-AWLL: the pull request this run ended in.
    #[serde(default)]
    pub pull_request: Option<RunPullRequest>,
    /// RPR-FR-WWSJ: why this completed run holds no pull request.
    #[serde(default)]
    pub pr_note: Option<PullRequestNote>,
    /// AWK-FR-BVSO: the watch and the attempts of assisted work. Absent on a
    /// run that never waited for a pull request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assist: Option<RunAssist>,
    /// GRD-FR-RJFC: the message a commit the choice makes takes. A run that
    /// carries none commits under its own name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standing_work_message: Option<String>,
    /// GRD-FR-KDWA: what the standing-work step did. Written at the first
    /// dispatch, and absent before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standing_work_outcome: Option<StandingWorkOutcome>,
    pub input: CapturedGraduationInput,
    /// GRD-FR-YBUM: the stream revision this run is measured from. Absent until
    /// the first turn is dispatched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_commit: Option<String>,
    /// The revisions this run created, in order.
    #[serde(default)]
    pub commits: Vec<String>,
    /// GRD-FR-TKUR: whether the stream's queue may start it.
    #[serde(default = "yes")]
    pub auto_start: bool,
    /// GRD-FR-BNTC: whether the run was ever dispatched. It is what lets a run
    /// that Continue or an answer returned to `queued` keep holding its queue
    /// and its project slot.
    #[serde(default)]
    pub dispatched: bool,
    /// GRD-FR-JOFE: where the author filed it. Independent of `state`.
    #[serde(default)]
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<String>,
    /// GRL-FR-ARPX: the passes spent against the bound.
    #[serde(default)]
    pub work_turns: u32,
    #[serde(default)]
    pub review_turns: u32,
    /// GRD-FR-UTTX: the used total time, in milliseconds: the execution time
    /// of every turn this run dispatched. A record written before this field
    /// existed reads as zero.
    #[serde(default)]
    pub turn_time_used_ms: u64,
    /// GRD-FR-SKLO: why the run rests on its total time limit, where it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<GraduationRest>,
    #[serde(default)]
    pub checkpoint: GraduationCheckpoint,
    /// GRD-FR-OSCG / GRS-FR-CGSP: how far each of the run's two log streams
    /// stands, and whether the last write succeeded. It holds no log payload.
    #[serde(default)]
    pub logs: crate::graduation::logs::GraduationLogIndexes,
    #[serde(default)]
    pub observability: observability::GraduationObservability,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escalation: Option<GraduationEscalation>,
    /// REX-FR-VIEW: the machine of the run, where its target is remote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<super::remote_run::RemoteRunView>,
    /// EXP-FR-RUNV.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executor: Option<super::executors::RunExecutor>,
    /// GRD-FR-GGNZ / RST-FR-VYNG: the run's steering log.
    #[serde(default)]
    pub steering: Vec<super::live_turn::SteeringEntry>,
    /// GRD-FR-GGNZ / GXD-FR-LTVQ: the turn dispatched now, if any.
    #[serde(default)]
    pub live_turn: Option<super::live_turn::LiveTurn>,
    /// GXD-FR-CFSM: the backend of the latest work turn the run dispatched.
    /// It stays after the turn returns. A record written before the field
    /// existed reads as `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_backend: Option<crate::implementation_agents::AgentIdentity>,
    /// GRD-FR-GGNZ / GXD-FR-PQRM: the permissions that wait for the author.
    #[serde(default)]
    pub pending_permissions: Vec<super::live_turn::PendingPermission>,
    /// RNF-FR-HEJN: the notes of the run's agents, in the order of arrival.
    #[serde(default)]
    pub agent_notes: Vec<AgentNote>,
    /// RNF-FR-HEJN: the follow-ups of the run's agents, in the order of arrival.
    #[serde(default)]
    pub follow_ups: Vec<FollowUp>,
    /// RBU-FR-MZEC: the performed branch updates, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branch_updates: Vec<BranchUpdate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocker: Option<GraduationBlocker>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interruption: Option<GraduationInterruption>,
    /// GRD-FR-ZAMI: the discarded run this one was restarted from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restarted_from_run_id: Option<String>,
    /// GRD-FR-VKEN: the completed run that this send-back run corrects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_back_from_run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<GraduationFailure>,
    /// GRD-FR-MRNQ: what a merge run pins and carries. Present on a merge run
    /// alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge: Option<GraduationMergeData>,
    /// GRD-FR-KAKU: what a PR summary run asks for and records. Present on a
    /// PR summary run alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr_summary: Option<PrSummaryData>,
    /// GRD-FR-VVZH: the check of a drift run. Present on a drift run alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift: Option<DriftData>,
    /// GRD-FR-LKGC, GRD-FR-KZBS: the phase and the change of a propose run
    /// and of an OpenSpec change run (`OCR-openspec-change-runs.md`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openspec: Option<RunOpenSpec>,
    /// GRD-FR-UUGP: the run summary of the review that ended the loop of a
    /// completed run. A direct run with no stream has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_summary: Option<RunSummary>,
    /// GRD-FR-NUSG: the latest list that a review of the run gave.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub behaviors: Vec<BehaviorCheck>,
    /// FMR-FR-XANN: the head of the pull request that the application itself
    /// pushed last. A head of another person never becomes this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pushed_head: Option<String>,
    /// GRD-FR-PXQN: where the work of this completed run stands on a branch.
    /// Empty until the run's work is on one.
    #[serde(default)]
    pub landings: Vec<Landing>,
    /// GRD-FR-RVXK: one entry per revert of this run, with the last revert
    /// commit on the branch of the revert.
    #[serde(default)]
    pub reverts: Vec<Landing>,
    /// POD contract surface: the proof of delivery. A record written before
    /// POD reads as `off`.
    #[serde(default)]
    pub proof: ProofRecord,
    /// FOR-FR-TFKN: the stage overrides of the Factory item, read when the run
    /// is first dispatched and kept for the whole run. `None` until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_overrides: Option<std::collections::BTreeMap<String, String>>,
    pub created_at: String,
    pub updated_at: String,
}

fn yes() -> bool {
    true
}

/// GRD-FR-BNTC / GRD-FR-CCHK: whether a run in `state` holds its queue.
///
/// A `queued` run holds it when it was dispatched before. `failure_frees` is a
/// PR summary run, a merge run (GRD-FR-PUFC), or a drift run (GRD-FR-DWAQ): a `failed` one holds nothing, so
/// a new one can start at once.
pub fn holds_queue_in(state: GraduationRunState, dispatched: bool, failure_frees: bool) -> bool {
    if failure_frees && state == GraduationRunState::Failed {
        return false;
    }
    state.holds_queue() || (state == GraduationRunState::Queued && dispatched)
}

/// GRD-FR-KKKN / GRD-FR-CCHK: whether a run in `state` holds a project slot.
pub fn holds_slot_in(state: GraduationRunState, dispatched: bool, failure_frees: bool) -> bool {
    if failure_frees && state == GraduationRunState::Failed {
        return false;
    }
    state.holds_slot() || (state == GraduationRunState::Queued && dispatched)
}

/// GRD-FR-ZVNO: the queue key for a stream id and a direct target.
pub fn queue_key_of(stream_id: &str, direct: Option<&DirectTarget>) -> String {
    match direct {
        Some(target) if stream_id.is_empty() => worktree_queue_key(&target.worktree_path),
        _ => stream_id.to_string(),
    }
}

/// GRD-FR-HQPD: what a run does with work standing uncommitted in its stream
/// when its turn comes.
///
/// The author chooses it when the run is enqueued, and the run applies it at
/// the moment it is dispatched. A record written before the choice existed
/// reads as `Commit`, which is what such a run was enqueued under.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StandingWork {
    /// The run works on top of what stands in the stream.
    Keep,
    /// Commit it first, under a message naming the author as its writer.
    #[default]
    Commit,
    /// Commit it first, then push the stream branch.
    CommitAndPush,
}

impl StandingWork {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Commit => "commit",
            Self::CommitAndPush => "commit_and_push",
        }
    }

    /// Whether this choice commits what stands in the stream.
    pub fn commits(self) -> bool {
        matches!(self, Self::Commit | Self::CommitAndPush)
    }

    /// Whether this choice pushes the stream branch.
    pub fn pushes(self) -> bool {
        matches!(self, Self::CommitAndPush)
    }
}

/// GRD-FR-KDWA: what the standing-work step of one run did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StandingWorkOutcome {
    /// The revision the standing work was committed as, or none where nothing
    /// stood in the stream or the choice committed nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Whether the remote took the stream branch. None where the choice asked
    /// for no push.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pushed: Option<bool>,
    /// GRD-FR-PXVJ: why the remote did not take it. The run is not stopped by
    /// it, so this is a report rather than a blocker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_failure: Option<StandingWorkPushFailure>,
}

/// GRD-FR-KDWA: the typed reason a push did not land.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StandingWorkPushFailure {
    /// The typed cause, as the push reports it. It carries no credential.
    pub code: String,
}

impl GraduationRun {
    /// A run in the state a fresh enqueue leaves it in.
    ///
    /// The one place a whole record is composed for a test, so a field added
    /// here reaches every fixture rather than each one restating the shape.
    #[cfg(test)]
    pub fn new_for_test(id: &str, task_id: &str, updated_at: &str) -> Self {
        Self {
            id: id.to_string(),
            stream_id: "w1".to_string(),
            stream_name: "a stream".to_string(),
            direct_target: None,
            target_hold: None,
            project_key: "p".to_string(),
            state: GraduationRunState::Queued,
            standing_work: StandingWork::default(),
            target_branch: None,
            pull_request: None,
            pr_note: None,
            assist: None,
            standing_work_message: None,
            standing_work_outcome: None,
            input: CapturedGraduationInput {
                task_id: task_id.to_string(),
                task_name: task_id.to_string(),
                prompt: "a prompt".to_string(),
                prompt_checksum: "0".repeat(64),
                captured_at: updated_at.to_string(),
            },
            base_commit: None,
            commits: Vec::new(),
            auto_start: true,
            dispatched: false,
            archived: false,
            archived_at: None,
            work_turns: 0,
            review_turns: 0,
            turn_time_used_ms: 0,
            rest: None,
            logs: crate::graduation::logs::GraduationLogIndexes::default(),
            checkpoint: GraduationCheckpoint::default(),
            observability: observability::GraduationObservability::default(),
            escalation: None,
            remote: None,
            executor: None,
            steering: Vec::new(),
            live_turn: None,
            work_backend: None,
            pending_permissions: Vec::new(),
            agent_notes: Vec::new(),
            branch_updates: Vec::new(),
            follow_ups: Vec::new(),
            blocker: None,
            interruption: None,
            restarted_from_run_id: None,
            sent_back_from_run_id: None,
            failure: None,
            merge: None,
            pr_summary: None,
            drift: None,
            openspec: None,
            run_summary: None,
            behaviors: Vec::new(),
            pushed_head: None,
            landings: Vec::new(),
            reverts: Vec::new(),
            proof: ProofRecord::default(),
            stage_overrides: None,
            created_at: updated_at.to_string(),
            updated_at: updated_at.to_string(),
        }
    }

    /// GRD-FR-BNTC: whether this run is holding its queue right now.
    ///
    /// A `queued` run holds it when it was dispatched before and waits to be
    /// dispatched again, which is what Continue and an answer leave it as.
    ///
    /// GRD-FR-CCHK, GRD-FR-PUFC, GRD-FR-DWAQ: a `failed` PR summary run, merge
    /// run, or drift run holds neither its queue nor a project slot. GRD-FR-DWAQ: a
    /// drift run at rest holds none of them.
    pub fn holds_queue(&self) -> bool {
        !self.is_drift_at_rest()
            && holds_queue_in(self.state, self.dispatched, self.failure_frees())
    }

    /// GRD-FR-KKKN: whether this run is holding a project slot right now.
    ///
    /// AWK-FR-FTYA, AWK-FR-YBNV: a run that waits to start an attempt, and a
    /// run that rests on assisted work, hold none. GRD-FR-DWAQ: nor does a drift
    /// run at rest.
    pub fn holds_slot(&self) -> bool {
        !self.is_slot_free() && holds_slot_in(self.state, self.dispatched, self.failure_frees())
    }

    /// AWK-FR-FTYA, AWK-FR-YBNV, GRD-FR-DWAQ: whether this run holds no project
    /// slot in a state that holds one.
    pub fn is_slot_free(&self) -> bool {
        self.is_assist_slot_free() || self.is_drift_at_rest()
    }

    /// AWK-FR-FTYA, AWK-FR-YBNV: whether assisted work keeps this run without a
    /// project slot.
    pub fn is_assist_slot_free(&self) -> bool {
        let waits_for_dispatch = self.state == GraduationRunState::Queued
            && self.attempt().is_some_and(|attempt| !attempt.prepared);
        let rests = self.state == GraduationRunState::AwaitingAuthor
            && self.rest.as_ref().is_some_and(GraduationRest::is_assist);
        waits_for_dispatch || rests
    }

    /// GRD-FR-HNDO: whether the run can start in a queue that only `waiting`
    /// runs hold: a send-back, an apply, or a rework of the same stream.
    pub fn may_start_behind_waiting(&self) -> bool {
        self.sent_back_from_run_id.is_some() || self.is_change_apply() || self.is_change_rework()
    }

    /// The attempt that runs or waits for its dispatch.
    pub fn attempt(&self) -> Option<&AssistAttempt> {
        self.assist.as_ref().and_then(|assist| assist.attempt.as_ref())
    }

    /// GRD-FR-DPQX: whether the work of the run is done, also while a
    /// maintainer attempt works on its pull request.
    pub fn work_is_done(&self) -> bool {
        self.state.work_is_done()
            || (!self.state.is_terminal()
                && self.assist.as_ref().is_some_and(|a| {
                    a.attempt.is_some() || self.rest.as_ref().is_some_and(GraduationRest::is_assist)
                }))
    }

    /// GRD-FR-BSNI: whether this run works directly in a worktree.
    pub fn is_direct(&self) -> bool {
        self.direct_target.is_some()
    }

    /// GRD-FR-ZVNO: the key of the queue this run waits in and the lock it
    /// takes: the stream's id where it has a stream, else its worktree's.
    ///
    /// GRD-FR-HMDW: a PR summary run waits in the queue `pr:<head>`, and
    /// GRD-FR-VVZH: a drift run in the queue `drift`.
    pub fn queue_key(&self) -> String {
        if self.is_drift() {
            return DRIFT_QUEUE_KEY.to_string();
        }
        match self.pr_summary.as_ref() {
            Some(data) => pr_queue_key(&data.head),
            None => queue_key_of(&self.stream_id, self.direct_target.as_ref()),
        }
    }

    /// GRD-FR-OYPY: whether this is a direct run that was dispatched and has
    /// not ended.
    ///
    /// A run that holds its stream is dispatched even before its base commit
    /// is written, so the window between the claim and the base is covered.
    pub fn is_dispatched_direct(&self) -> bool {
        self.is_direct()
            && !self.state.is_terminal()
            && self.state != GraduationRunState::Waiting
            && (self.base_commit.is_some() || self.holds_queue())
    }

    /// What the run's provenance names: the stream, or the pinned worktree.
    pub fn target_label(&self) -> String {
        match &self.direct_target {
            Some(target) => target.worktree_name.clone(),
            None => self.stream_name.clone(),
        }
    }

    /// GXD-FR-GMDI: the pass this run stands at, counted from one.
    pub fn pass(&self) -> u32 {
        self.checkpoint.pass.max(1)
    }

    /// GXD-FR-GMDI: the pass this run's budget window starts from, counted
    /// from one.
    pub fn pass_floor(&self) -> u32 {
        self.checkpoint.pass_floor.max(1)
    }

    /// GRL-FR-XBUE: how many passes the run's current budget window grants.
    ///
    /// Zero before the first dispatch, which is no window yet.
    pub fn pass_budget(&self) -> u32 {
        self.checkpoint
            .pass_limit
            .saturating_sub(self.pass_floor())
            .saturating_add(if self.checkpoint.pass_limit > 0 { 1 } else { 0 })
    }

    /// GRL-FR-XBUE: whether the run has spent the window it stands in, so that
    /// no further pass may start.
    ///
    /// A run before its first dispatch has no window yet, and has spent
    /// nothing.
    /// `limit` is the window's highest pass. A run whose checkpoint holds none
    /// yet — a record written before the window existed — is measured against
    /// the limit the caller computed from the settings, so the author's first
    /// Continue resets its budget rather than spending a pass repeating work.
    pub fn pass_budget_spent(&self, limit: u32) -> bool {
        let limit = if self.checkpoint.pass_limit > 0 { self.checkpoint.pass_limit } else { limit };
        limit > 0 && self.pass() >= limit
    }

    /// Whether the pass the checkpoint holds stands past the window entirely.
    ///
    /// A run only reaches this by being resumed under a budget smaller than the
    /// one its earlier passes ran under, which is the author's own change and
    /// rests the run rather than starting a pass they did not grant.
    pub fn pass_beyond_window(&self) -> bool {
        self.checkpoint.pass_limit > 0 && self.pass() > self.checkpoint.pass_limit
    }

    /// GRD-FR-EGWS: whether a stream's queue may start this run.
    ///
    /// A run that holds its queue is eligible whatever its auto-start says: the
    /// queue has no other run to start (GRD-FR-BNTC).
    pub fn is_eligible(&self) -> bool {
        (self.auto_start || self.dispatched) && self.state.waits_in_queue()
    }

    /// GRD-FR-DXWL: whether this run locks its task.
    pub fn locks_task(&self) -> bool {
        self.state.locks_task() && !self.work_is_done()
    }
}
