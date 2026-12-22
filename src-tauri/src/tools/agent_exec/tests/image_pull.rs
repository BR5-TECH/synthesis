//! EAC-FR-GRVN, EAC-FR-17, EAC-FR-25 — the pull of a configured image has its
//! own bound and the launch's cancellation token.

use super::super::image_pull::{ensure_image, ImageReady};
use super::*;
use crate::tools::agent_exec::image_probe::{ImageProbeOutcome, ImageProbeRequest, ProbeCommand};

/// A stand-in `docker` that has no image and answers `pull` with `pull_body`.
fn docker_that_pulls(dir: &Path, pull_body: &str) -> PathBuf {
    stand_in(dir, NO_IMAGE, pull_body)
}

/// The answer of `docker image inspect` for an image that is not present.
const NO_IMAGE: &str = "echo 'Error: No such image: some/image:1' >&2; exit 1";

/// A stand-in `docker` that answers `image inspect` with `image_body` and
/// `pull` with `pull_body`.
fn stand_in(dir: &Path, image_body: &str, pull_body: &str) -> PathBuf {
    let path = dir.join("docker");
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in\n  image) {image_body} ;;\n  pull) {pull_body} ;;\n  *) exit 0 ;;\nesac\n"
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
    let program = docker_that_pulls(dir.path(), "exec sleep 30");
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
    let program = docker_that_pulls(
        dir.path(),
        &format!("touch '{}'; exec sleep 30", mark.to_string_lossy()),
    );
    let seam = HostDockerCli::with_program(program.to_string_lossy().into_owned());
    let cancel = CancellationToken::new();

    let cancel_when_started = async {
        // Wait for the state "the pull runs", then cancel. The wait has a
        // bound, so a pull that never starts fails the test with a reason.
        wait_for_file(&mark).await;
        cancel.cancel();
    };
    let (ready, ()) =
        tokio::join!(ensure_image(&Silent, &seam, "some/image:1", &cancel), cancel_when_started);
    assert_eq!(ready, Ok(ImageReady::Cancelled));
}

/// Wait for the state "`file` exists", for at most 30 s.
async fn wait_for_file(file: &Path) {
    let waited = tokio::time::timeout(Duration::from_secs(30), async {
        while !file.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(waited.is_ok(), "{} was not written in 30 s", file.display());
}

/// Kills the process whose pid is in the file when the test ends, also where
/// an assert failed, so no `sleep 120` outlives the test.
struct KillOnDrop(PathBuf);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let pid = std::fs::read_to_string(&self.0).ok().and_then(|t| t.trim().parse().ok());
        if let Some(pid) = pid {
            // SAFETY: `kill` touches no memory of this process.
            unsafe {
                libc::kill(pid, libc::SIGKILL);
            }
        }
    }
}

/// Wait for the state "process `pid` is gone", for at most 20 s. A killed
/// process whose parent was killed too is reaped by the system.
async fn gone(pid: libc::pid_t) -> bool {
    tokio::time::timeout(Duration::from_secs(20), async {
        // SAFETY: signal 0 sends nothing; it asks whether the process exists.
        while unsafe { libc::kill(pid, 0) } == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .is_ok()
}

/// A pull body that starts a `sleep 120` grandchild, writes its pid to `file`
/// whole, and waits.
fn pull_with_grandchild(file: &Path) -> String {
    let file = file.to_string_lossy();
    format!("sleep 120 & echo $! > '{file}.tmp' && mv '{file}.tmp' '{file}'; wait")
}

fn pid_in(file: &Path) -> libc::pid_t {
    std::fs::read_to_string(file).expect("the pid file").trim().parse().expect("a pid")
}

/// EAC-FR-GRVN (EAC-FR-25): a cancel stops the whole process group of the
/// pull, so a process the client started does not outlive it.
#[tokio::test]
async fn eac_grvn_a_cancelled_pull_kills_its_process_group() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let pid_file = dir.path().join("grandchild");
    let _guard = KillOnDrop(pid_file.clone());
    let program = docker_that_pulls(dir.path(), &pull_with_grandchild(&pid_file));
    let seam = HostDockerCli::with_program(program.to_string_lossy().into_owned());
    let cancel = CancellationToken::new();

    let cancel_when_started = async {
        wait_for_file(&pid_file).await;
        cancel.cancel();
    };
    let (end, ()) =
        tokio::join!(seam.pull_image("some/image:1", cancel.clone()), cancel_when_started);

    assert_eq!(end, Ok(PullEnd::Cancelled));
    assert!(gone(pid_in(&pid_file)).await, "the grandchild is killed with its group");
}

/// EAC-FR-GRVN: a pull that times out stops its whole process group.
#[tokio::test]
async fn eac_grvn_a_timed_out_pull_kills_its_process_group() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let pid_file = dir.path().join("grandchild");
    let _guard = KillOnDrop(pid_file.clone());
    let program = docker_that_pulls(dir.path(), &pull_with_grandchild(&pid_file));
    let seam = HostDockerCli::with_program(program.to_string_lossy().into_owned())
        .with_pull_timeout(Duration::from_secs(5));

    let end = seam.pull_image("some/image:1", CancellationToken::new()).await;

    assert_eq!(end, Ok(PullEnd::TimedOut));
    assert!(gone(pid_in(&pid_file)).await, "the grandchild is killed with its group");
}

