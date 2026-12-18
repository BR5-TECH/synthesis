//! The container of an `acp_stdio` agent (EAP-FR-KGSE, PAB-FR-BIGE).
//!
//! A long-lived process with piped stdin and stdout, started through the
//! machine's isolation runtime. The seam is [`StdioContainerLauncher`], so a
//! test binds an in-process agent and no container runtime is needed.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{one_line, BoxFuture, TransportError};
use crate::tools::agent_exec::runtime::{
    CancellationToken, DockerRuntime, HostDockerCli, PullEnd, RuntimeError,
};

/// PAB-FR-BIGE: a runtime message is cut to this many characters.
pub const MESSAGE_LIMIT: usize = 300;

/// The most bytes of stderr a handle keeps, from the end.
const STDERR_TAIL_BYTES: usize = 64 * 1024;

/// How long a handle waits for the container to end before it reads why it
/// could not start.
const EXIT_WAIT: Duration = Duration::from_secs(10);

/// One container to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StdioContainerSpec {
    /// The container name, unique for this start.
    pub name: String,
    pub image: String,
    /// The argument vector the container runs (PAB-FR-VCUB).
    pub command: Vec<String>,
    /// `NAME=value` entries of the backend (PAB-FR-ECTM). Author configuration,
    /// not credentials, so they are passed by value.
    pub env_vars: Vec<String>,
}

/// A running container with its stdio.
pub struct StdioContainer {
    pub stdin: Box<dyn tokio::io::AsyncWrite + Send + Unpin>,
    pub stdout: Box<dyn tokio::io::AsyncRead + Send + Unpin>,
    pub handle: Box<dyn StdioContainerHandle>,
}

/// What a running container gives besides its stdio.
pub trait StdioContainerHandle: Send {
    /// PAB-FR-BIGE: where the container ended because it could not start, the
    /// runtime's message, on one line and cut to [`MESSAGE_LIMIT`]. `None`
    /// where it started.
    fn start_failure(&mut self) -> BoxFuture<'_, Option<String>>;
    /// Remove the container, whatever state it is in. It never fails.
    fn remove(self: Box<Self>) -> BoxFuture<'static, ()>;
}

/// Starts the container of an `acp_stdio` backend.
pub trait StdioContainerLauncher: Send + Sync {
    /// Start `spec`, pulling its image where it is absent. An image that the
    /// runtime cannot pull or start is [`TransportError::ImageUnavailable`].
    fn start(
        &self,
        spec: StdioContainerSpec,
    ) -> BoxFuture<'_, Result<StdioContainer, TransportError>>;
}

/// The message of a runtime that could not give an image.
fn unavailable(message: &str) -> TransportError {
    TransportError::ImageUnavailable(one_line(message, MESSAGE_LIMIT))
}

/// PAB-FR-BIGE: the launcher of the machine's isolation runtime.
///
/// The Docker backend the author verified starts the container (GSS-FR-40).
/// The Microsandbox isolation has no stdio seam yet, so under it every start
/// is refused with a message that says so.
pub fn production_launcher(
    store: &crate::global_settings::GlobalSettingsStore,
) -> Box<dyn StdioContainerLauncher> {
    if matches!(
        crate::isolation::resolve_isolation(store),
        Ok(crate::isolation::ResolvedIsolation::Microsandbox(_))
    ) {
        return Box::new(Refusing("the Microsandbox isolation cannot run a stdio agent yet"));
    }
    match crate::docker::resolve_docker_backend(store) {
        Ok(crate::docker::ResolvedDockerBackend::Cli { path }) => {
            Box::new(DockerCliLauncher { program: path })
        }
        Ok(crate::docker::ResolvedDockerBackend::Engine { endpoint }) => {
            Box::new(EngineLauncher { endpoint })
        }
        Err(_) => Box::new(Refusing("the Docker backend is not verified")),
    }
}

/// A launcher that refuses every start with one message.
struct Refusing(&'static str);

impl StdioContainerLauncher for Refusing {
    fn start(
        &self,
        _spec: StdioContainerSpec,
    ) -> BoxFuture<'_, Result<StdioContainer, TransportError>> {
        let message = self.0;
        Box::pin(async move { Err(unavailable(message)) })
    }
}

