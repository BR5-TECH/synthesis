//! The helpers of a launch that read no launch state: the check of the
//! execution directory (EAC-FR-06), the reading of a run's outcome, the
//! removal of its container (EAC-FR-26), the result of a resume that cannot
//! continue its session (EAC-FR-30), and the checks that refuse such a resume
//! before anything is spent (EAC-FR-WLOC).
//!
//! Split out of `launch.rs` for size alone.

use std::time::Instant;

use super::*;
use crate::agentic::CodexAuthMode;

impl AgentCliExecutor {
    /// EAC-FR-06. Routed through `FsAccess` rather than a bare path predicate,
    /// so a directory outside the session's allowlist is refused here rather
    /// than mounted into a container.
    pub(super) fn validate_directory(
        &self,
        fs: &FsAccess,
        path: &std::path::Path,
    ) -> Result<PathBuf, AgentExecutionError> {
        use AgentExecutionError::ExecutionDirectoryInvalid as Invalid;

        let info = fs.file_info(path).map_err(|error| Invalid(directory_problem(&error)))?;
        if info.kind != EntryKind::Dir {
            return Err(Invalid(DirectoryProblem::NotADirectory));
        }
        // EAC-FR-02 states the execution directory is a **canonical** one, and
        // EAC-FR-ZKMR is the first rule to depend on it: the container is given
        // this path, and Git resolves the repository through paths this module
        // reads back from Git in canonical form. Two spellings of one directory
        // would mount a store the worktree's own records do not name.
        Ok(crate::changes::canonicalize_lenient(path))
    }

    /// Turn a runtime outcome into the two-axis result (EAC-FR-19, EAC-FR-22,
    /// EAC-FR-23).
    pub(super) fn interpret(
        &self,
        descriptor: &descriptor::VendorExecutionDescriptor,
        outcome: runtime::RuntimeOutcome,
        started: Instant,
        container_removed: bool,
        expected_session_id: Option<&str>,
        result_contract: Option<protocol::ResultContract>,
    ) -> AgentExecution {
        let base = |process_outcome: ProcessOutcome, response, session| AgentExecution {
            process_outcome,
            exit_code: outcome.exit_code,
            response,
            stdout: outcome.stdout.clone(),
            stderr: outcome.stderr.clone(),
            duration_ms: started.elapsed().as_millis() as u64,
            resume_unavailable: false,
            session,
            refusal: None,
            vendor_failure: None,
            container_removed,
        };
        // EAC-FR-22: a refused turn says why.
        let refused = |reason: EnvelopeInvalid, session| AgentExecution {
            refusal: Some(reason),
            ..base(ProcessOutcome::InvalidStructuredOutput, None, session)
        };

        match outcome.end {
            RunEnd::TimedOut => return base(ProcessOutcome::Timeout, None, None),
            RunEnd::Cancelled => return base(ProcessOutcome::Cancelled, None, None),
            RunEnd::Terminated => return base(ProcessOutcome::Terminated, None, None),
            // A non-zero exit is not an occasion to look for an envelope: the
            // agent did not finish its turn, so whatever is on stdout is a
            // fragment of one at best.
            RunEnd::Exited if outcome.exit_code != Some(0) => {
                return base(ProcessOutcome::NonZeroExit, None, None)
            }
            // EAC-FR-HZIE: the agent wrote its final event, and the process was
            // stopped after the grace. That is a clean exit with no code.
            RunEnd::Exited | RunEnd::EndedAfterFinalEvent => {}
        }

        // EAC-FR-23: a truncated stdout is a prefix, and a prefix is never
        // parsed. Parsing one would risk accepting a document that happens to
        // close early as a complete report.
        if outcome.stdout.truncated {
            return refused(EnvelopeInvalid::OutputTruncated, None);
        }

        let Some(text) = outcome.stdout.as_utf8() else {
            return refused(EnvelopeInvalid::NotUtf8, None);
        };

        match descriptor.extract_for(text, expected_session_id, result_contract) {
            Ok((envelope, vendor_session)) => {
                // The vendor's own session id fills in where the agent left one
                // out: an agent does not reliably know the id its CLI assigned,
                // and without it EAC-FR-30's resume has nothing to carry.
                let session = merge_session(envelope.session.clone(), vendor_session);
                base(ProcessOutcome::Completed, Some(envelope), session)
            }
            // EAC-FR-21: the session of a refused document stays with the caller,
            // and a session that is not the assigned one is never handed back.
            Err(EnvelopeInvalid::SessionMismatch) => {
                refused(EnvelopeInvalid::SessionMismatch, None)
            }
            // Where the executor assigned the session, only that session is
            // kept: a refusal decided before the identity was asserted
            // (`vendor_run_failed`) does not hand back another one.
            Err(reason) => {
                let session = descriptor
                    .reported_session(text)
                    .filter(|id| expected_session_id.is_none_or(|assigned| assigned == id))
                    .and_then(|id| {
                        merge_session(None, Some(id)).map(protocol::SessionRef::sanitized)
                    });
                refused(reason, session)
            }
        }
    }
}

