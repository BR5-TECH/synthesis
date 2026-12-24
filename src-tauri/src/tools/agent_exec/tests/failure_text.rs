//! The sentence that the author reads where a CLI turn did not start.

use super::*;
use crate::implementation_agents::failure_text::RUNTIME_MESSAGE_LIMIT;
use crate::tools::agent_exec::sandbox::SandboxFailure;

fn failure_of(error: &AgentExecutionError) -> TurnFailure {
    TurnFailure::from(error.clone())
}

// GXD-FR-UZHX, EAC-FR-HWQN: a missing Docker socket rests the run as a
// launch that failed, and its detail names the path and the action.
#[test]
fn a_missing_docker_socket_rests_launch_failed_with_a_detail_naming_the_path() {
    let error = AgentExecutionError::DockerSocketUnavailable("/run/x/docker.sock".to_string());
    let stop = failure_of(&error);
    assert_eq!(stop.cause, FailureCause::NotStarted);
    assert!(stop.detail.contains("/run/x/docker.sock"), "{}", stop.detail);
    assert!(stop.detail.contains("Project settings"), "{}", stop.detail);
    assert!(stop.detail.contains("Continue"), "{}", stop.detail);
    assert_eq!(failure_of(&error).code, "docker_socket_unavailable");
}

fn sandbox_failure(cause: SandboxFailureCause, message: &str) -> AgentExecutionError {
    AgentExecutionError::SandboxLaunchFailed(SandboxFailure { cause, message: message.to_string() })
}

// GXD-FR-QUCP, EAC-FR-NCSA: each new cause names its fault in words, apart
// from the Docker export, and the detail then gives the runtime's message.
#[test]
fn a_sandbox_detail_names_the_cause_and_the_runtime_message() {
    let catalog = failure_of(&sandbox_failure(
        SandboxFailureCause::RuntimeCatalogFailed,
        "image error: database error: file is not a database",
    ));
    assert_eq!(catalog.cause, FailureCause::NotStarted);
    assert_eq!(
        catalog.detail,
        "The Microsandbox VM could not start: the sandbox runtime could not read its own catalog. Correct the cause, or choose None in Global settings, in the Isolation section. Then use Continue. The sandbox runtime reported: image error: database error: file is not a database"
    );
    let load = failure_of(&sandbox_failure(SandboxFailureCause::ImageLoadFailed, "layer missing"));
    assert!(
        load.detail.starts_with(
            "The Microsandbox VM could not start: the sandbox runtime could not load the image."
        ),
        "{}",
        load.detail
    );
    assert!(!load.detail.contains("exported from Docker"), "{}", load.detail);
}

// GXD-FR-QUCP, EAC-FR-ZPTA, GXD-FR-RRXB, EAC-FR-FNMI: a cause that the author
// corrects outside the Isolation section names its own correction, and no
// Global settings control: the Docker daemon in the VM, and Docker itself.
#[test]
fn a_docker_cause_names_its_own_correction() {
    for (cause, message, detail) in [
        (
            SandboxFailureCause::DockerDaemonUnavailable,
            "dockerd is not in the image (exit 127)",
            "The Microsandbox VM could not start: the Docker daemon in the VM is not available. Add dockerd to the project's image, or select No isolation for Docker-in-Docker in Project settings, in the Docker section. Then use Continue. The sandbox runtime reported: dockerd is not in the image (exit 127)",
        ),
        (
            SandboxFailureCause::DockerBackendUnavailable,
            "Cannot connect to the Docker daemon",
            "The Microsandbox VM could not start: Docker did not answer, so the project's image could not be read. Start Docker. Then use Continue. The sandbox runtime reported: Cannot connect to the Docker daemon",
        ),
    ] {
        let stop = failure_of(&sandbox_failure(cause, message));
        assert_eq!((stop.cause, stop.detail.as_str()), (FailureCause::NotStarted, detail));
    }
}

// GXD-FR-QUCP: the runtime's message is put on one line, with no control
// character, and cut to 300 characters. A message with no text adds
// nothing.
#[test]
fn the_runtime_message_is_one_line_of_at_most_300_characters() {
    let long = format!("first line\n\tsecond   line {}", "é".repeat(400));
    let stop = failure_of(&sandbox_failure(SandboxFailureCause::BootFailed, &long));
    let (_, reported) =
        stop.detail.split_once("The sandbox runtime reported: ").expect("the message");
    assert!(!stop.detail.contains('\n') && !stop.detail.contains('\t'), "{}", stop.detail);
    assert!(reported.starts_with("first line second line é"), "{reported}");
    assert_eq!(reported.chars().count(), RUNTIME_MESSAGE_LIMIT);

    let exact = "x".repeat(RUNTIME_MESSAGE_LIMIT);
    let whole = failure_of(&sandbox_failure(SandboxFailureCause::BootFailed, &exact));
    assert!(whole.detail.ends_with(&format!("reported: {exact}")), "{}", whole.detail);

    let coloured = failure_of(&sandbox_failure(
        SandboxFailureCause::BootFailed,
        "\u{1b}[31mfailed\u{1b}[0m \u{7}",
    ));
    assert!(coloured.detail.ends_with("reported: [31mfailed[0m"), "{}", coloured.detail);
    assert!(!coloured.detail.chars().any(char::is_control), "{}", coloured.detail);

    let silent = failure_of(&sandbox_failure(SandboxFailureCause::BootFailed, " \n "));
    assert!(silent.detail.ends_with("Then use Continue."), "{}", silent.detail);
}

