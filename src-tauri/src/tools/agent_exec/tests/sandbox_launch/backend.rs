//! EAC-FR-FNMI: a graduation launch hands the sandbox whether the project
//! builds the image from its own Dockerfile, so a Docker backend that does not
//! answer stops the launch of such an image and boots nothing.

use super::*;
use crate::tools::agent_exec::sandbox::{ImageExporter, ImageIdError};

/// A project whose image for every vendor is built from its own Dockerfile.
/// It records each reference it was asked about.
#[derive(Default)]
struct LocalImages {
    asked: StdMutex<Vec<String>>,
}

impl VendorImageSource for LocalImages {
    fn image_for(&self, vendor: &str) -> Result<String, String> {
        Ok(test_image_reference(vendor))
    }

    fn built_locally(&self, reference: &str) -> bool {
        self.asked.lock().unwrap().push(reference.to_string());
        true
    }
}

/// A Docker backend that does not answer.
struct SilentBackend;

impl ImageExporter for SilentBackend {
    fn image_id<'a>(&'a self, _reference: &'a str) -> BoxFuture<'a, Result<String, ImageIdError>> {
        Box::pin(async {
            Err(ImageIdError::Unavailable("Cannot connect to the Docker daemon".into()))
        })
    }

    fn export<'a>(
        &'a self,
        _reference: &'a str,
        _destination: &'a std::path::Path,
        _fs: &'a crate::fs::FsAccess,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Err("no export from a silent backend".to_string()) })
    }
}

fn launch_with(
    harness: &Harness,
    images: &dyn VendorImageSource,
    docker: Arc<RecordingRuntime>,
    sandbox: Arc<RecordingSandbox>,
) -> Result<AgentExecution, AgentExecutionError> {
    let executor = AgentCliExecutor::new(docker)
        .with_session_state_root(harness.sessions_root())
        .with_isolation(microsandbox())
        .with_sandbox_pool(Arc::new(SandboxPool::new(sandbox)))
        .with_image_exporter(Arc::new(SilentBackend));
    let context = LaunchContext { images, ..harness.context() };
    block_on(executor.execute_agent_cli(
        &Silent,
        &context,
        AgentExecutionRequest {
            stage_overrides: None,
            steering: None,
            permissions: None,
            author_desk: None,
            pull_request_desk: None,
            exchange: None,
            sandbox_scope: scope(),
            turn_kind: TurnKind::Work,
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

// EAC-FR-FNMI, EAC-FR-NCSA: the launch asks the project about the very
// reference it boots, and for an image the project builds, a Docker backend
// that does not answer fails the launch as `docker_backend_unavailable`. No VM
// boots, no process runs, and no container is created.
#[test]
fn a_locally_built_image_with_a_silent_backend_fails_the_launch() {
    let harness = harness_for("claude_code");
    let images = LocalImages::default();
    let docker = RecordingRuntime::replying(&valid_claude_stdout());
    let sandbox = RecordingSandbox::replying(&valid_claude_stdout());
    let error = launch_with(&harness, &images, docker.clone(), sandbox.clone()).unwrap_err();
    assert!(
        matches!(
            error,
            AgentExecutionError::SandboxLaunchFailed(ref failure)
                if failure.cause == SandboxFailureCause::DockerBackendUnavailable
                    && failure.message == "Cannot connect to the Docker daemon"
        ),
        "{error:?}"
    );
    assert_eq!(*images.asked.lock().unwrap(), vec![test_image_reference("claude_code")]);
    assert!(sandbox.boots.lock().unwrap().is_empty());
    assert!(sandbox.processes.lock().unwrap().is_empty());
    assert_eq!(docker.launched(), 0);
}

// EAC-FR-QULL: an image the project does not build from its own Dockerfile
// boots from a registry also where the backend does not answer.
#[test]
fn a_registry_image_with_a_silent_backend_boots_from_a_registry() {
    let harness = harness_for("claude_code");
    let sandbox = RecordingSandbox::replying(&valid_claude_stdout());
    launch_with(&harness, &TEST_IMAGES, RecordingRuntime::replying(""), sandbox.clone())
        .expect("runs");
    let boots = sandbox.boots.lock().unwrap();
    assert_eq!(boots.len(), 1);
    assert_eq!(boots[0].2, BootImage::Registry(test_image_reference("claude_code")));
}
