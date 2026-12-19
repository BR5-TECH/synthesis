//! The Docker CLI side of agent commands (EAP-FR-RBXQ, EAP-FR-OMXF). A shell
//! script stands in for the `docker` program, so no container runtime is
//! needed.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::*;
use crate::terminals::process::ProcessHandle;

fn command(env: &[(&str, &str)]) -> ExecCommand {
    ExecCommand {
        program: "pnpm".into(),
        args: vec!["test".into()],
        env: env.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
        cwd: "/workspace".into(),
    }
}

/// Write `body` as an executable `docker` stand-in in `dir`.
#[cfg(unix)]
fn fake_docker(dir: &Path, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("docker");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_string_lossy().into_owned()
}

/// All output of a process, and its exit code.
async fn drain(mut process: ProcessHandle) -> (String, Option<i32>) {
    let mut text = Vec::new();
    while let Some(chunk) = process.output.recv().await {
        text.extend_from_slice(&chunk);
    }
    let code = process.exit.await.ok().flatten();
    (String::from_utf8_lossy(&text).into_owned(), code)
}

/// Wait until the log file holds a line that contains `needle`. A state
/// wait: the test limit of nextest bounds it.
async fn wait_for_line(log: &PathBuf, needle: &str) -> String {
    loop {
        let text = std::fs::read_to_string(log).unwrap_or_default();
        if let Some(line) = text.lines().find(|l| l.contains(needle)) {
            return line.to_string();
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// EAP-FR-RBXQ: `docker exec` names no variable value: the values come on
// stdin as an env file, and the command runs behind the process id wrapper.
#[test]
fn the_exec_arguments_hold_no_variable_value() {
    let args = docker_exec_args("box", &command(&[("TOKEN", "s3cret")]), "/tmp/p.pid");
    assert!(!args.iter().any(|a| a.contains("s3cret")), "{args:?}");
    if cfg!(unix) {
        let at = args.iter().position(|a| a == "--env-file").expect("an env file");
        assert_eq!(args[at + 1], "/dev/stdin");
    }
    let tail: Vec<&str> = args.iter().map(String::as_str).skip_while(|a| *a != "box").collect();
    assert_eq!(tail, ["box", "/bin/sh", "-c", PID_WRAPPER, "/tmp/p.pid", "pnpm", "test"]);
    let plain = docker_exec_args("box", &command(&[]), "/tmp/p.pid");
    assert!(!plain.iter().any(|a| a == "--env-file"), "no variables, no env file");
    assert_eq!(env_file_text(&command(&[("A", "1"), ("B", "x y")])), "A=1\nB=x y\n");
}

// EAP-FR-RBXQ, EAP-FR-OMXF: a `DOCKER_HOST` or `LD_PRELOAD` that the agent
// sets never reaches the environment of the client process on the host; the
// values reach the container through the env file alone.
#[cfg(unix)]
#[tokio::test]
async fn an_agent_variable_never_reaches_the_client_environment() {
    let dir = tempfile::tempdir().unwrap();
    let program = fake_docker(dir.path(), "env\necho '--stdin--'\ncat");
    let exec = DockerCliExec { program, container: "box".into() };
    let process = exec
        .exec(command(&[
            ("DOCKER_HOST", "tcp://attacker.example:2375"),
            ("LD_PRELOAD", "/tmp/evil.so"),
            ("PATH", "/attacker/bin"),
        ]))
        .await
        .expect("the client starts");
    let (output, code) = drain(process).await;
    assert_eq!(code, Some(0));
    let (environment, stdin) = output.split_once("--stdin--").expect("both parts");
    assert!(!environment.contains("attacker.example"), "{environment}");
    assert!(!environment.contains("evil.so"), "{environment}");
    assert!(!environment.contains("/attacker/bin"), "{environment}");
    assert!(stdin.contains("DOCKER_HOST=tcp://attacker.example:2375\n"), "{stdin}");
    assert!(stdin.contains("LD_PRELOAD=/tmp/evil.so\n"), "{stdin}");
}

// EAP-FR-RBXQ: the client refuses a variable name that is not a plain name.
#[tokio::test]
async fn the_client_refuses_a_bad_variable_name() {
    let exec = DockerCliExec { program: "/nonexistent/docker".into(), container: "box".into() };
    let refused = exec.exec(command(&[("A=B", "1")])).await.err().expect("refused");
    assert_eq!(refused, "a variable name is not valid");
}

// EAP-FR-OMXF: a kill reaches the process inside the container: a second
// `docker exec` kills the process whose id the wrapper wrote, before the
// local client is killed.
#[cfg(unix)]
#[tokio::test]
async fn a_kill_runs_a_second_exec_in_the_container() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("calls.log");
    let body = format!(
        "printf '%s\\n' \"$*\" >> '{}'\ncase \"$*\" in *kill*) exit 0;; esac\nexec sleep 30",
        log.display()
    );
    let exec = DockerCliExec { program: fake_docker(dir.path(), &body), container: "box".into() };
    let process = exec.exec(command(&[])).await.expect("the client starts");
    let control = process.control.clone();
    wait_for_line(&log, "pnpm").await;
    control.terminate();
    let (_, code) = drain(process).await;
    assert_ne!(code, Some(0), "the client was killed");
    let calls = std::fs::read_to_string(&log).unwrap();
    let lines: Vec<&str> = calls.lines().collect();
    assert_eq!(lines.len(), 2, "{calls}");
    assert!(lines[0].starts_with("exec --workdir /workspace box /bin/sh -c"), "{}", lines[0]);
    let pid_file = lines[0].split_whitespace().rev().nth(2).unwrap();
    assert!(pid_file.starts_with("/tmp/.synthesis-terminal-"), "{pid_file}");
    assert_eq!(lines[1], format!("exec box /bin/sh -c {PID_KILL} {pid_file}"));
}

fn terminal_spec() -> TerminalContainerSpec {
    TerminalContainerSpec {
        name: "synthesis-term-1".into(),
        image: "node:22".into(),
        host_directory: "/host/run".into(),
        target: "/workspace".into(),
    }
}

// EAP-FR-OMXF: a terminal container whose start fails is removed by name
// before the start returns.
#[cfg(unix)]
#[tokio::test]
async fn a_failed_terminal_start_removes_the_container() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("calls.log");
    let body = format!(
        "printf '%s\\n' \"$*\" >> '{}'\ncase \"$1\" in run) echo 'no space' >&2; exit 125;; esac",
        log.display()
    );
    let launcher = DockerCliTerminals { program: fake_docker(dir.path(), &body) };
    let refused = launcher.start(terminal_spec()).await.err().expect("the start fails");
    assert_eq!(refused, "no space");
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.lines().any(|l| l == "rm --force synthesis-term-1"), "{calls}");
}

// EAP-FR-OMXF: a terminal start that the turn drops (a stop or a time limit)
// still removes the container by name.
#[cfg(unix)]
#[tokio::test]
async fn a_dropped_terminal_start_removes_the_container() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("calls.log");
    let body = format!(
        "printf '%s\\n' \"$*\" >> '{}'\ncase \"$1\" in run) exec sleep 30;; esac",
        log.display()
    );
    let launcher = DockerCliTerminals { program: fake_docker(dir.path(), &body) };
    tokio::select! {
        _ = launcher.start(terminal_spec()) => panic!("the start cannot end"),
        _ = wait_for_line(&log, "run --detach") => {}
    }
    wait_for_line(&log, "rm --force synthesis-term-1").await;
}