/// EAC-FR-17: the exit statuses with which the Docker CLI says that it did not
/// start the agent. 125 is a refusal of the daemon, 126 a command that could
/// not be invoked, and 127 a command that was not found.
const DOCKER_CLI_LAUNCH_STATUSES: [i32; 3] = [125, 126, 127];

/// EAC-FR-17: the reason of a container launch that the runtime refused, read
/// from a run that ended with one of [`DOCKER_CLI_LAUNCH_STATUSES`] and wrote
/// nothing on stdout. The Engine backend reports the same refusal as
/// `LaunchFailed`, so the two backends give the same failure. The reason is
/// the masked tail of stderr (EAC-FR-29), or the exit status where stderr is
/// empty. `None` for every other run, which is the agent's own result.
pub(super) fn docker_cli_launch_failure(
    outcome: &runtime::RuntimeOutcome,
    secrets: &[&str],
) -> Option<String> {
    let code = outcome.exit_code?;
    if outcome.end != RunEnd::Exited
        || !DOCKER_CLI_LAUNCH_STATUSES.contains(&code)
        || !outcome.stdout.bytes.is_empty()
    {
        return None;
    }
    Some(
        protocol::stderr_excerpt(&outcome.stderr.bytes, outcome.stderr.truncated, secrets)
            .unwrap_or_else(|| format!("the container runtime ended with exit status {code}")),
    )
}

/// EAC-FR-26, EAC-FR-QMVT: how many refusals of a removal are taken before it
/// is reported as not confirmed, and the pause before it is asked for again.
const REMOVE_ATTEMPTS: usize = 3;
const REMOVE_RETRY_PAUSE: Duration = Duration::from_millis(500);

/// EAC-FR-QMVT: how long a removal that is in progress is waited for. A
/// container that holds many files takes seconds to go.
pub(super) const REMOVE_IN_PROGRESS_BOUND: Duration = Duration::from_secs(30);

/// EAC-FR-26: remove the container, and ask again where the runtime refused.
///
/// EAC-FR-QMVT: a removal that is already in progress is not a refusal. It is
/// asked for until the container is gone or the bound ends.
pub(super) async fn remove_confirmed<S, R>(sink: &S, runtime: &R, name: &str) -> bool
where
    S: LogSink + Clone + Send + Sync + 'static,
    R: DockerRuntime + ?Sized,
{
    let mut refusals = 0;
    let mut waiting_since: Option<tokio::time::Instant> = None;
    loop {
        let refusal = match runtime.remove_container(name).await {
            Ok(runtime::ContainerRemoval::Gone) => return true,
            Ok(runtime::ContainerRemoval::InProgress) => None,
            Err(refusal) => Some(refusal),
        };
        if let Some(refusal) = refusal {
            refusals += 1;
            // The kind of refusal and no text of it: the runtime's own words
            // stay out of the log.
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent container removal was refused",
                log_fields! {
                    "container" => name,
                    "attempt" => refusals as i64,
                    "kind" => match refusal {
                        RuntimeError::LaunchFailed(_) => "refused",
                        other => other.kind(),
                    },
                },
            );
            if refusals >= REMOVE_ATTEMPTS {
                return false;
            }
        } else {
            let since = *waiting_since.get_or_insert_with(|| {
                logging::log_info(
                    sink,
                    &BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "agent container removal is in progress",
                    log_fields! { "container" => name },
                );
                tokio::time::Instant::now()
            });
            if since.elapsed() >= REMOVE_IN_PROGRESS_BOUND {
                logging::log_warn(
                    sink,
                    &BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "agent container removal did not end in its time",
                    log_fields! {
                        "container" => name,
                        "limit_ms" => REMOVE_IN_PROGRESS_BOUND.as_millis() as i64,
                    },
                );
                return false;
            }
        }
        tokio::time::sleep(REMOVE_RETRY_PAUSE).await;
    }
}