/// EAC-FR-GRVN (EAC-FR-25): a token cancelled before the pull starts no
/// process, and the pull reads `Cancelled`.
#[tokio::test]
async fn eac_grvn_a_pull_cancelled_before_it_starts_runs_nothing() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let mark = dir.path().join("pull-started");
    let program =
        docker_that_pulls(dir.path(), &format!("touch '{}'; exit 0", mark.to_string_lossy()));
    let seam = HostDockerCli::with_program(program.to_string_lossy().into_owned());
    let cancel = CancellationToken::new();
    cancel.cancel();

    assert_eq!(seam.pull_image("some/image:1", cancel).await, Ok(PullEnd::Cancelled));
    assert!(!mark.exists(), "no pull process started");
}

/// EAC-FR-38 (EAC-FR-17): an image that is already present starts no pull.
#[tokio::test]
async fn eac_grvn_a_present_image_starts_no_pull() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let mark = dir.path().join("pull-started");
    let program =
        stand_in(dir.path(), "exit 0", &format!("touch '{}'; exit 0", mark.to_string_lossy()));
    let seam = HostDockerCli::with_program(program.to_string_lossy().into_owned());

    let ready = ensure_image(&Silent, &seam, "some/image:1", &CancellationToken::new()).await;

    assert_eq!(ready, Ok(ImageReady::Present));
    assert!(!mark.exists(), "no pull was started");
}

/// EAC-FR-17: a pull client that cannot start is a machine without a
/// runtime, `Unavailable`, and not an unavailable image.
#[tokio::test]
async fn eac_grvn_a_pull_client_that_cannot_start_is_an_unavailable_runtime() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let seam = HostDockerCli::with_program(
        dir.path().join("no-such-docker").to_string_lossy().into_owned(),
    );
    assert_eq!(
        seam.pull_image("some/image:1", CancellationToken::new()).await,
        Err(RuntimeError::Unavailable)
    );

    // The inspect answers, and the client is gone before the pull.
    let other = tempfile::TempDir::new().expect("a directory");
    let program = stand_in(other.path(), &format!("rm -f \"$0\"; {NO_IMAGE}"), "exit 0");
    let seam = HostDockerCli::with_program(program.to_string_lossy().into_owned());
    let ready = ensure_image(&Silent, &seam, "some/image:1", &CancellationToken::new()).await;
    assert_eq!(ready, Err(RuntimeError::Unavailable));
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

/// A recording runtime with no image, whose pull ends as `end`. Where
/// `inspection` holds an error, the inspection of the image fails with it.
struct PullingRuntime {
    inner: Arc<RecordingRuntime>,
    end: Result<PullEnd, RuntimeError>,
    inspection: Option<RuntimeError>,
    pulls: std::sync::atomic::AtomicUsize,
}

impl DockerRuntime for PullingRuntime {
    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
        self.inner.ensure_available()
    }

    fn has_image<'a>(&'a self, image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
        match &self.inspection {
            Some(error) => {
                let error = error.clone();
                Box::pin(async move { Err(error) })
            }
            None => self.inner.has_image(image),
        }
    }

    fn pull_image<'a>(
        &'a self,
        _image: &'a str,
        cancel: CancellationToken,
    ) -> BoxFuture<'a, Result<PullEnd, RuntimeError>> {
        self.pulls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let end = self.end.clone();
        Box::pin(async move {
            if end == Ok(PullEnd::Cancelled) {
                cancel.cancel();
            }
            end
        })
    }

    fn run<'a>(
        &'a self,
        request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        self.inner.run(request)
    }

    fn remove_container<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<ContainerRemoval, RuntimeError>> {
        self.inner.remove_container(name)
    }
}

fn pulling(end: Result<PullEnd, RuntimeError>) -> (Arc<RecordingRuntime>, Arc<PullingRuntime>) {
    let inner = RecordingRuntime::broken(true, false, None);
    let runtime = PullingRuntime { inner: inner.clone(), end, inspection: None, pulls: 0.into() };
    (inner, Arc::new(runtime))
}