/// Pull the image where the runtime does not hold it.
async fn ensure_image(runtime: &dyn DockerRuntime, image: &str) -> Result<(), TransportError> {
    match runtime.has_image(image).await {
        Ok(true) => return Ok(()),
        Ok(false) => {}
        Err(RuntimeError::Unavailable) => {
            return Err(unavailable("the container runtime is not available"))
        }
        Err(RuntimeError::LaunchFailed(message)) => return Err(unavailable(&message)),
        Err(RuntimeError::ImageUnavailable) => {}
    }
    match runtime.pull_image(image, CancellationToken::new()).await {
        Ok(PullEnd::Pulled) => Ok(()),
        Ok(PullEnd::Failed(cause)) => {
            Err(unavailable(cause.as_deref().unwrap_or("the image could not be pulled")))
        }
        Ok(PullEnd::TimedOut) => Err(unavailable("the image pull did not end in time")),
        Ok(PullEnd::Cancelled) => Err(unavailable("the image pull was cancelled")),
        Err(_) => Err(unavailable("the image could not be pulled")),
    }
}

// ---------------------------------------------------------------------------
// The Docker CLI
// ---------------------------------------------------------------------------

/// Starts the container through the Docker CLI the author verified.
pub struct DockerCliLauncher {
    pub program: String,
}

/// The argument vector of `docker run` for `spec`. Each variable is forwarded
/// by name, and its value is set on the client's own environment.
pub fn docker_run_args(spec: &StdioContainerSpec) -> Vec<String> {
    let mut args: Vec<String> =
        ["run", "-i", "--rm", "--name", spec.name.as_str()].iter().map(|s| s.to_string()).collect();
    for entry in &spec.env_vars {
        if let Some((name, _)) = entry.split_once('=') {
            args.push("--env".to_string());
            args.push(name.to_string());
        }
    }
    args.push(spec.image.clone());
    args.extend(spec.command.iter().cloned());
    args
}

impl StdioContainerLauncher for DockerCliLauncher {
    fn start(
        &self,
        spec: StdioContainerSpec,
    ) -> BoxFuture<'_, Result<StdioContainer, TransportError>> {
        Box::pin(async move {
            let runtime = HostDockerCli::with_program(self.program.clone());
            ensure_image(&runtime, &spec.image).await?;
            let mut command = tokio::process::Command::new(&self.program);
            command
                .args(docker_run_args(&spec))
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true);
            for entry in &spec.env_vars {
                if let Some((name, value)) = entry.split_once('=') {
                    command.env(name, value);
                }
            }
            let mut child = command.spawn().map_err(|e| unavailable(&e.to_string()))?;
            let stdin = child.stdin.take().ok_or_else(|| unavailable("no stdin"))?;
            let stdout = child.stdout.take().ok_or_else(|| unavailable("no stdout"))?;
            let stderr = child.stderr.take();
            let tail = Arc::new(Mutex::new(Vec::new()));
            let tail_done = stderr.map(|stderr| collect_tail(Box::new(stderr), tail.clone()));
            Ok(StdioContainer {
                stdin: Box::new(stdin),
                stdout: Box::new(stdout),
                handle: Box::new(CliHandle {
                    child,
                    tail,
                    tail_done,
                    program: self.program.clone(),
                    name: spec.name,
                }),
            })
        })
    }
}

/// Keep the end of a stream, at most [`STDERR_TAIL_BYTES`] bytes.
fn collect_tail(
    mut stream: Box<dyn tokio::io::AsyncRead + Send + Unpin>,
    tail: Arc<Mutex<Vec<u8>>>,
) -> tokio::task::JoinHandle<()> {
    use tokio::io::AsyncReadExt;
    tokio::spawn(async move {
        let mut buffer = [0u8; 4096];
        while let Ok(read) = stream.read(&mut buffer).await {
            if read == 0 {
                break;
            }
            let mut held = tail.lock().unwrap_or_else(|e| e.into_inner());
            held.extend_from_slice(&buffer[..read]);
            let excess = held.len().saturating_sub(STDERR_TAIL_BYTES);
            held.drain(..excess);
        }
    })
}

struct CliHandle {
    child: tokio::process::Child,
    tail: Arc<Mutex<Vec<u8>>>,
    /// Ends when stderr ends, so the message is whole when it is read.
    tail_done: Option<tokio::task::JoinHandle<()>>,
    program: String,
    name: String,
}

impl StdioContainerHandle for CliHandle {
    fn start_failure(&mut self) -> BoxFuture<'_, Option<String>> {
        Box::pin(async move {
            let status = tokio::time::timeout(EXIT_WAIT, self.child.wait()).await.ok()?.ok()?;
            // `docker run` itself fails with 125, and with 126 or 127 where
            // the command cannot be run in the image.
            let code = status.code()?;
            if !(125..=127).contains(&code) {
                return None;
            }
            if let Some(done) = self.tail_done.take() {
                let _ = tokio::time::timeout(EXIT_WAIT, done).await;
            }
            let held = self.tail.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let text = String::from_utf8_lossy(&held).into_owned();
            Some(one_line(
                if text.trim().is_empty() { "the container could not start" } else { &text },
                MESSAGE_LIMIT,
            ))
        })
    }

    fn remove(mut self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            let _ = self.child.start_kill();
            let _ = tokio::time::timeout(EXIT_WAIT, self.child.wait()).await;
            let runtime = HostDockerCli::with_program(self.program.clone());
            let _ = runtime.remove_container(&self.name).await;
        })
    }
}

