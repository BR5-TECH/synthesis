//! A Docker backend that does not answer, for an image that the project builds
//! from its own Dockerfile (EAC-FR-FNMI) and for any other image (EAC-FR-QULL).

use super::*;

/// A Docker backend that answers `id` for every reference.
fn backend(id: Result<String, ImageIdError>) -> Arc<StubExporter> {
    Arc::new(StubExporter {
        id,
        exports: StdMutex::new(0),
        exported: StdMutex::new(Vec::new()),
        fail_export: false,
    })
}

fn silent_backend() -> Arc<StubExporter> {
    backend(Err(ImageIdError::Unavailable("Cannot connect to the Docker daemon".into())))
}

/// One launch of `image` with `exporter`, the image built on this machine
/// where `built_locally` is set.
fn launch_with(
    runtime: &Arc<RecordingSandbox>,
    image: &str,
    exporter: &Arc<StubExporter>,
    built_locally: bool,
) -> Result<RuntimeOutcome, SandboxLaunchError> {
    let fx = fixture();
    let pool = SandboxPool::new(runtime.clone());
    let s = settings();
    let spec = spec(image, "/w/backend");
    let exporter: Arc<dyn ImageExporter> = exporter.clone();
    let launch = SandboxLaunch { built_locally, ..launch(&fx, "vm-a", &spec, &s, Some(exporter)) };
    block_on(pool.launch(&Silent, launch, process(&[])))
}

// EAC-FR-FNMI, EAC-FR-NCSA: an image that the project builds from its own
// Dockerfile, with a Docker backend that does not answer, fails the launch as
// `docker_backend_unavailable` with the backend's message. No VM boots, from a
// registry or from anything the sandbox runtime already stores, and nothing is
// exported.
#[test]
fn a_silent_backend_fails_the_launch_of_a_locally_built_image() {
    let runtime = RecordingSandbox::with_boots(Vec::new());
    let exporter = silent_backend();
    let error = launch_with(&runtime, "claude-code:latest", &exporter, true).unwrap_err();
    assert_eq!(
        error,
        SandboxLaunchError::Sandbox(SandboxFailure {
            cause: SandboxFailureCause::DockerBackendUnavailable,
            message: "Cannot connect to the Docker daemon".into(),
        })
    );
    let calls = runtime.calls();
    assert!(calls.iter().all(|call| !matches!(call, Call::Boot(..) | Call::Load(..))), "{calls:?}");
    assert!(calls.iter().all(|call| !matches!(call, Call::Run(..))), "{calls:?}");
    assert_eq!(*exporter.exports.lock().unwrap(), 0);
}

// EAC-FR-FNMI: a refused launch leaves the scope with no VM, so the next
// launch through the same pool asks the backend again and, when it answers,
// boots from its export.
#[test]
fn a_launch_after_the_backend_answers_again_boots_from_the_export() {
    let fx = fixture();
    let runtime = RecordingSandbox::with_boots(Vec::new());
    let pool = SandboxPool::new(runtime.clone());
    let s = settings();
    let spec = spec("claude-code:latest", "/w/backend");
    let launch_through = |exporter: Arc<StubExporter>| {
        let exporter: Arc<dyn ImageExporter> = exporter;
        let launch =
            SandboxLaunch { built_locally: true, ..launch(&fx, "vm-a", &spec, &s, Some(exporter)) };
        block_on(pool.launch(&Silent, launch, process(&[])))
    };

    launch_through(silent_backend()).unwrap_err();
    assert!(runtime.calls().is_empty(), "{:?}", runtime.calls());

    let answering = backend(Ok("sha256:abc123".into()));
    launch_through(answering.clone()).unwrap();
    let loaded = images::export_reference("claude-code:latest", "sha256:abc123");
    let calls = runtime.calls();
    let load = calls.iter().position(|call| matches!(call, Call::Load(..))).expect("a load");
    let boot = calls
        .iter()
        .position(|call| *call == Call::Boot("vm-a".into(), BootImage::Loaded(loaded.clone())))
        .expect("a boot from the export");
    assert!(load < boot, "{calls:?}");
    assert_eq!(*answering.exports.lock().unwrap(), 1);
}

// EAC-FR-QULL: where no Docker backend is verified, a locally built image boots
// from the configured reference through a registry.
#[test]
fn a_locally_built_image_with_no_verified_backend_boots_from_a_registry() {
    let fx = fixture();
    let runtime = RecordingSandbox::with_boots(Vec::new());
    let pool = SandboxPool::new(runtime.clone());
    let s = settings();
    let spec = spec("claude-code:latest", "/w/backend");
    let launch = SandboxLaunch { built_locally: true, ..launch(&fx, "vm-a", &spec, &s, None) };
    block_on(pool.launch(&Silent, launch, process(&[]))).unwrap();
    assert_eq!(
        runtime.calls()[0],
        Call::Boot("vm-a".into(), BootImage::Registry("claude-code:latest".into()))
    );
}

// EAC-FR-QULL, EAC-FR-FNMI: a locally built image that the backend answers it
// does not hold still boots from the configured reference through a registry.
#[test]
fn a_locally_built_image_the_backend_does_not_hold_boots_from_a_registry() {
    let runtime = RecordingSandbox::with_boots(Vec::new());
    let exporter = backend(Err(ImageIdError::Absent("no such image".into())));
    launch_with(&runtime, "claude-code:latest", &exporter, true).unwrap();
    assert_eq!(
        runtime.calls()[0],
        Call::Boot("vm-a".into(), BootImage::Registry("claude-code:latest".into()))
    );
}

// EAC-FR-QULL: an image that the project does not build from a Dockerfile of
// its own boots from a registry also where the backend does not answer.
#[test]
fn a_silent_backend_leaves_a_registry_image_on_the_registry() {
    let runtime = RecordingSandbox::with_boots(Vec::new());
    launch_with(&runtime, "registry.example/agent:1", &silent_backend(), false).unwrap();
    assert_eq!(
        runtime.calls()[0],
        Call::Boot("vm-a".into(), BootImage::Registry("registry.example/agent:1".into()))
    );
}
