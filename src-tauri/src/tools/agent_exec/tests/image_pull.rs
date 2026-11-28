//! EAC-FR-GRVN, EAC-FR-17, EAC-FR-25 — the pull of a configured image has its
//! own bound and the launch's cancellation token.

use super::super::image_pull::{ensure_image, ImageReady};
use super::*;
use crate::tools::agent_exec::image_probe::{ImageProbeOutcome, ImageProbeRequest, ProbeCommand};

/// A stand-in `docker` that has no image and answers `pull` with `pull_body`.
fn docker_that_pulls(dir: &Path, pull_body: &str) -> PathBuf {
    let path = dir.join("docker");
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in\n  image) exit 1 ;;\n  pull) {pull_body} ;;\n  *) exit 0 ;;\nesac\n"
    );
    std::fs::write(&path, script).expect("the stand-in");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("executable");
    }
    path
}

/// EAC-FR-GRVN (EAC-FR-17): a pull that does not end in its bound is stopped
/// and is `ImageUnavailable`, never `Unavailable`.
#[tokio::test]
async fn eac_grvn_a_pull_past_its_bound_is_an_unavailable_image() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let program = docker_that_pulls(dir.path(), "sleep 30");
    let seam = HostDockerCli::with_program(program.to_string_lossy().into_owned())
        .with_pull_timeout(Duration::from_millis(200));

    let end = seam.pull_image("some/image:1", CancellationToken::new()).await;
    assert_eq!(end, Ok(PullEnd::TimedOut));

    let ready = ensure_image(&Silent, &seam, "some/image:1", &CancellationToken::new()).await;
    assert_eq!(ready, Err(RuntimeError::ImageUnavailable));
}

/// EAC-FR-GRVN (EAC-FR-25): a cancel during the pull stops it, and the check
/// reads `Cancelled`.
#[tokio::test]
async fn eac_grvn_a_cancel_during_the_pull_stops_it() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let mark = dir.path().join("pull-started");
    let program =
        docker_that_pulls(dir.path(), &format!("touch '{}'; sleep 30", mark.to_string_lossy()));
    let seam = HostDockerCli::with_program(program.to_string_lossy().into_owned());
    let cancel = CancellationToken::new();

    let cancel_when_started = async {
        // Wait for the state "the pull runs", then cancel.
        while !mark.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        cancel.cancel();
    };
    let (ready, ()) =
        tokio::join!(ensure_image(&Silent, &seam, "some/image:1", &cancel), cancel_when_started);
    assert_eq!(ready, Ok(ImageReady::Cancelled));
}

/// EAC-FR-GRVN (EAC-FR-17): a pull that the runtime refuses is
/// `ImageUnavailable`, and one that succeeds makes the image present.
#[tokio::test]
async fn eac_grvn_a_refused_pull_is_an_unavailable_image_and_a_good_one_is_present() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let refused = docker_that_pulls(dir.path(), "exit 1");
    let seam = HostDockerCli::with_program(refused.to_string_lossy().into_owned());
    let ready = ensure_image(&Silent, &seam, "some/image:1", &CancellationToken::new()).await;
    assert_eq!(ready, Err(RuntimeError::ImageUnavailable));

    let other = tempfile::TempDir::new().expect("a directory");
    let pulled = docker_that_pulls(other.path(), "exit 0");
    let seam = HostDockerCli::with_program(pulled.to_string_lossy().into_owned());
    let ready = ensure_image(&Silent, &seam, "some/image:1", &CancellationToken::new()).await;
    assert_eq!(ready, Ok(ImageReady::Present));
}

/// A recording runtime with no image, whose pull ends as `end`.
struct PullingRuntime {
    inner: Arc<RecordingRuntime>,
    end: PullEnd,
}