// ---------------------------------------------------------------------------
// The Docker Engine
// ---------------------------------------------------------------------------

/// Starts the container through the Docker Engine the author verified.
pub struct EngineLauncher {
    #[cfg_attr(test, allow(dead_code))]
    pub endpoint: crate::docker::DockerEndpoint,
}

#[cfg(test)]
impl StdioContainerLauncher for EngineLauncher {
    /// Under `cfg(test)` the Engine is never reached, as in `BollardDocker`.
    fn start(
        &self,
        _spec: StdioContainerSpec,
    ) -> BoxFuture<'_, Result<StdioContainer, TransportError>> {
        Box::pin(async move { Err(unavailable("no Docker Engine under test")) })
    }
}

#[cfg(not(test))]
impl StdioContainerLauncher for EngineLauncher {
    fn start(
        &self,
        spec: StdioContainerSpec,
    ) -> BoxFuture<'_, Result<StdioContainer, TransportError>> {
        Box::pin(engine::start(self.endpoint.clone(), spec))
    }
}

#[cfg(not(test))]
mod engine {
    use super::*;
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;

    const CONTROL: Duration = Duration::from_secs(30);

    pub(super) async fn start(
        endpoint: crate::docker::DockerEndpoint,
        spec: StdioContainerSpec,
    ) -> Result<StdioContainer, TransportError> {
        let runtime = crate::tools::agent_exec::runtime::BollardDocker::new(endpoint.clone());
        ensure_image(&runtime, &spec.image).await?;
        let docker = crate::docker::connect(&endpoint, crate::docker::connect_bound(CONTROL))
            .map_err(|_| unavailable("the Docker Engine is not available"))?;
        let config = bollard::models::ContainerCreateBody {
            image: Some(spec.image.clone()),
            cmd: Some(spec.command.clone()),
            env: Some(spec.env_vars.clone()),
            open_stdin: Some(true),
            stdin_once: Some(true),
            attach_stdin: Some(true),
            attach_stdout: Some(true),
            attach_stderr: Some(true),
            tty: Some(false),
            ..Default::default()
        };
        let create = bollard::query_parameters::CreateContainerOptionsBuilder::default()
            .name(&spec.name)
            .build();
        docker
            .create_container(Some(create), config)
            .await
            .map_err(|e| unavailable(&e.to_string()))?;
        let attach = bollard::query_parameters::AttachContainerOptionsBuilder::default()
            .stream(true)
            .stdin(true)
            .stdout(true)
            .stderr(true)
            .build();
        let attached = match docker.attach_container(&spec.name, Some(attach)).await {
            Ok(attached) => attached,
            Err(e) => {
                remove(&docker, &spec.name).await;
                return Err(unavailable(&e.to_string()));
            }
        };
        if let Err(e) = docker
            .start_container(&spec.name, None::<bollard::query_parameters::StartContainerOptions>)
            .await
        {
            remove(&docker, &spec.name).await;
            return Err(unavailable(&e.to_string()));
        }
        // The attached output mixes both streams; stdout goes to a pipe the
        // transport reads. Stderr is the executor's to read (EAP-FR-QJIB).
        let (mut writer, reader) = tokio::io::duplex(64 * 1024);
        let mut output = attached.output;
        tokio::spawn(async move {
            while let Some(Ok(item)) = output.next().await {
                if let bollard::container::LogOutput::StdOut { message } = item {
                    if writer.write_all(&message).await.is_err() {
                        break;
                    }
                }
            }
        });
        Ok(StdioContainer {
            stdin: Box::new(attached.input),
            stdout: Box::new(reader),
            handle: Box::new(EngineHandle { docker, name: spec.name }),
        })
    }

    async fn remove(docker: &bollard::Docker, name: &str) {
        let options =
            bollard::query_parameters::RemoveContainerOptionsBuilder::default().force(true).build();
        let _ = docker.remove_container(name, Some(options)).await;
    }

    struct EngineHandle {
        docker: bollard::Docker,
        name: String,
    }

    impl StdioContainerHandle for EngineHandle {
        fn start_failure(&mut self) -> BoxFuture<'_, Option<String>> {
            // The Engine refuses a container that cannot start at
            // `start_container`, which `start` already reports.
            Box::pin(async { None })
        }

        fn remove(self: Box<Self>) -> BoxFuture<'static, ()> {
            Box::pin(async move { remove(&self.docker, &self.name).await })
        }
    }
}
