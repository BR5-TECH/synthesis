//! Why a turn stopped, in the author's terms (`GRD-graduation.md`
//! GRD-FR-PUXO, `GXD-graduation-execution.md` GXD-FR-UZHX, GXD-FR-WJOW,
//! `GLG-graduation-loop-logging.md` GLG-FR-RLQZ).
//!
//! The executor knows how a turn ended: it timed out, it exited with a code, it
//! was terminated, or it answered in a shape nobody can read. This file keeps
//! that fact through to the run record, the detail the author reads, and the
//! structured log, so that a stopped run says what stopped it.

use super::*;
use crate::graduation::logs::{self, GraduationLogLevel, GraduationLogProducer, StructuredEvent};
use crate::tools::agent_exec::finish::human_duration;

/// What the executor reported about a stopped turn. Counts and codes only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct StopFacts {
    pub process_outcome: Option<&'static str>,
    pub duration_ms: Option<u64>,
    pub limit_ms: Option<u64>,
    pub exit_code: Option<i32>,
    /// GLG-FR-RLQZ: why the answer was refused, where it was.
    pub refusal: Option<&'static str>,
}

/// One stop: the reason recorded on the run, the sentence the author reads,
/// and the facts the structured log carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stop {
    pub reason: GraduationInterruptionReason,
    pub detail: String,
    pub facts: StopFacts,
}

impl Stop {
    /// A stop with no executor facts: a pause, a shutdown, a project change, or
    /// a cancellation whose cause was not recorded.
    pub fn of_reason(reason: GraduationInterruptionReason) -> Self {
        Self { reason, detail: detail_of(reason).to_string(), facts: StopFacts::default() }
    }

    /// GLG-FR-RLQZ: a recorded stop that won over a turn which did return. The
    /// reason and the detail are the recorded stop's, and the log keeps the
    /// facts the executor reported about the turn.
    pub fn of_reason_with(reason: GraduationInterruptionReason, facts: StopFacts) -> Self {
        Self { facts, ..Self::of_reason(reason) }
    }
}

/// GLG-FR-RLQZ: the facts the executor reported about a turn that returned.
pub(super) fn facts_of(execution: &AgentExecution, limit_ms: u64) -> StopFacts {
    StopFacts {
        process_outcome: Some(execution.process_outcome.as_str()),
        duration_ms: Some(execution.duration_ms),
        limit_ms: Some(limit_ms),
        exit_code: execution.exit_code,
        refusal: execution.refusal.as_ref().map(|r| r.as_str()),
    }
}

/// GXD-FR-UZHX / GXD-FR-WJOW: the stop a turn that ended on its own makes.
///
/// `None` for a turn that completed, which is not a stop. A turn the token
/// cancelled with no recorded cause is `retryable_failure`: the caller reads
/// the recorded cause first, so this is the fallback for that case alone.
pub(super) fn stop_of_execution(execution: &AgentExecution, limit_ms: u64) -> Option<Stop> {
    let facts = facts_of(execution, limit_ms);
    // GXD-FR-WJOW: the vendor's own failure message where the result carries
    // one (EAC-FR-KBVA), which the executor masked.
    let vendor_report = execution
        .vendor_failure
        .as_deref()
        .map(|message| format!(" The agent CLI reported: {message}"))
        .unwrap_or_default();
    let (reason, detail) = match execution.process_outcome {
        ProcessOutcome::Completed => return None,
        ProcessOutcome::Timeout => (
            GraduationInterruptionReason::ExecutionTimeout,
            format!(
                "The agent turn ran for {} and reached the stage time limit of {}, so the application stopped it.",
                human_duration(execution.duration_ms),
                human_duration(limit_ms)
            ),
        ),
        ProcessOutcome::NonZeroExit => (
            GraduationInterruptionReason::AgentExited,
            match execution.exit_code {
                Some(code) => format!(
                    "The agent process stopped with exit code {code} before it gave an answer.{vendor_report}"
                ),
                None => {
                    format!("The agent process stopped before it gave an answer.{vendor_report}")
                }
            },
        ),
        ProcessOutcome::Terminated => (
            GraduationInterruptionReason::AgentTerminated,
            format!(
                "The agent process was stopped from outside the application after {}.",
                human_duration(execution.duration_ms)
            ),
        ),
        ProcessOutcome::InvalidStructuredOutput => (
            GraduationInterruptionReason::UnreadableAnswer,
            match execution.refusal {
                // GXD-FR-WJOW: the fixed words of the refusal, and no agent
                // text. Then the vendor's own failure message.
                Some(refusal) => format!(
                    "The agent finished, but its answer was not in a shape this application can read: {}.{vendor_report}",
                    refusal.sentence(),
                ),
                None => format!(
                    "The agent finished, but its answer was not in a shape this application can read.{vendor_report}"
                ),
            },
        ),
        ProcessOutcome::Cancelled => (
            GraduationInterruptionReason::RetryableFailure,
            detail_of(GraduationInterruptionReason::RetryableFailure).to_string(),
        ),
    };
    Some(Stop { reason, detail, facts })
}

/// GXD-FR-QUCP: the longest runtime message a detail carries, in characters.
const RUNTIME_MESSAGE_LIMIT: usize = 300;