// GXD-FR-WJOW: a launch error gives one sentence for its kind and none of
// its text, and the credential error's text is not logged either.
#[test]
fn a_launch_error_gives_a_sentence_for_its_kind_and_none_of_its_text() {
    let error = AgentExecutionError::LaunchFailed("docker: /secret/path refused".to_string());
    let stop = failure_of(&error);
    assert_eq!(stop.cause, FailureCause::NotStarted);
    assert_eq!(stop.detail, "The agent's container could not be started.");
    assert!(!stop.detail.contains("/secret/path"));
    assert_eq!(failure_of(&error).code, "launch_failed");
    assert!(failure_of(&error).log_text.is_some());
    let credential = AgentExecutionError::CredentialUnavailable("token abc".to_string());
    assert!(failure_of(&credential).log_text.is_none());
    assert!(!failure_of(&credential).detail.contains("abc"));
}

// GXD-FR-WTPM: a credential stop names its cause and the correction, and a
// code with no sentence of its own gets the general one.
#[test]
fn a_credential_stop_names_its_cause_and_the_correction() {
    let detail = |code: &str| {
        failure_of(&AgentExecutionError::CredentialUnavailable(code.to_string())).detail
    };
    let missing = detail(crate::agentic::ERR_TOKEN_MISSING);
    assert!(missing.contains("no stored token"), "{missing}");
    assert!(missing.contains("Global settings"), "{missing}");
    let keychain = detail(crate::agentic::ERR_KEYCHAIN_UNAVAILABLE);
    assert!(keychain.contains("system keychain is not available"), "{keychain}");
    let registry = detail(crate::agentic::ERR_REGISTRY_UNAVAILABLE);
    assert!(registry.contains("settings of the project's agentic integration cannot be read"));
    // The CLI gives its own command, and a CLI that has none gets the general words.
    let signed_out = |vendor: &str| {
        let code = crate::agentic::ERR_LOGIN_FOLDER_MISSING.to_string();
        super::of_cli(vendor, AgentExecutionError::CredentialUnavailable(code)).detail
    };
    assert_eq!(
        signed_out("codex"),
        "Codex is not signed in on this machine. Run codex login in a terminal, then use Continue."
    );
    let other = signed_out("claude_code");
    assert!(other.contains("Sign in with it in a terminal") && !other.contains("odex"), "{other}");
    assert_eq!(
        detail(crate::agentic::ERR_NOT_AN_EXECUTABLE_CLI),
        "The credential of the project's agentic integration was not available."
    );
    assert_eq!(
        detail("something else"),
        "The credential of the project's agentic integration was not available."
    );
}

// GXD-FR-ZPYN: a dev container that cannot start rests `launch_failed`
// with a one-line detail that gives the CLI's line, cut to its limit.
#[test]
fn a_dev_container_start_failure_has_a_one_line_detail() {
    use crate::tools::agent_exec::DevcontainerFailure;
    let message = format!("first\n\u{7}{}", "x".repeat(1000));
    let error =
        AgentExecutionError::DevcontainerLaunchFailed(DevcontainerFailure::StartFailed(message));
    let stop = failure_of(&error);
    assert_eq!(stop.cause, FailureCause::NotStarted);
    assert!(!stop.detail.contains('\n'), "{}", stop.detail);
    assert!(stop.detail.starts_with("The dev container could not start."), "{}", stop.detail);
    assert!(stop.detail.contains("The dev container CLI reported: first x"), "{}", stop.detail);
    assert!(!stop.detail.contains("sandbox"), "{}", stop.detail);
    let reported = stop.detail.split("reported: ").nth(1).unwrap();
    assert_eq!(reported.chars().count(), RUNTIME_MESSAGE_LIMIT);
    assert_eq!(failure_of(&error).code, "devcontainer_launch_failed");
}

// GXD-FR-ZPYN: a dev container that lacks the CLI names it and the place
// where the author adds it.
#[test]
fn a_missing_agent_cli_names_the_cli_and_the_correction() {
    use crate::tools::agent_exec::DevcontainerFailure;
    let error = AgentExecutionError::DevcontainerLaunchFailed(
        DevcontainerFailure::AgentCliMissing("claude".into()),
    );
    let stop = failure_of(&error);
    assert_eq!(stop.cause, FailureCause::NotStarted);
    assert!(stop.detail.contains("`claude`"), "{}", stop.detail);
    assert!(stop.detail.contains("Project settings, in the Docker section"), "{}", stop.detail);
    assert!(stop.detail.contains("Continue"), "{}", stop.detail);
}
