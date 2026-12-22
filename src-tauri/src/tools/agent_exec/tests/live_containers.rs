//! EAC-FR-XPCH — a launch holds its container in the registry of live
//! containers until its removal is confirmed.

use super::*;
use crate::tools::agent_exec::live_containers;
use crate::tools::agent_exec::runtime::{BoxFuture, RuntimeOutcome};

fn launched_name(runtime: &RecordingRuntime) -> String {
    runtime.only_run().container.expect("a container").name
}

/// Takes `name` out of the registry of this process when the test ends, also
/// when an assert fails first.
struct Forget(String);
impl Drop for Forget {
    fn drop(&mut self) {
        live_containers::production().removed(&self.0);
    }
}

/// A runtime that records the live containers at the moment its run starts,
/// and answers everything else as `inner` does.
struct WatchingRegistry {
    inner: Arc<RecordingRuntime>,
    live_at_run: StdMutex<Vec<String>>,
}

impl DockerRuntime for WatchingRegistry {
    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
        self.inner.ensure_available()
    }
    fn has_image<'a>(&'a self, image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
        self.inner.has_image(image)
    }
    fn run<'a>(
        &'a self,
        request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        *self.live_at_run.lock().unwrap() = live_containers::production().names();
        self.inner.run(request)
    }
    fn remove_container<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<ContainerRemoval, RuntimeError>> {
        self.inner.remove_container(name)
    }
}

/// EAC-FR-XPCH — the container is live while its run is in flight, which is
/// the time a cancelled turn leaves it to the exit.
#[test]
fn a_container_is_live_while_its_run_is_in_flight() {
    let harness = harness_for("claude_code");
    let inner = RecordingRuntime::replying(&valid_claude_stdout());
    let runtime =
        Arc::new(WatchingRegistry { inner: inner.clone(), live_at_run: StdMutex::new(Vec::new()) });
    let executor =
        AgentCliExecutor::new(runtime.clone()).with_session_state_root(harness.sessions_root());
    let outcome = block_on(executor.execute_agent_cli(
        &Silent,
        &harness.context(),
        AgentExecutionRequest {
            stage_overrides: None,
            steering: None,
            permissions: None,
            author_desk: None,
            pull_request_desk: None,
            exchange: None,
            sandbox_scope: None,
            turn_kind: super::super::TurnKind::Work,
            execution_directory: harness.workspace(),
            task: task("go"),
            cancellation: CancellationToken::new(),
            activity: None,
            durable_output: None,
            supplementary_mount: None,
            milestone_seed: None,
            addressable_ids: Vec::new(),
        },
    ))
    .expect("runs");
    let name = launched_name(&inner);
    let _forget = Forget(name.clone());

    assert!(runtime.live_at_run.lock().unwrap().contains(&name), "registered before the run");
    assert!(outcome.container_removed);
    assert!(!live_containers::production().names().contains(&name), "taken out after removal");
}

/// EAC-FR-XPCH, EAC-FR-26 — a launch whose container removal is confirmed
/// leaves nothing for the exit to remove.
#[test]
fn a_removed_container_is_not_left_for_the_exit() {
    let harness = harness_for("claude_code");
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let outcome = run(&harness, runtime.clone(), task("go")).expect("runs");
    let name = launched_name(&runtime);
    let _forget = Forget(name.clone());
    assert!(outcome.container_removed);
    assert!(!live_containers::production().names().contains(&name));
}

/// EAC-FR-XPCH, EAC-FR-26 — a launch whose removal was refused leaves its
/// container live, so the exit asks for its removal once more.
#[test]
fn a_container_whose_removal_failed_stays_for_the_exit() {
    let harness = harness_for("claude_code");
    let replying = RecordingRuntime::replying(&valid_claude_stdout());
    let runtime = Arc::new(RecordingRuntime {
        remove_fails: true,
        ..Arc::try_unwrap(replying).ok().expect("one owner")
    });
    let outcome = run(&harness, runtime.clone(), task("go")).expect("runs");
    let name = launched_name(&runtime);
    let _forget = Forget(name.clone());
    assert!(!outcome.container_removed);
    assert!(live_containers::production().names().contains(&name));
}

/// EAC-FR-KCVM — after the exit removal started, a launch starts no container
/// and fails with `launch_failed`.
#[test]
fn a_launch_after_the_exit_removal_starts_no_container() {
    let live: &'static live_containers::LiveContainers =
        Box::leak(Box::new(live_containers::LiveContainers::default()));
    block_on(live_containers::remove_all(&Silent, live, live_containers::EXIT_REMOVAL_BOUND));
    let harness = harness_for("claude_code");
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let executor = AgentCliExecutor::new(runtime.clone())
        .with_session_state_root(harness.sessions_root())
        .with_live_containers(live);

    let outcome = block_on(executor.execute_agent_cli(
        &Silent,
        &harness.context(),
        AgentExecutionRequest {
            stage_overrides: None,
            steering: None,
            permissions: None,
            author_desk: None,
            pull_request_desk: None,
            exchange: None,
            sandbox_scope: None,
            turn_kind: super::super::TurnKind::Work,
            execution_directory: harness.workspace(),
            task: task("go"),
            cancellation: CancellationToken::new(),
            activity: None,
            durable_output: None,
            supplementary_mount: None,
            milestone_seed: None,
            addressable_ids: Vec::new(),
        },
    ));

    assert!(matches!(outcome, Err(AgentExecutionError::LaunchFailed(_))), "{outcome:?}");
    assert!(runtime.runs.lock().unwrap().is_empty(), "no container was started");
    assert!(live.names().is_empty());
}