/// GXD-FR-QUCP: the sentence that gives the sandbox runtime's own message, on
/// one line and cut to [`RUNTIME_MESSAGE_LIMIT`] characters. A control
/// character, as a terminal colour code has, is left out. Empty where the
/// runtime gave no message.
fn runtime_report(message: &str) -> String {
    let line = message
        .split_whitespace()
        .map(|word| word.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if line.is_empty() {
        return String::new();
    }
    let cut: String = line.chars().take(RUNTIME_MESSAGE_LIMIT).collect();
    format!(" The sandbox runtime reported: {cut}")
}

/// GXD-FR-WJOW: a turn that could not be launched. The sentence names the kind
/// of error and nothing of its text; the full error goes to the application log.
/// A sandbox failure also gives the runtime's own message (GXD-FR-QUCP).
pub(super) fn stop_of_launch_error(error: &AgentExecutionError, limit_ms: u64) -> Stop {
    // GBX-FR-BFVX: an exchange failure after the turn rests the run with its
    // own reason, and the detail names the outcome code and its correction.
    if let AgentExecutionError::ExchangeFailed(failure) = error {
        return Stop {
            reason: GraduationInterruptionReason::ExchangeFailed,
            detail: exchange_detail(&failure.code, failure.message.as_deref()),
            facts: StopFacts {
                process_outcome: None,
                duration_ms: None,
                limit_ms: Some(limit_ms),
                exit_code: None,
                refusal: None,
            },
        };
    }
    // GXD-FR-UZHX: the one sentence that names a path. The path is the author's
    // own Docker-in-Docker setting, never a credential or user content.
    let socket_detail;
    let detail = match error {
        AgentExecutionError::DockerSocketUnavailable(path) => {
            socket_detail = format!(
                "The Docker socket is not available at {path}. Start Docker or restore the socket at that path, or correct the Docker-in-Docker socket path in Project settings, in the Docker section. Then use Continue."
            );
            socket_detail.as_str()
        }
        // GXD-FR-QUCP: the sandbox cause in words, then the runtime's own
        // message on one line, which tells the author which fault to correct.
        AgentExecutionError::SandboxLaunchFailed(failure) => {
            // GXD-FR-QUCP / EAC-FR-ZPTA: the daemon in the VM is corrected in
            // the project's image or in Project settings, never in the run.
            // GXD-FR-RRXB / EAC-FR-FNMI: Docker on this machine did not answer
            // for an image that the project builds, so the author starts it.
            use crate::tools::agent_exec::sandbox::SandboxFailureCause as Cause;
            let correction = match failure.cause {
                Cause::DockerDaemonUnavailable => {
                    "Add dockerd to the project's image, or select No isolation for Docker-in-Docker in Project settings, in the Docker section."
                }
                Cause::DockerBackendUnavailable => "Start Docker.",
                _ => "Correct the cause, or choose None in Global settings, in the Isolation section.",
            };
            socket_detail = format!(
                "The Microsandbox VM could not start: {}. {correction} Then use Continue.{}",
                failure.cause.sentence(),
                runtime_report(&failure.message)
            );
            socket_detail.as_str()
        }
        // GXD-FR-ZPYN: the dev container's cause in words, then the CLI's line.
        AgentExecutionError::DevcontainerLaunchFailed(failure) => {
            socket_detail = devcontainer_detail(failure);
            socket_detail.as_str()
        }
        AgentExecutionError::IntegrationUnresolved(_) => {
            "The project has no agentic integration to run the turn with. Choose one in Project settings."
        }
        AgentExecutionError::UnsupportedIntegration(_) => {
            "The project's agentic integration cannot run implementation turns."
        }
        AgentExecutionError::CredentialUnavailable(code) => credential_detail(code),
        AgentExecutionError::ExecutionDirectoryInvalid(_) => {
            "The run's working directory could not be used."
        }
        AgentExecutionError::RequestTooLarge(_) => {
            "The task of this turn is larger than the executor accepts."
        }
        AgentExecutionError::TaskInvalid(_) => "The task of this turn is not valid.",
        AgentExecutionError::RuntimeUnavailable => "Docker is not available on this machine.",
        AgentExecutionError::ImageUnavailable(_) => {
            "The agent's container image could not be found or pulled."
        }
        AgentExecutionError::LaunchFailed(_) => "The agent's container could not be started.",
        AgentExecutionError::VendorImageUnresolved(_) => {
            "The project names no container image for its agent. Set one in Project settings, in the Docker section."
        }
        AgentExecutionError::SessionStateUnavailable(_) => {
            "The agent's session directory could not be prepared."
        }
        AgentExecutionError::SupplementaryMountInvalid(_) => {
            "A file this turn needs could not be mounted."
        }
        AgentExecutionError::RepositoryMaskingUnavailable(_) => {
            "The repository metadata could not be hidden from the agent."
        }
        AgentExecutionError::DurableOutputFailed(_) => {
            "The run's log could not be written, so the turn was stopped."
        }
        // GXD-FR-FAIZ: the cause of a protocol turn that did not reach its
        // first prompt, and its correction.
        AgentExecutionError::ProtocolLaunchFailed(failure) => {
            socket_detail = protocol_launch_detail(failure);
            socket_detail.as_str()
        }
        AgentExecutionError::ExchangeFailed(_) => "The exchange branch failed.",
        // REX-FR-REST: the machine's own sentence, which holds no secret.
        AgentExecutionError::RemoteFailed(failure) => {
            socket_detail = failure.message.clone();
            socket_detail.as_str()
        }
    };
    Stop {
        reason: match error {
            AgentExecutionError::RemoteFailed(_) => GraduationInterruptionReason::RemoteFailed,
            _ => GraduationInterruptionReason::LaunchFailed,
        },
        detail: detail.to_string(),
        facts: StopFacts {
            process_outcome: None,
            duration_ms: None,
            limit_ms: Some(limit_ms),
            exit_code: None,
            refusal: None,
        },
    }
}

/// GXD-FR-WTPM: the cause of a `CredentialUnavailable` (AIC-FR-30) and its
/// correction. The value is a typed code and never a credential; a code with
/// no sentence of its own gets the general one.
fn credential_detail(code: &str) -> &'static str {
    match code {
        crate::agentic::ERR_TOKEN_MISSING => {
            "The project's agentic integration has no stored token. Add one in Global settings, in the Agentic AI section. Then use Continue."
        }
        crate::agentic::ERR_KEYCHAIN_UNAVAILABLE => {
            "The system keychain is not available, so the credential of the project's agentic integration could not be read. Make the keychain available, then use Continue."
        }
        crate::agentic::ERR_REGISTRY_UNAVAILABLE => {
            "The settings of the project's agentic integration cannot be read. Check the integration in Global settings, in the Agentic AI section. Then use Continue."
        }
        crate::agentic::ERR_CODEX_CONFIG_MISSING => {
            "Codex is not signed in on this machine. Run codex login in a terminal, then use Continue."
        }
        _ => "The credential of the project's agentic integration was not available.",
    }
}

