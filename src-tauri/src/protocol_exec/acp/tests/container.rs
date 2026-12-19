//! The container start of an `acp_stdio` agent (PAB-FR-BIGE, PAB-FR-ECTM).

use super::super::container::{docker_run_args, MESSAGE_LIMIT};
use super::super::one_line;
use super::*;

// PAB-FR-ECTM / PAB-FR-VCUB: `docker run` gets each variable by name only, and
// then the image and the command vector.
#[test]
fn docker_run_args_name_each_variable_and_never_its_value() {
    let args = docker_run_args(&stdio_spec());
    assert_eq!(
        args,
        [
            "run",
            "-i",
            "--rm",
            "--name",
            "synthesis-acp-test",
            "--env",
            "MODE",
            "example/agent:1",
            "agent",
            "--acp"
        ]
        .map(String::from)
        .to_vec()
    );
    assert!(!args.iter().any(|a| a.contains("test") && a.contains('=')));
}

// PAB-FR-BIGE: a runtime message is put on one line and cut to 300
// characters.
#[test]
fn a_runtime_message_is_one_line_and_cut() {
    assert_eq!(
        one_line("docker: Error\n  pull access denied\n", MESSAGE_LIMIT),
        "docker: Error pull access denied"
    );
    let long = "x".repeat(MESSAGE_LIMIT + 50);
    assert_eq!(one_line(&long, MESSAGE_LIMIT).chars().count(), MESSAGE_LIMIT);
}

/// A fake `docker` program: `image inspect` finds the image, `run` runs the
/// given shell body, and every other call succeeds.
#[cfg(unix)]
fn fake_docker(dir: &std::path::Path, run_body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("docker");
    let args_file = dir.join("args.txt");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = run ]; then\n  echo \"$@\" > '{}'\n{run_body}\nfi\nexit 0\n",
        args_file.display()
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}

// PAB-FR-BIGE: a container that `docker run` cannot start is
// `image_unavailable` with the runtime's message on one line.
#[cfg(unix)]
#[test]
fn a_container_that_cannot_start_is_image_unavailable_with_the_runtime_message() {
    let dir = tempfile::tempdir().unwrap();
    let program = fake_docker(
        dir.path(),
        "  echo 'docker: Error response from daemon:' >&2\n  echo '  pull access denied for example/agent' >&2\n  exit 125",
    );
    let connector = TransportConnector {
        launcher: Box::new(super::super::container::DockerCliLauncher { program }),
    };
    let error = verify(&connector, &AcpEndpoint::Stdio { spec: stdio_spec() }, None).unwrap_err();
    assert_eq!(
        error,
        "image_unavailable:docker: Error response from daemon: pull access denied for example/agent"
    );
}

// PAB-FR-BIGE / PAB-FR-ECTM / PAB-FR-SDWL: the container runs the command,
// answers `initialize` on its stdout, and gets each variable value through the
// environment of the client, never on the command line.
#[cfg(unix)]
#[test]
fn a_stdio_agent_answers_initialize_and_gets_its_variables_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let program = fake_docker(
        dir.path(),
        "  read line\n  echo \"{\\\"jsonrpc\\\":\\\"2.0\\\",\\\"id\\\":0,\\\"result\\\":{\\\"protocolVersion\\\":1,\\\"agentInfo\\\":{\\\"name\\\":\\\"$MODE\\\"}}}\"\n  exit 0",
    );
    let connector = TransportConnector {
        launcher: Box::new(super::super::container::DockerCliLauncher { program }),
    };
    let summary = verify(&connector, &AcpEndpoint::Stdio { spec: stdio_spec() }, None).unwrap();
    assert_eq!(summary.name, "test");
    let args = std::fs::read_to_string(dir.path().join("args.txt")).unwrap();
    assert!(args.contains("--env MODE example/agent:1 agent --acp"));
    assert!(!args.contains("MODE=test"));
}
