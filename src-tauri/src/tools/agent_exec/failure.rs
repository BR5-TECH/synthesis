//! What the application reads where a CLI turn gave no report (IMA-FR-BIDY):
//! the code, the cause, and the sentence for the author.

use super::sandbox::SandboxFailureCause;
use super::{AgentExecutionError, DevcontainerFailure};
use crate::implementation_agents::failure_text::reported_by;
use crate::implementation_agents::{resolver, FailureCause, TurnFailure};

impl From<AgentExecutionError> for TurnFailure {
    /// GXD-FR-WJOW: the sentence names the kind of error and nothing of its
    /// text; the full error goes to the application log. A sandbox failure also
    /// gives the runtime's own message (GXD-FR-QUCP).
    fn from(error: AgentExecutionError) -> Self {
        let detail = match &error {
            AgentExecutionError::ExecutionDirectoryInvalid(problem) => {
                return TurnFailure::directory(*problem)
            }
            AgentExecutionError::RequestTooLarge(limit) => return TurnFailure::too_large(*limit),
            AgentExecutionError::TaskInvalid(problem) => {
                return TurnFailure::task_invalid(problem.clone())
            }
            AgentExecutionError::DurableOutputFailed(failure) => {
                return TurnFailure::record_not_kept(failure.clone())
            }
            AgentExecutionError::ProtocolLaunchFailed(failure) => return failure.clone().into(),
            AgentExecutionError::ExchangeFailed(failure) => {
                return TurnFailure::work_not_delivered(failure)
            }
            AgentExecutionError::IntegrationUnresolved(code) => return resolver::unresolved(code),
            // REX-FR-REST: the machine's own sentence, which holds no secret.
            // REX-FR-SXUK: it can hold output of the machine, which is for the
            // author and not for the log. The code goes to the log.
            AgentExecutionError::RemoteFailed(failure) => {
                return TurnFailure {
                    code: failure.code.to_string(),
                    cause: FailureCause::MachineFailed,
                    detail: failure.message.clone(),
                    log_text: None,
                    may_still_run: false,
                }
            }
            // A credential error's text is not logged, because it comes from
            // the credential path.
            AgentExecutionError::CredentialUnavailable(code) => {
                return TurnFailure {
                    log_text: None,
                    ..TurnFailure::not_started(error.kind(), credential_detail(code), &())
                }
            }
            // GXD-FR-UZHX: the one sentence that names a path. The path is the
            // author's own Docker-in-Docker setting, never a credential or user
            // content.
            AgentExecutionError::DockerSocketUnavailable(path) => format!(
                "The Docker socket is not available at {path}. Start Docker or restore the socket at that path, or correct the Docker-in-Docker socket path in Project settings, in the Docker section. Then use Continue."
            ),
            // GXD-FR-QUCP: the sandbox cause in words, then the runtime's own
            // message on one line, which tells the author which fault to
            // correct. EAC-FR-ZPTA: the daemon in the VM is corrected in the
            // project's image or in Project settings. GXD-FR-RRXB /
            // EAC-FR-FNMI: Docker on this machine did not answer for an image
            // that the project builds, so the author starts it.
            AgentExecutionError::SandboxLaunchFailed(failure) => {
                let correction = match failure.cause {
                    SandboxFailureCause::DockerDaemonUnavailable => {
                        "Add dockerd to the project's image, or select No isolation for Docker-in-Docker in Project settings, in the Docker section."
                    }
                    SandboxFailureCause::DockerBackendUnavailable => "Start Docker.",
                    _ => "Correct the cause, or choose None in Global settings, in the Isolation section.",
                };
                format!(
                    "The Microsandbox VM could not start: {}. {correction} Then use Continue.{}",
                    failure.cause.sentence(),
                    reported_by("The sandbox runtime", &failure.message)
                )
            }
            // GXD-FR-ZPYN: the dev container's cause in words, then the CLI's
            // line.
            AgentExecutionError::DevcontainerLaunchFailed(failure) => devcontainer_detail(failure),
            AgentExecutionError::UnsupportedIntegration(_) => {
                "The project's agentic integration cannot run implementation turns.".to_string()
            }
            AgentExecutionError::RuntimeUnavailable => {
                "Docker is not available on this machine.".to_string()
            }
            AgentExecutionError::ImageUnavailable(_) => {
                "The agent's container image could not be found or pulled.".to_string()
            }
            AgentExecutionError::LaunchFailed(_) => {
                "The agent's container could not be started.".to_string()
            }
            AgentExecutionError::VendorImageUnresolved(_) => {
                "The project names no container image for its agent. Set one in Project settings, in the Docker section.".to_string()
            }
            AgentExecutionError::SessionStateUnavailable(_) => {
                "The agent's session directory could not be prepared.".to_string()
            }
            AgentExecutionError::SupplementaryMountInvalid(_) => {
                "A file this turn needs could not be mounted.".to_string()
            }
            AgentExecutionError::RepositoryMaskingUnavailable(_) => {
                "The repository metadata could not be hidden from the agent.".to_string()
            }
        };
        TurnFailure::not_started(error.kind(), detail, &error)
    }
}

/// The failure of a turn of the CLI `vendor`. A login that is missing has the
/// words of that CLI, which knows its own command (GXD-FR-WTPM).
pub(super) fn of_cli(vendor: &str, error: AgentExecutionError) -> TurnFailure {
    let signed_out = matches!(&error, AgentExecutionError::CredentialUnavailable(code)
        if code == crate::agentic::ERR_LOGIN_FOLDER_MISSING);
    let help = super::cli_agents::cli_agent(vendor).and_then(|cli| cli.sign_in_help());
    let mut failure = TurnFailure::from(error);
    if let (true, Some(help)) = (signed_out, help) {
        failure.detail = help.to_string();
    }
    failure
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
        crate::agentic::ERR_LOGIN_FOLDER_MISSING => {
            "The CLI of the project's agentic integration is not signed in on this machine. Sign in with it in a terminal, then use Continue."
        }
        _ => "The credential of the project's agentic integration was not available.",
    }
}

/// GXD-FR-ZPYN: the detail of a dev container that could not start or that
/// does not hold the agent CLI.
fn devcontainer_detail(failure: &DevcontainerFailure) -> String {
    match failure {
        DevcontainerFailure::StartFailed(message) => format!(
            "The dev container could not start. Correct the cause, or choose Vendor images in Project settings, in the Docker section. Then use Continue.{}",
            reported_by("The dev container CLI", message)
        ),
        DevcontainerFailure::AgentCliMissing(cli) => format!(
            "The dev container does not hold the agent CLI `{cli}`. Add it in Project settings, in the Docker section, and build the dev container again. Then use Continue."
        ),
    }
}

#[cfg(test)]
#[path = "tests/failure_text.rs"]
mod tests;