/// The name of a launch error's kind, for the application log. A credential
/// error's text is not logged, because it comes from the credential path.
pub(super) fn launch_error_kind(error: &AgentExecutionError) -> &'static str {
    match error {
        AgentExecutionError::IntegrationUnresolved(_) => "integration_unresolved",
        AgentExecutionError::UnsupportedIntegration(_) => "unsupported_integration",
        AgentExecutionError::CredentialUnavailable(_) => "credential_unavailable",
        AgentExecutionError::ExecutionDirectoryInvalid(_) => "execution_directory_invalid",
        AgentExecutionError::RequestTooLarge(_) => "request_too_large",
        AgentExecutionError::TaskInvalid(_) => "task_invalid",
        AgentExecutionError::RuntimeUnavailable => "runtime_unavailable",
        AgentExecutionError::ImageUnavailable(_) => "image_unavailable",
        AgentExecutionError::LaunchFailed(_) => "launch_failed",
        AgentExecutionError::DockerSocketUnavailable(_) => "docker_socket_unavailable",
        AgentExecutionError::VendorImageUnresolved(_) => "vendor_image_unresolved",
        AgentExecutionError::SessionStateUnavailable(_) => "session_state_unavailable",
        AgentExecutionError::SupplementaryMountInvalid(_) => "supplementary_mount_invalid",
        AgentExecutionError::RepositoryMaskingUnavailable(_) => "repository_masking_unavailable",
        AgentExecutionError::DurableOutputFailed(_) => "durable_output_failed",
        AgentExecutionError::SandboxLaunchFailed(_) => "sandbox_launch_failed",
        AgentExecutionError::DevcontainerLaunchFailed(_) => "devcontainer_launch_failed",
        AgentExecutionError::ProtocolLaunchFailed(_) => "protocol_launch_failed",
        AgentExecutionError::ExchangeFailed(_) => "exchange_failed",
        AgentExecutionError::RemoteFailed(failure) => failure.code,
    }
}

/// GBX-FR-BFVX, GBX-FR-NOQC: the detail of an exchange failure after the
/// turn: the outcome code, its correction, and the remote's line.
pub(super) fn exchange_detail(code: &str, message: Option<&str>) -> String {
    let cause = match code {
        crate::git_exchange::ERR_FETCH_FAILED => {
            "The exchange branch could not be fetched from the project remote. Check the connection and the GitHub token of the project"
        }
        crate::git_exchange::ERR_DIVERGED => {
            "The agent rewrote the history of the exchange branch, so its work was not applied. Make sure that the agent pushes commits on top of the snapshot"
        }
        crate::git_exchange::ERR_BRANCH_MISSING => {
            "The exchange branch is no longer on the project remote, so the agent's work was not applied. Make sure that nothing deletes the branch while a run works"
        }
        crate::git_exchange::ERR_LOCAL_FAILED => {
            "The agent's work could not be written to the working copy. Make sure that nothing changes the working copy while a run works"
        }
        _ => "The git branch exchange failed after the turn. Check the project remote and its GitHub token",
    };
    let reported = message
        .map(runtime_report)
        .unwrap_or_default()
        .replace("The sandbox runtime reported:", "The remote reported:");
    format!("{cause} ({code}). Then use Continue.{reported}")
}

