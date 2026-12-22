//! EAC-FR-17 — a Docker CLI exit that means the container never ran the agent
//! is `LaunchFailed`, as the Engine backend reports it, and not a non-zero exit
//! of the agent.

use super::*;

// EAC-FR-17, EAC-FR-29: exit 125 with nothing on stdout is a launch that the
// runtime refused. The reason is the masked tail of stderr, and the container
// is still removed.
#[test]
fn a_refused_docker_run_is_launch_failed_with_the_masked_stderr_tail() {
    let harness = harness_for("claude_code");
    let runtime = RecordingRuntime::refused(
        "",
        &format!("docker: Error response from daemon: bad mount {SAMPLE_TOKEN}.\n"),
        125,
    );
    let Err(AgentExecutionError::LaunchFailed(reason)) = run(&harness, runtime.clone(), task("go"))
    else {
        panic!("a launch failure");
    };
    assert!(reason.starts_with("docker: Error response from daemon: bad mount"), "{reason}");
    assert!(!reason.contains(SAMPLE_TOKEN), "the token is masked");
    assert!(reason.contains(&masked_form(SAMPLE_TOKEN)));
    assert_eq!(runtime.removed.lock().unwrap().len(), 1, "the container is removed");
}

// EAC-FR-17: 126 and 127 with nothing on stdout are launch failures too. With
// no stderr the reason names the exit status.
#[test]
fn a_command_that_could_not_start_is_launch_failed() {
    let harness = harness_for("claude_code");
    for code in [126, 127] {
        let runtime = RecordingRuntime::refused("", "", code);
        assert_eq!(
            run(&harness, runtime, task("go")),
            Err(AgentExecutionError::LaunchFailed(format!(
                "the container runtime ended with exit status {code}"
            ))),
        );
    }
}

// EAC-FR-17, EAC-FR-19: the agent wrote on stdout, so it ran, and its exit is
// its own. Another exit status with an empty stdout is the agent's exit too.
#[test]
fn an_agent_that_ran_keeps_its_non_zero_exit() {
    let harness = harness_for("claude_code");
    let wrote = run(&harness, RecordingRuntime::refused("partial\n", "boom\n", 127), task("go"))
        .expect("ran");
    assert_eq!(wrote.process_outcome, ProcessOutcome::NonZeroExit);
    assert_eq!(wrote.exit_code, Some(127));

    let other = run(&harness, RecordingRuntime::refused("", "boom\n", 1), task("go")).expect("ran");
    assert_eq!(other.process_outcome, ProcessOutcome::NonZeroExit);
    assert_eq!(other.exit_code, Some(1));
}

// EAC-FR-17, EAC-FR-24: a run that the deadline or the caller stopped is that
// stop, also where the Docker CLI then ended with 125 and wrote nothing on
// stdout. Only a run that ended on its own is read as a refused launch.
#[test]
fn a_stopped_run_with_exit_125_is_not_launch_failed() {
    let harness = harness_for("claude_code");
    for (end, expected) in [
        (RunEnd::TimedOut, ProcessOutcome::Timeout),
        (RunEnd::Cancelled, ProcessOutcome::Cancelled),
    ] {
        let runtime = Arc::new(RecordingRuntime {
            script: Script::Stopped {
                end,
                exit_code: 125,
                stderr: "docker: Error response from daemon: container stopped.\n".into(),
            },
            available: true,
            image_available: true,
            launch_error: None,
            remove_fails: false,
            runs: StdMutex::new(Vec::new()),
            removed: StdMutex::new(Vec::new()),
            images_asked: StdMutex::new(Vec::new()),
            socket_group: StdMutex::new(None),
            socket_probes: StdMutex::new(Vec::new()),
            socket_cancels_seen: StdMutex::new(Vec::new()),
            volumes: Default::default(),
        });
        let outcome = run(&harness, runtime.clone(), task("go"))
            .unwrap_or_else(|e| panic!("{end:?}: not a launch failure, got {e:?}"));
        assert_eq!(outcome.process_outcome, expected, "{end:?}");
        assert_eq!(runtime.removed.lock().unwrap().len(), 1, "the container is removed");
    }
}