/// A runtime whose inspection of the image is not answered.
fn uninspectable() -> (Arc<RecordingRuntime>, Arc<PullingRuntime>) {
    let inner = RecordingRuntime::broken(true, false, None);
    let runtime = PullingRuntime {
        inner: inner.clone(),
        end: Ok(PullEnd::Pulled),
        inspection: Some(RuntimeError::Unavailable),
        pulls: 0.into(),
    };
    (inner, Arc::new(runtime))
}

/// EAC-FR-17, EAC-FR-38: an inspection that the runtime does not answer is no
/// answer about the image. No pull starts, the check is `Unavailable`, and a
/// WARN names the image.
#[tokio::test]
async fn eac_17_an_uninspectable_image_starts_no_pull() {
    let (_inner, runtime) = uninspectable();

    let ready =
        ensure_image(&Silent, runtime.as_ref(), "uninspectable/image:1", &CancellationToken::new())
            .await;

    assert_eq!(ready, Err(RuntimeError::Unavailable));
    assert_eq!(runtime.pulls.load(std::sync::atomic::Ordering::SeqCst), 0, "no pull");
    let filter: crate::logging::LogFilter =
        serde_json::from_value(serde_json::json!({ "query": "uninspectable/image:1" })).unwrap();
    let warned: Vec<_> = crate::logging::BUFFER
        .query(&filter, None, 5000)
        .expect("a page")
        .records
        .into_iter()
        .filter(|r| r.message == "configured image could not be inspected")
        .collect();
    assert_eq!(warned.len(), 1);
    assert_eq!(warned[0].level, crate::logging::LogLevel::Warn);
}

/// EAC-FR-17, EAC-FR-29: a refused inspection is logged by its kind. The
/// runtime's own words stay out of the record.
#[tokio::test]
async fn eac_29_a_refused_inspection_logs_its_kind_and_no_runtime_words() {
    let inner = RecordingRuntime::broken(true, false, None);
    let runtime = PullingRuntime {
        inner,
        end: Ok(PullEnd::Pulled),
        inspection: Some(RuntimeError::LaunchFailed("RUNTIMEWORDS-7731".to_string())),
        pulls: 0.into(),
    };

    let _ = ensure_image(&Silent, &runtime, "refused/image:1", &CancellationToken::new()).await;

    let filter: crate::logging::LogFilter =
        serde_json::from_value(serde_json::json!({ "query": "refused/image:1" })).unwrap();
    let warned: Vec<_> = crate::logging::BUFFER
        .query(&filter, None, 5000)
        .expect("a page")
        .records
        .into_iter()
        .filter(|r| r.message == "configured image could not be inspected")
        .collect();
    assert_eq!(warned.len(), 1);
    assert_eq!(warned[0].fields["error"], serde_json::json!("launch_failed"));
    assert!(!serde_json::to_string(&warned[0]).unwrap().contains("RUNTIMEWORDS-7731"));
}

/// EAC-FR-17: a launch whose image inspection is not answered is
/// `RuntimeUnavailable`. No pull starts and no container is created.
#[test]
fn eac_17_a_launch_whose_image_cannot_be_inspected_is_runtime_unavailable() {
    let harness = harness_for("claude_code");
    let (inner, runtime) = uninspectable();

    let error = launch_with(&harness, runtime.clone()).expect_err("no launch");

    assert!(matches!(error, AgentExecutionError::RuntimeUnavailable), "{error:?}");
    assert_eq!(runtime.pulls.load(std::sync::atomic::Ordering::SeqCst), 0, "no pull");
    assert!(inner.runs.lock().unwrap().is_empty(), "no container was created");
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
}

/// EAC-FR-GRVN (EAC-FR-25): a launch cancelled during its pull returns
/// `cancelled` with a null `response`, and creates no container.
#[test]
fn eac_grvn_a_launch_cancelled_during_its_pull_is_cancelled() {
    let harness = harness_for("claude_code");
    let (inner, runtime) = pulling(Ok(PullEnd::Cancelled));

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
    let (inner, runtime) = pulling(Ok(PullEnd::TimedOut));

    let error = launch_with(&harness, runtime).expect_err("no launch");

    assert!(matches!(error, AgentExecutionError::ImageUnavailable(_)), "{error:?}");
    assert!(inner.runs.lock().unwrap().is_empty(), "no container was created");
}

/// EAC-FR-17: a launch whose pull client cannot start is `RuntimeUnavailable`.
#[test]
fn eac_grvn_a_launch_whose_pull_client_cannot_start_is_runtime_unavailable() {
    let harness = harness_for("claude_code");
    let (inner, runtime) = pulling(Err(RuntimeError::Unavailable));

    let error = launch_with(&harness, runtime).expect_err("no launch");

    assert!(matches!(error, AgentExecutionError::RuntimeUnavailable), "{error:?}");
    assert!(inner.runs.lock().unwrap().is_empty(), "no container was created");
}