/// EAC-FR-30: the result of a resume that cannot continue its session. No
/// container was created, so there is nothing to remove and nothing left.
pub(super) fn resume_unavailable(started: Instant) -> AgentExecution {
    AgentExecution {
        process_outcome: ProcessOutcome::Terminated,
        exit_code: None,
        response: None,
        stdout: CapturedStream::default(),
        stderr: CapturedStream::default(),
        duration_ms: started.elapsed().as_millis() as u64,
        resume_unavailable: true,
        session: None,
        refusal: None,
        vendor_failure: None,
        container_removed: true,
    }
}

/// EAC-FR-GRVN / EAC-FR-25: the result of a launch that the caller cancelled
/// before its container was created, for example during the image pull.
pub(super) fn cancelled_before_launch(started: Instant) -> AgentExecution {
    AgentExecution {
        process_outcome: ProcessOutcome::Cancelled,
        exit_code: None,
        response: None,
        stdout: CapturedStream::default(),
        stderr: CapturedStream::default(),
        duration_ms: started.elapsed().as_millis() as u64,
        resume_unavailable: false,
        session: None,
        refusal: None,
        vendor_failure: None,
        container_removed: true,
    }
}

/// EAC-FR-WLOC / EAC-FR-30: the result of a resume that cannot continue its
/// session, decided before anything is spent on the turn, or `None` where the
/// launch goes on.
pub(super) fn resume_refusal<S>(
    sink: &S,
    request: &AgentExecutionRequest,
    vendor: &str,
    descriptor: &descriptor::VendorExecutionDescriptor,
    resume_session: Option<&str>,
    started: Instant,
) -> Option<AgentExecution>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    // EAC-FR-WLOC: a session of another vendor cannot be continued by the
    // resolved one, for example after the author moved a stage from one
    // CLI to another. Nothing runs, so the caller issues a fresh turn.
    let resume_vendor =
        request.task.resume.as_ref().and_then(|r| r.vendor.as_deref()).filter(|v| !v.is_empty());
    if let (Some(_), Some(recorded)) = (resume_session, resume_vendor) {
        if recorded != vendor {
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent session resumption unavailable after a vendor change",
                log_fields! {
                    "vendor" => vendor,
                    "recorded_vendor" => recorded,
                },
            );
            return Some(resume_unavailable(started));
        }
    }
    if resume_session.is_some() && !descriptor.supports_resume() {
        // EAC-FR-30: told, not silently started fresh. A caller that meant
        // to continue a session would otherwise get a turn with no memory
        // of the one before it and no way to know.
        logging::log_warn(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent session resumption unavailable",
            log_fields! { "vendor" => vendor },
        );
        return Some(resume_unavailable(started));
    }
    None
}

/// What a session that comes back says about the launch that made it.
pub(super) fn stamp_session(
    execution: &mut AgentExecution,
    vendor: &str,
    codex_auth_mode: Option<CodexAuthMode>,
) {
    // EAC-FR-IGXZ: a Codex session says which mode it ran under, whatever
    // the envelope reported, so a later resume can tell.
    if let (Some(mode), Some(session)) = (codex_auth_mode, execution.session.as_mut()) {
        session.continuation_token = Some(mode.as_str().to_string());
    }
    // EAC-FR-WLOC: every returned session names the vendor that ran it,
    // whatever the envelope reported.
    let ran = Some(vendor.to_string());
    if let Some(session) = execution.session.as_mut() {
        session.vendor = ran.clone();
    }
    if let Some(session) = execution.response.as_mut().and_then(|r| r.session.as_mut()) {
        session.vendor = ran;
    }
}

/// EAC-FR-30's last clause. One pinned vendor cannot fail a resume: asked
/// to continue a session it no longer holds, it starts a fresh one and
/// reports success (`CDX-FR-22`). The only thing that distinguishes the
/// two is the identity the run came back with, so that is what decides
/// it rather than the run's own verdict — otherwise a caller believes it
/// continued a conversation that in fact began again with no memory.
pub(super) fn note_resume<S>(
    sink: &S,
    execution: &mut AgentExecution,
    vendor: &str,
    asked: Option<&str>,
) where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let got = execution.session.as_ref().and_then(|s| s.session_id.as_deref());
    let (Some(asked), Some(got)) = (asked, got) else { return };
    if asked != got {
        logging::log_warn(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent session resumption did not continue the requested session",
            log_fields! { "vendor" => vendor },
        );
        execution.resume_unavailable = true;
    }
}