/// GXD-FR-FAIZ: the detail of a protocol turn that failed before its first
/// prompt. The code is typed; only an image failure adds the runtime's line.
pub(super) fn protocol_launch_detail(
    failure: &crate::tools::agent_exec::ProtocolLaunchFailure,
) -> String {
    let code = failure.code.as_str();
    let cause = if code.starts_with(crate::tls::ERR_TLS_UNTRUSTED) {
        "The protocol agent has a certificate that this machine does not trust. Trust the certificate in Global settings, in the Protocol backends part of the Agentic AI section, or correct the backend's address."
    } else {
        match code {
            "unreachable" | "timed_out" => {
                "The protocol agent could not be reached. Start the agent, or correct the backend's address in Global settings, in the Protocol backends part of the Agentic AI section."
            }
            "rejected" => {
                "The protocol agent refused the credential. Replace the backend's token in Global settings, in the Protocol backends part of the Agentic AI section."
            }
            "protocol_version_unsupported" => {
                "The protocol agent speaks an unsupported protocol version. Update the agent, or choose another backend for this stage."
            }
            "image_unavailable" => {
                "The container image of the protocol agent cannot start. Correct the image of the backend in Global settings, in the Protocol backends part of the Agentic AI section."
            }
            "protocol_error" => {
                "The protocol agent sent a message that does not follow the protocol. Check the agent, or choose another backend for this stage."
            }
            "exchange_failed" => {
                "The exchange branch of the protocol agent failed. Correct the cause in the repository."
            }
            crate::git_exchange::ERR_NO_REMOTE => {
                "The project has no GitHub remote named origin for the exchange branch (exchange_no_remote). Add the remote, or choose a backend that does not use the git branch exchange."
            }
            crate::git_exchange::ERR_NO_TOKEN => {
                "No GitHub token resolves for the host of the project's origin remote (exchange_no_token). Select a token for the project in Project settings."
            }
            crate::git_exchange::ERR_PUSH_REJECTED => {
                "The project remote refused the push of the exchange branch (exchange_push_rejected). Check that the GitHub token of the project can write to the repository."
            }
            crate::git_exchange::ERR_LOCAL_FAILED => {
                "The snapshot of the working copy could not be made (exchange_local_failed). Check the repository of the run."
            }
            crate::tools::agent_exec::exchange_turn::ERR_EXCHANGE_UNAVAILABLE => {
                "This turn has no run whose exchange branch it can use (exchange_unavailable). Choose a backend that does not use the git branch exchange for this stage."
            }
            "agent_error" => {
                "The protocol agent refused the task with an error. Check the agent, or choose another backend for this stage."
            }
            _ => {
                "The protocol agent backend cannot be used. Verify the backend in Global settings, in the Protocol backends part of the Agentic AI section."
            }
        }
    };
    let reported = failure
        .message
        .as_deref()
        .map(runtime_report)
        .unwrap_or_default()
        .replace("The sandbox runtime reported:", "The container runtime reported:");
    format!("{cause} Then use Continue.{reported}")
}

/// GXD-FR-ZPYN: the detail of a dev container that could not start or that
/// does not hold the agent CLI.
fn devcontainer_detail(failure: &crate::tools::agent_exec::DevcontainerFailure) -> String {
    use crate::tools::agent_exec::DevcontainerFailure;
    match failure {
        DevcontainerFailure::StartFailed(message) => {
            let line: String = message
                .split_whitespace()
                .map(|word| word.chars().filter(|c| !c.is_control()).collect::<String>())
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(RUNTIME_MESSAGE_LIMIT)
                .collect();
            let reported =
                if line.is_empty() { String::new() } else { format!(" The dev container CLI reported: {line}") };
            format!(
                "The dev container could not start. Correct the cause, or choose Vendor images in Project settings, in the Docker section. Then use Continue.{reported}"
            )
        }
        DevcontainerFailure::AgentCliMissing(cli) => format!(
            "The dev container does not hold the agent CLI `{cli}`. Add it in Project settings, in the Docker section, and build the dev container again. Then use Continue."
        ),
    }
}

/// The full text of a launch error for the application log, or `None` where
/// the text may carry credential material.
pub(super) fn launch_error_text(error: &AgentExecutionError) -> Option<String> {
    match error {
        // REX-FR-SXUK: the sentence can hold output of the machine, which is
        // for the author and not for the log. The kind holds the code.
        AgentExecutionError::CredentialUnavailable(_) | AgentExecutionError::RemoteFailed(_) => {
            None
        }
        other => Some(format!("{other:?}")),
    }
}

/// What the author is told about a stop that carries no executor facts.
pub(super) fn detail_of(reason: GraduationInterruptionReason) -> &'static str {
    match reason {
        GraduationInterruptionReason::AuthorPause => "You paused this run.",
        GraduationInterruptionReason::ExecutionAbandoned => {
            "The application stopped while this run was working."
        }
        GraduationInterruptionReason::ApplicationShutdown => {
            "The application closed while this run was working."
        }
        GraduationInterruptionReason::ProjectChanged => {
            "The project changed while this run was working."
        }
        GraduationInterruptionReason::LogPersistenceFailed => {
            "The run's log could not be written, so the turn was stopped."
        }
        _ => "The run was stopped before the turn finished.",
    }
}

/// GXD-FR-WJOW: the detail a stop rests the run with, once the turn's work is
/// settled. A turn that could not launch ran nothing, so its detail stays the
/// one sentence for its error kind.
pub(super) fn settled_detail(stop: &Stop, committed: Option<bool>) -> String {
    if matches!(
        stop.reason,
        GraduationInterruptionReason::LaunchFailed
            | GraduationInterruptionReason::ExchangeFailed
            | GraduationInterruptionReason::RemoteFailed
    ) {
        return stop.detail.clone();
    }
    format!("{} {}", stop.detail, committed_sentence(committed))
}

/// GXD-FR-WJOW: the sentence that says what became of the turn's work.
pub(super) fn committed_sentence(committed: Option<bool>) -> &'static str {
    match committed {
        Some(true) => "What the turn wrote is committed as an abandoned turn.",
        Some(false) => "The turn changed nothing, so nothing was committed.",
        None => "What the turn wrote is not committed.",
    }
}