fn probe_with(
    harness: &Harness,
    runtime: Arc<PullingRuntime>,
) -> Result<ImageProbeOutcome, AgentExecutionError> {
    let executor =
        AgentCliExecutor::new(runtime).with_isolation(crate::isolation::ResolvedIsolation::None);
    let request = ImageProbeRequest {
        command: ProbeCommand::OpenSpecVersion,
        cancellation: CancellationToken::new(),
    };
    block_on(executor.probe_agent_image(&Silent, &harness.context(), request))
}

/// EAC-FR-GRVN (EAC-FR-WYYZ, EAC-FR-17): an image probe whose pull timed out
/// or failed is `ImageUnavailable`, as a launch is.
#[test]
fn eac_grvn_an_image_probe_whose_pull_timed_out_or_failed_is_image_unavailable() {
    let harness = harness_for("claude_code");
    for end in [PullEnd::TimedOut, PullEnd::Failed(None)] {
        let (inner, runtime) = pulling(Ok(end.clone()));
        let error = probe_with(&harness, runtime).expect_err("no probe");
        assert!(matches!(error, AgentExecutionError::ImageUnavailable(_)), "{end:?}: {error:?}");
        assert!(inner.runs.lock().unwrap().is_empty(), "no container was created");
    }
}

/// EAC-FR-GRVN (EAC-FR-WYYZ): an image probe cancelled during its pull ends
/// as cancelled, and creates no container.
#[test]
fn eac_grvn_an_image_probe_cancelled_during_its_pull_is_cancelled() {
    let harness = harness_for("claude_code");
    let (inner, runtime) = pulling(Ok(PullEnd::Cancelled));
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

/// EAC-FR-GRVN (EAC-FR-17): a refused CLI pull gives the runtime's own words
/// as its cause, and a silent one gives none.
#[tokio::test]
async fn eac_grvn_a_refused_cli_pull_gives_the_stderr_of_the_runtime_as_its_cause() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let refused = docker_that_pulls(
        dir.path(),
        "echo 'Error response from daemon: manifest for some/image:1 not found' >&2; exit 1",
    );
    let seam = HostDockerCli::with_program(refused.to_string_lossy().into_owned());
    assert_eq!(
        seam.pull_image("some/image:1", CancellationToken::new()).await,
        Ok(PullEnd::Failed(Some(
            "Error response from daemon: manifest for some/image:1 not found".to_string()
        )))
    );

    let silent = tempfile::TempDir::new().expect("a directory");
    let program = docker_that_pulls(silent.path(), "exit 1");
    let seam = HostDockerCli::with_program(program.to_string_lossy().into_owned());
    assert_eq!(
        seam.pull_image("some/image:1", CancellationToken::new()).await,
        Ok(PullEnd::Failed(None))
    );
}

/// EAC-FR-17: only an inspect answer that names the image as absent is an
/// absent image. Any other failed inspect is a runtime that did not answer,
/// and no pull starts on it.
#[test]
fn eac_17_only_a_named_absence_is_an_absent_image() {
    use crate::tools::agent_exec::runtime::image_presence;
    assert_eq!(image_presence(true, b""), Ok(true));
    for absent in [
        &b"Error: No such image: some/image:1\n"[..],
        b"Error response from daemon: No such image: some/image:1",
        b"Error: No such object: some/image:1",
        b"Error: some/image:1: image not known",
    ] {
        assert_eq!(image_presence(false, absent), Ok(false), "{}", String::from_utf8_lossy(absent));
    }
    for unanswered in [
        &b""[..],
        b"Cannot connect to the Docker daemon at unix:///var/run/docker.sock.",
        b"permission denied while trying to connect to the Docker daemon socket",
    ] {
        assert_eq!(image_presence(false, unanswered), Err(RuntimeError::Unavailable));
    }
}

/// EAC-FR-17: a CLI whose inspect fails for a reason other than an absent
/// image starts no pull.
#[tokio::test]
async fn eac_17_an_inspect_that_fails_for_another_reason_starts_no_pull() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let mark = dir.path().join("pulled");
    let program = stand_in(
        dir.path(),
        "echo 'Cannot connect to the Docker daemon' >&2; exit 1",
        &format!("touch '{}'; exit 0", mark.to_string_lossy()),
    );
    let seam = HostDockerCli::with_program(program.to_string_lossy().into_owned());
    let ready = ensure_image(&Silent, &seam, "some/image:1", &CancellationToken::new()).await;
    assert_eq!(ready, Err(RuntimeError::Unavailable));
    assert!(!mark.exists(), "no pull started");
}