impl DockerRuntime for PullingRuntime {
    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
        self.inner.ensure_available()
    }

    fn has_image<'a>(&'a self, image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
        self.inner.has_image(image)
    }

    fn pull_image<'a>(
        &'a self,
        _image: &'a str,
        cancel: CancellationToken,
    ) -> BoxFuture<'a, Result<PullEnd, RuntimeError>> {
        let end = self.end;
        Box::pin(async move {
            if end == PullEnd::Cancelled {
                cancel.cancel();
            }
            Ok(end)
        })
    }

    fn run<'a>(
        &'a self,
        request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        self.inner.run(request)
    }

    fn remove_container<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), RuntimeError>> {
        self.inner.remove_container(name)
    }
}

fn pulling(end: PullEnd) -> (Arc<RecordingRuntime>, Arc<PullingRuntime>) {
    let inner = RecordingRuntime::broken(true, false, None);
    (inner.clone(), Arc::new(PullingRuntime { inner, end }))
}

fn launch_with(
    harness: &Harness,
    runtime: Arc<PullingRuntime>,
) -> Result<AgentExecution, AgentExecutionError> {
    let executor = AgentCliExecutor::new(runtime).with_session_state_root(harness.sessions_root());
    block_on(executor.execute_agent_cli(
        &Silent,
        &harness.context(),
        AgentExecutionRequest {
            sandbox_scope: None,
            turn_kind: super::super::TurnKind::Work,
            execution_directory: harness.workspace(),
            task: task("go"),
            cancellation: CancellationToken::new(),
            activity: None,
            durable_output: None,
            supplementary_mount: None,
        },
    ))
}

/// EAC-FR-GRVN (EAC-FR-25): a launch cancelled during its pull returns
/// `cancelled` with a null `response`, and creates no container.
#[test]
fn eac_grvn_a_launch_cancelled_during_its_pull_is_cancelled() {
    let harness = harness_for("claude_code");
    let (inner, runtime) = pulling(PullEnd::Cancelled);

    let result = launch_with(&harness, runtime).expect("a result, not an error");

    assert_eq!(result.process_outcome, ProcessOutcome::Cancelled);
    assert!(result.response.is_none());
    assert!(result.container_removed, "no container was created");
    assert!(inner.runs.lock().unwrap().is_empty(), "no container was created");
}

/// EAC-FR-GRVN (EAC-FR-17): a launch whose pull timed out is
/// `ImageUnavailable`, not `RuntimeUnavailable`.
#[test]
fn eac_grvn_a_launch_whose_pull_timed_out_is_image_unavailable() {
    let harness = harness_for("claude_code");
    let (inner, runtime) = pulling(PullEnd::TimedOut);

    let error = launch_with(&harness, runtime).expect_err("no launch");

    assert!(matches!(error, AgentExecutionError::ImageUnavailable(_)), "{error:?}");
    assert!(inner.runs.lock().unwrap().is_empty(), "no container was created");
}

/// EAC-FR-GRVN (EAC-FR-WYYZ): an image probe cancelled during its pull ends
/// as cancelled, and creates no container.
#[test]
fn eac_grvn_an_image_probe_cancelled_during_its_pull_is_cancelled() {
    let harness = harness_for("claude_code");
    let (inner, runtime) = pulling(PullEnd::Cancelled);
    let executor =
        AgentCliExecutor::new(runtime).with_isolation(crate::isolation::ResolvedIsolation::None);
    let request = ImageProbeRequest {
        command: ProbeCommand::OpenSpecVersion,
        cancellation: CancellationToken::new(),
    };

    let outcome = block_on(executor.probe_agent_image(&Silent, &harness.context(), request))
        .expect("a probe outcome");

    match outcome {
        ImageProbeOutcome::Ran(probe) => assert_eq!(probe.end, RunEnd::Cancelled),
        ImageProbeOutcome::Skipped => panic!("a probe under `none` is not skipped"),
    }
    assert!(inner.runs.lock().unwrap().is_empty(), "no container was created");
}