/// GLG-FR-RLQZ: the one `run interrupted` record a stopped turn appends.
///
/// `false` means the record could not be stored, and the run already rests on
/// `log_persistence_failed` (GRD-FR-IKVE).
#[must_use]
pub(super) fn note_interrupted<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    stop: &Stop,
) -> bool {
    let level =
        if stop.reason.is_failure() { GraduationLogLevel::Error } else { GraduationLogLevel::Info };
    let mut event = StructuredEvent::new(GraduationLogProducer::StageTransition, "run interrupted")
        .at_level(level)
        .leaving(run.observability.current_stage)
        .with("reason", stop.reason.as_str());
    if let Some(outcome) = stop.facts.process_outcome {
        event = event.with("process_outcome", outcome);
    }
    if let Some(duration) = stop.facts.duration_ms {
        event = event.with("duration_ms", duration);
    }
    if let Some(limit) = stop.facts.limit_ms {
        event = event.with("limit_ms", limit);
    }
    if let Some(code) = stop.facts.exit_code {
        event = event.with("exit_code", code);
    }
    if let Some(refusal) = stop.facts.refusal {
        event = event.with("refusal", refusal);
    }
    logs::emit(app, run, event)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::agent_exec::runtime::CapturedStream;
    use crate::tools::agent_exec::sandbox::{SandboxFailure, SandboxFailureCause};

    fn execution(
        outcome: ProcessOutcome,
        exit_code: Option<i32>,
        duration_ms: u64,
    ) -> AgentExecution {
        AgentExecution {
            process_outcome: outcome,
            exit_code,
            response: None,
            stdout: CapturedStream::default(),
            stderr: CapturedStream::default(),
            duration_ms,
            resume_unavailable: false,
            refusal: None,
            vendor_failure: None,
            session: None,
            container_removed: true,
        }
    }

    const TWO_HOURS: u64 = 2 * 60 * 60 * 1000;

    // GXD-FR-UZHX / GXD-FR-WJOW: a timed-out turn names the time it ran and
    // the limit it reached, and carries both into the log facts.
    #[test]
    fn a_timeout_names_the_elapsed_time_and_the_limit() {
        let stop = stop_of_execution(
            &execution(ProcessOutcome::Timeout, None, TWO_HOURS + 2_000),
            TWO_HOURS,
        )
        .expect("a timeout is a stop");
        assert_eq!(stop.reason, GraduationInterruptionReason::ExecutionTimeout);
        assert_eq!(
            stop.detail,
            "The agent turn ran for 2 h and reached the stage time limit of 2 h, so the application stopped it."
        );
        assert_eq!(stop.facts.process_outcome, Some("timeout"));
        assert_eq!(stop.facts.duration_ms, Some(TWO_HOURS + 2_000));
        assert_eq!(stop.facts.limit_ms, Some(TWO_HOURS));
        assert_eq!(stop.facts.exit_code, None);
    }

    // GXD-FR-UZHX / GXD-FR-WJOW: a non-zero exit names its exit code.
    #[test]
    fn a_non_zero_exit_names_the_exit_code() {
        let stop =
            stop_of_execution(&execution(ProcessOutcome::NonZeroExit, Some(137), 5_000), TWO_HOURS)
                .expect("an exit is a stop");
        assert_eq!(stop.reason, GraduationInterruptionReason::AgentExited);
        assert!(stop.detail.contains("exit code 137"), "{}", stop.detail);
        assert_eq!(stop.facts.exit_code, Some(137));
        assert_eq!(stop.facts.process_outcome, Some("non_zero_exit"));
    }

    // GXD-FR-WJOW / EAC-FR-KBVA: a non-zero exit ends with the vendor's
    // failure message where the result carries one.
    #[test]
    fn a_non_zero_exit_appends_the_vendor_failure() {
        let failed = AgentExecution {
            vendor_failure: Some("stream disconnected".to_string()),
            ..execution(ProcessOutcome::NonZeroExit, Some(1), 5_000)
        };
        let stop = stop_of_execution(&failed, TWO_HOURS).expect("a stop");
        assert_eq!(
            stop.detail,
            "The agent process stopped with exit code 1 before it gave an answer. The agent CLI reported: stream disconnected"
        );
        let no_code = AgentExecution { exit_code: None, ..failed.clone() };
        let stop = stop_of_execution(&no_code, TWO_HOURS).expect("a stop");
        assert_eq!(
            stop.detail,
            "The agent process stopped before it gave an answer. The agent CLI reported: stream disconnected"
        );
    }

    // GXD-FR-UZHX: an exit with no code still names the cause.
    #[test]
    fn a_non_zero_exit_without_a_code_still_says_the_process_stopped() {
        let stop =
            stop_of_execution(&execution(ProcessOutcome::NonZeroExit, None, 5_000), TWO_HOURS)
                .expect("an exit is a stop");
        assert_eq!(stop.reason, GraduationInterruptionReason::AgentExited);
        assert_eq!(stop.detail, "The agent process stopped before it gave an answer.");
    }

    // GXD-FR-UZHX: termination and an unreadable answer each have their own reason.
    #[test]
    fn termination_and_an_unreadable_answer_have_their_own_reasons() {
        let terminated =
            stop_of_execution(&execution(ProcessOutcome::Terminated, None, 90_000), TWO_HOURS)
                .expect("a termination is a stop");
        assert_eq!(terminated.reason, GraduationInterruptionReason::AgentTerminated);
        assert!(terminated.detail.contains("after 1 min 30 s"), "{}", terminated.detail);
        let unreadable = stop_of_execution(
            &execution(ProcessOutcome::InvalidStructuredOutput, Some(0), 1_000),
            TWO_HOURS,
        )
        .expect("an unreadable answer is a stop");
        assert_eq!(unreadable.reason, GraduationInterruptionReason::UnreadableAnswer);
    }

    // GXD-FR-WJOW / EAC-FR-KBVA: an unreadable answer gives the fixed words
    // of its refusal, then the vendor's failure message where there is one.
    #[test]
    fn an_unreadable_answer_appends_the_vendor_failure() {
        use crate::tools::agent_exec::protocol::EnvelopeInvalid;
        let failed = AgentExecution {
            refusal: Some(EnvelopeInvalid::VendorRunFailed),
            vendor_failure: Some("usage limit reached".to_string()),
            ..execution(ProcessOutcome::InvalidStructuredOutput, Some(0), 1_000)
        };
        let stop = stop_of_execution(&failed, TWO_HOURS).expect("a stop");
        assert_eq!(
            stop.detail,
            format!(
                "The agent finished, but its answer was not in a shape this application can read: {}. The agent CLI reported: usage limit reached",
                EnvelopeInvalid::VendorRunFailed.sentence()
            )
        );

        let silent = AgentExecution { vendor_failure: None, ..failed };
        let stop = stop_of_execution(&silent, TWO_HOURS).expect("a stop");
        assert!(stop
            .detail
            .ends_with(&format!("{}.", EnvelopeInvalid::VendorRunFailed.sentence())));
    }

    // GRD-FR-PUXO: a cancellation with no recorded cause is the one stop that
    // stays `retryable_failure`; a completed turn is no stop at all.
    #[test]
    fn a_cancellation_without_a_cause_stays_retryable_and_a_completion_is_no_stop() {
        let cancelled =
            stop_of_execution(&execution(ProcessOutcome::Cancelled, None, 1_000), TWO_HOURS)
                .expect("a cancellation is a stop");
        assert_eq!(cancelled.reason, GraduationInterruptionReason::RetryableFailure);
        assert!(stop_of_execution(
            &execution(ProcessOutcome::Completed, Some(0), 1_000),
            TWO_HOURS
        )
        .is_none());
    }

    // GXD-FR-UZHX, EAC-FR-HWQN: a missing Docker socket rests the run as a
    // launch that failed, and its detail names the path and the action.
    #[test]
    fn a_missing_docker_socket_rests_launch_failed_with_a_detail_naming_the_path() {
        let error = AgentExecutionError::DockerSocketUnavailable("/run/x/docker.sock".to_string());
        let stop = stop_of_launch_error(&error, TWO_HOURS);
        assert_eq!(stop.reason, GraduationInterruptionReason::LaunchFailed);
        assert!(stop.detail.contains("/run/x/docker.sock"), "{}", stop.detail);
        assert!(stop.detail.contains("Project settings"), "{}", stop.detail);
        assert!(stop.detail.contains("Continue"), "{}", stop.detail);
        assert_eq!(launch_error_kind(&error), "docker_socket_unavailable");
        assert_eq!(settled_detail(&stop, Some(false)), stop.detail, "a launch detail stays whole");
    }

    fn sandbox_failure(cause: SandboxFailureCause, message: &str) -> AgentExecutionError {
        AgentExecutionError::SandboxLaunchFailed(SandboxFailure {
            cause,
            message: message.to_string(),
        })
    }

    // GXD-FR-QUCP, EAC-FR-NCSA: each new cause names its fault in words, apart
    // from the Docker export, and the detail then gives the runtime's message.
    #[test]
    fn a_sandbox_detail_names_the_cause_and_the_runtime_message() {
        let catalog = stop_of_launch_error(
            &sandbox_failure(
                SandboxFailureCause::RuntimeCatalogFailed,
                "image error: database error: file is not a database",
            ),
            TWO_HOURS,
        );
        assert_eq!(catalog.reason, GraduationInterruptionReason::LaunchFailed);
        assert_eq!(
            catalog.detail,
            "The Microsandbox VM could not start: the sandbox runtime could not read its own catalog. Correct the cause, or choose None in Global settings, in the Isolation section. Then use Continue. The sandbox runtime reported: image error: database error: file is not a database"
        );
        let load = stop_of_launch_error(
            &sandbox_failure(SandboxFailureCause::ImageLoadFailed, "layer missing"),
            TWO_HOURS,
        );
        assert!(
            load.detail.starts_with(
                "The Microsandbox VM could not start: the sandbox runtime could not load the image."
            ),
            "{}",
            load.detail
        );
        assert!(!load.detail.contains("exported from Docker"), "{}", load.detail);
        assert_eq!(settled_detail(&load, Some(false)), load.detail, "a launch detail stays whole");
    }

    // GXD-FR-QUCP, EAC-FR-ZPTA: a Docker daemon that is not available in the
    // VM tells the author to add dockerd to the image or to select No
    // isolation in Project settings, and to use Continue. It names no Global
    // settings control.
    #[test]
    fn a_daemon_detail_names_the_project_corrections() {
        let stop = stop_of_launch_error(
            &sandbox_failure(
                SandboxFailureCause::DockerDaemonUnavailable,
                "dockerd is not in the image (exit 127)",
            ),
            TWO_HOURS,
        );
        assert_eq!(stop.reason, GraduationInterruptionReason::LaunchFailed);
        assert_eq!(
            stop.detail,
            "The Microsandbox VM could not start: the Docker daemon in the VM is not available. Add dockerd to the project's image, or select No isolation for Docker-in-Docker in Project settings, in the Docker section. Then use Continue. The sandbox runtime reported: dockerd is not in the image (exit 127)"
        );
    }

    // GXD-FR-RRXB, EAC-FR-FNMI: a Docker backend that does not answer for the
    // project's image tells the author to start Docker and to use Continue. It
    // names no Global settings control.
    #[test]
    fn a_silent_docker_backend_detail_tells_the_author_to_start_docker() {
        let stop = stop_of_launch_error(
            &sandbox_failure(
                SandboxFailureCause::DockerBackendUnavailable,
                "Cannot connect to the Docker daemon",
            ),
            TWO_HOURS,
        );
        assert_eq!(stop.reason, GraduationInterruptionReason::LaunchFailed);
        assert_eq!(
            stop.detail,
            "The Microsandbox VM could not start: Docker did not answer, so the project's image could not be read. Start Docker. Then use Continue. The sandbox runtime reported: Cannot connect to the Docker daemon"
        );
        assert!(!stop.detail.contains("Global settings"), "{}", stop.detail);
    }

    // GXD-FR-QUCP: the runtime's message is put on one line, with no control
    // character, and cut to 300 characters. A message with no text adds
    // nothing.
    #[test]
    fn the_runtime_message_is_one_line_of_at_most_300_characters() {
        let long = format!("first line\n\tsecond   line {}", "é".repeat(400));
        let stop = stop_of_launch_error(
            &sandbox_failure(SandboxFailureCause::BootFailed, &long),
            TWO_HOURS,
        );
        let (_, reported) =
            stop.detail.split_once("The sandbox runtime reported: ").expect("the message");
        assert!(!stop.detail.contains('\n') && !stop.detail.contains('\t'), "{}", stop.detail);
        assert!(reported.starts_with("first line second line é"), "{reported}");
        assert_eq!(reported.chars().count(), RUNTIME_MESSAGE_LIMIT);

        let exact = "x".repeat(RUNTIME_MESSAGE_LIMIT);
        let whole = stop_of_launch_error(
            &sandbox_failure(SandboxFailureCause::BootFailed, &exact),
            TWO_HOURS,
        );
        assert!(whole.detail.ends_with(&format!("reported: {exact}")), "{}", whole.detail);

        let coloured = stop_of_launch_error(
            &sandbox_failure(SandboxFailureCause::BootFailed, "\u{1b}[31mfailed\u{1b}[0m \u{7}"),
            TWO_HOURS,
        );
        assert!(coloured.detail.ends_with("reported: [31mfailed[0m"), "{}", coloured.detail);
        assert!(!coloured.detail.chars().any(char::is_control), "{}", coloured.detail);

        let silent = stop_of_launch_error(
            &sandbox_failure(SandboxFailureCause::BootFailed, " \n "),
            TWO_HOURS,
        );
        assert!(silent.detail.ends_with("Then use Continue."), "{}", silent.detail);
    }

    // GXD-FR-WJOW: a launch error gives one sentence for its kind and none of
    // its text, and the credential error's text is not logged either.
    #[test]
    fn a_launch_error_gives_a_sentence_for_its_kind_and_none_of_its_text() {
        let error = AgentExecutionError::LaunchFailed("docker: /secret/path refused".to_string());
        let stop = stop_of_launch_error(&error, TWO_HOURS);
        assert_eq!(stop.reason, GraduationInterruptionReason::LaunchFailed);
        assert_eq!(stop.detail, "The agent's container could not be started.");
        assert!(!stop.detail.contains("/secret/path"));
        assert_eq!(launch_error_kind(&error), "launch_failed");
        assert!(launch_error_text(&error).is_some());
        let credential = AgentExecutionError::CredentialUnavailable("token abc".to_string());
        assert!(launch_error_text(&credential).is_none());
        assert!(!stop_of_launch_error(&credential, TWO_HOURS).detail.contains("abc"));
    }

    // GXD-FR-WTPM: a credential stop names its cause and the correction, and a
    // code with no sentence of its own gets the general one.
    #[test]
    fn a_credential_stop_names_its_cause_and_the_correction() {
        let detail = |code: &str| {
            stop_of_launch_error(
                &AgentExecutionError::CredentialUnavailable(code.to_string()),
                TWO_HOURS,
            )
            .detail
        };
        let missing = detail(crate::agentic::ERR_TOKEN_MISSING);
        assert!(missing.contains("no stored token"), "{missing}");
        assert!(missing.contains("Global settings"), "{missing}");
        let keychain = detail(crate::agentic::ERR_KEYCHAIN_UNAVAILABLE);
        assert!(keychain.contains("system keychain is not available"), "{keychain}");
        let registry = detail(crate::agentic::ERR_REGISTRY_UNAVAILABLE);
        assert!(registry.contains("settings of the project's agentic integration cannot be read"));
        let codex = detail(crate::agentic::ERR_CODEX_CONFIG_MISSING);
        assert!(codex.contains("codex login"), "{codex}");
        assert_eq!(
            detail(crate::agentic::ERR_NOT_AN_EXECUTABLE_CLI),
            "The credential of the project's agentic integration was not available."
        );
        assert_eq!(
            detail("something else"),
            "The credential of the project's agentic integration was not available."
        );
    }

    // GRD-FR-PUXO: a record written with `retryable_failure` still loads, and
    // every reason keeps the name the store and the frontend read.
    #[test]
    fn every_reason_round_trips_under_its_stored_name() {
        use GraduationInterruptionReason::*;
        let stored: crate::graduation::GraduationInterruption =
            serde_json::from_value(serde_json::json!({
                "reason": "retryable_failure",
                "at": "2026-10-03T22:02:36Z",
                "detail": "The run was stopped before the turn finished.",
                "streamReleased": true
            }))
            .expect("a stored record with the legacy reason loads");
        assert_eq!(stored.reason, RetryableFailure);
        for reason in [
            AuthorPause,
            ApplicationShutdown,
            ProjectChanged,
            RetryableFailure,
            LogPersistenceFailed,
            ExecutionAbandoned,
            ExecutionTimeout,
            AgentExited,
            AgentTerminated,
            UnreadableAnswer,
            LaunchFailed,
        ] {
            let value = serde_json::to_value(reason).expect("a reason serialises");
            assert_eq!(value, serde_json::json!(reason.as_str()));
            let back: GraduationInterruptionReason =
                serde_json::from_value(value).expect("a reason deserialises");
            assert_eq!(back, reason);
        }
    }

    // GRU-FR-BLSS / GLG-FR-RLQZ: only a pause, a shutdown and a project change
    // are stops the author or the application made on purpose.
    #[test]
    fn only_deliberate_stops_are_not_failures() {
        use GraduationInterruptionReason::*;
        for reason in [AuthorPause, ApplicationShutdown, ProjectChanged] {
            assert!(!reason.is_failure(), "{reason:?}");
        }
        for reason in [
            RetryableFailure,
            LogPersistenceFailed,
            ExecutionAbandoned,
            ExecutionTimeout,
            AgentExited,
            AgentTerminated,
            UnreadableAnswer,
            LaunchFailed,
        ] {
            assert!(reason.is_failure(), "{reason:?}");
        }
    }

    // GXD-FR-ZPYN: a dev container that cannot start rests `launch_failed`
    // with a one-line detail that gives the CLI's line, cut to its limit.
    #[test]
    fn a_dev_container_start_failure_has_a_one_line_detail() {
        use crate::tools::agent_exec::DevcontainerFailure;
        let message = format!("first\n\u{7}{}", "x".repeat(1000));
        let error = AgentExecutionError::DevcontainerLaunchFailed(
            DevcontainerFailure::StartFailed(message),
        );
        let stop = stop_of_launch_error(&error, TWO_HOURS);
        assert_eq!(stop.reason, GraduationInterruptionReason::LaunchFailed);
        assert!(!stop.detail.contains('\n'), "{}", stop.detail);
        assert!(stop.detail.starts_with("The dev container could not start."), "{}", stop.detail);
        assert!(stop.detail.contains("The dev container CLI reported: first x"), "{}", stop.detail);
        assert!(!stop.detail.contains("sandbox"), "{}", stop.detail);
        let reported = stop.detail.split("reported: ").nth(1).unwrap();
        assert_eq!(reported.chars().count(), RUNTIME_MESSAGE_LIMIT);
        assert_eq!(launch_error_kind(&error), "devcontainer_launch_failed");
    }

    // GXD-FR-ZPYN: a dev container that lacks the CLI names it and the place
    // where the author adds it.
    #[test]
    fn a_missing_agent_cli_names_the_cli_and_the_correction() {
        use crate::tools::agent_exec::DevcontainerFailure;
        let error = AgentExecutionError::DevcontainerLaunchFailed(
            DevcontainerFailure::AgentCliMissing("claude".into()),
        );
        let stop = stop_of_launch_error(&error, TWO_HOURS);
        assert_eq!(stop.reason, GraduationInterruptionReason::LaunchFailed);
        assert!(stop.detail.contains("`claude`"), "{}", stop.detail);
        assert!(stop.detail.contains("Project settings, in the Docker section"), "{}", stop.detail);
        assert!(stop.detail.contains("Continue"), "{}", stop.detail);
    }
}

