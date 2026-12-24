//! What the author reads where a turn gave no report (GXD-FR-WJOW), for the
//! causes that more than one adapter has.

use super::connected::ProtocolLaunchFailure;

/// GXD-FR-QUCP: the longest runtime message a detail carries, in characters.
pub const RUNTIME_MESSAGE_LIMIT: usize = 300;

/// GXD-FR-QUCP: the sentence that gives the own message of `source`, on
/// one line and cut to [`RUNTIME_MESSAGE_LIMIT`] characters. A control
/// character, as a terminal colour code has, is left out. Empty where the
/// runtime gave no message.
pub fn reported_by(source: &str, message: &str) -> String {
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
    format!(" {source} reported: {cut}")
}

/// GBX-FR-BFVX, GBX-FR-NOQC: the detail of an exchange failure after the
/// turn: the outcome code, its correction, and the remote's line.
pub fn exchange_detail(code: &str, message: Option<&str>) -> String {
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
    let reported = message.map(|line| reported_by("The remote", line)).unwrap_or_default();
    format!("{cause} ({code}). Then use Continue.{reported}")
}

/// GXD-FR-FAIZ: the detail of a protocol turn that failed before its first
/// prompt. The code is typed; only an image failure adds the runtime's line.
pub fn protocol_launch_detail(failure: &ProtocolLaunchFailure) -> String {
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
            super::exchange_turn::ERR_EXCHANGE_UNAVAILABLE => {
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
        .map(|line| reported_by("The container runtime", line))
        .unwrap_or_default();
    format!("{cause} Then use Continue.{reported}")
}

#[cfg(test)]
#[path = "failure_text_tests.rs"]
mod tests;