#[cfg(test)]
mod exchange_tests;

#[cfg(test)]
mod protocol_launch_tests {
    use super::*;
    use crate::tools::agent_exec::ProtocolLaunchFailure;

    fn detail(code: &str, message: Option<&str>) -> String {
        protocol_launch_detail(&ProtocolLaunchFailure {
            code: code.into(),
            message: message.map(str::to_string),
        })
    }

    // GXD-FR-FAIZ: the detail names the cause and its correction, and offers
    // Continue.
    #[test]
    fn each_protocol_launch_failure_names_its_cause() {
        let cases = [
            ("unreachable", "could not be reached"),
            ("rejected", "refused the credential"),
            ("tls_untrusted:unknown_issuer:agent.example", "does not trust"),
            ("protocol_version_unsupported", "unsupported protocol version"),
            ("image_unavailable", "cannot start"),
        ];
        for (code, cause) in cases {
            let text = detail(code, None);
            assert!(text.contains(cause), "{code}: {text}");
            assert!(text.contains("Then use Continue."), "{code}: {text}");
        }
        let image = detail("image_unavailable", Some("pull access denied"));
        assert!(image.ends_with("The container runtime reported: pull access denied"), "{image}");
        let stop = stop_of_launch_error(
            &AgentExecutionError::ProtocolLaunchFailed(ProtocolLaunchFailure {
                code: "rejected".into(),
                message: None,
            }),
            1_000,
        );
        assert_eq!(stop.reason, GraduationInterruptionReason::LaunchFailed);
        assert_eq!(
            launch_error_kind(&AgentExecutionError::ProtocolLaunchFailed(ProtocolLaunchFailure {
                code: "x".into(),
                message: None,
            })),
            "protocol_launch_failed"
        );
    }
}
