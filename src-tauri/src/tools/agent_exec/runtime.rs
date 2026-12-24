//! The Docker runtime seam (EAC-FR-17).
//!
//! Every container operation goes through [`DockerRuntime`] rather than through
//! a process spawn at a call site. Production binds it to the host Docker CLI;
//! a test binds it to a double that asserts the exact argument vector and the
//! exact stdin bytes and replays a configured stdout, stderr, and exit status.
//!
//! That seam is what lets `../infra/ACM-agentic-cli-mock.md` stand in for the
//! runtime — its `docker` adapter validates a whole `docker run` vector, which
//! carries the vendor's own vector as its tail — **without any production path
//! changing** (AVI-FR-12). Integration resolution, descriptor selection, and
//! argument generation are identical under test and in a shipped build; the
//! only substitution is which program the seam launches.
//!
//! ## Why availability, image, and launch are three failures
//!
//! A machine with no Docker, a machine without the pinned image, and a machine
//! that refused this particular container each call for a different correction
//! by whoever is looking at the loop that failed. Collapsing them into one
//! "docker failed" would make the log record useless at exactly the moment it
//! is read.

use crate::embeddings::InheritedEnvironment;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;

use super::descriptor::{docker_search_paths, DOCKER_PROGRAM};
use super::final_event::{observer_of, FinalEventRule, FinalEventWatch};
use crate::agentic::SecretString;

/// How often the cancellation flag is looked at while a container runs.
const CANCEL_POLL: Duration = Duration::from_millis(50);
/// How long the runtime is given to answer a liveness or image query.
const CONTROL_TIMEOUT: Duration = Duration::from_secs(30);
/// EAC-FR-GRVN: how long one pull of a configured image may take.
///
/// A pull can move gigabytes on a slow link, so it does not use the bound of
/// a control query.
pub const PULL_TIMEOUT: Duration = Duration::from_secs(45 * 60);
/// How long one candidate program is given to say that it is there.
///
/// Shorter than a control query on purpose: this asks the client alone whether
/// it exists, which needs no daemon, and several candidates may be tried in a
/// row before the seam gives up.
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(5);

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

mod capture;
mod engine;
pub(super) mod export;
mod pull;
mod sealed;
mod volumes;

pub use crate::implementation_agents::CancellationToken;
use capture::read_bounded;
pub(in crate::tools::agent_exec) use capture::StreamCapture;
#[cfg(test)]
pub(crate) use engine::refused_removal;
pub use engine::BollardDocker;
pub(crate) use engine::{engine_config, engine_env};
pub use sealed::SealedDocker;
pub use volumes::BuildVolume;

/// Which of the child's two streams a line arrived on (EAC-FR-32).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamChannel {
    Stdout,
    Stderr,
}

impl StreamChannel {
    pub fn as_str(self) -> &'static str {
        match self {
            StreamChannel::Stdout => "stdout",
            StreamChannel::Stderr => "stderr",
        }
    }
}

/// Someone watching a run while it happens (EAC-FR-32).
///
/// The runtime hands over each complete line the moment it has one, rather than
/// at exit. Both pinned CLIs write a line per event as they work, so a turn that
/// takes a quarter of an hour is otherwise a quarter of an hour of silence
/// followed by one document — and a turn that never finishes is silence and
/// nothing else.
///
/// Deliberately a line rather than a chunk: an observer's whole job is reading
/// one event at a time, and a chunk boundary falls wherever the pipe filled.
///
/// The runtime calls this on the thread pumping the pipe, so an implementation
/// that blocks is an implementation that stops draining the child.
pub trait StreamObserver: Send + Sync {
    /// One line, without its terminator. Not necessarily valid UTF-8, and not
    /// necessarily whole: a line that reached [`LIMIT_OBSERVED_LINE`] is handed
    /// over at that bound with `whole` false, so a CLI that writes an
    /// unterminated megabyte cannot grow the buffer holding it.
    fn line(&self, channel: StreamChannel, bytes: &[u8], whole: bool);
}

/// The longest line an observer is handed in one piece.
///
/// A bound on the *reassembly* buffer rather than on the capture, which
/// `stdout_limit` and `stderr_limit` already bound. Well above any event either
/// pinned CLI emits — a Claude Code assistant event carrying a large tool result
/// is tens of kilobytes — and far below a size worth holding for a stream that
/// turns out to have no line ending at all.
pub const LIMIT_OBSERVED_LINE: usize = 256 * 1024;

/// One stream, captured up to its bound (EAC-FR-23).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CapturedStream {
    pub bytes: Vec<u8>,
    /// Whether the bound was reached, so what is held is a prefix. A truncated
    /// stdout is never parsed for an envelope.
    pub truncated: bool,
}

impl CapturedStream {
    pub fn as_utf8(&self) -> Option<&str> {
        std::str::from_utf8(&self.bytes).ok()
    }
}

/// How a run ended, from the runtime's point of view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunEnd {
    /// The child exited on its own.
    Exited,
    /// The deadline elapsed and the child was killed.
    TimedOut,
    /// The caller cancelled and the child was killed.
    Cancelled,
    /// The child died without an exit code — a signal from outside.
    Terminated,
    /// EAC-FR-HZIE: the child wrote its final event, still ran when the grace
    /// ended, and was killed. The run is read as a clean exit.
    EndedAfterFinalEvent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeOutcome {
    pub end: RunEnd,
    pub exit_code: Option<i32>,
    pub stdout: CapturedStream,
    pub stderr: CapturedStream,
    /// EAC-FR-KWXB / DVC-FR-TQHM: the process was killed, and its end, or the
    /// end of every process it started, could not be confirmed.
    pub stop_unconfirmed: bool,
}

/// EAC-FR-17: three distinct ways the runtime itself can fail a launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuntimeError {
    /// No Docker-compatible runtime, or one that will not answer.
    Unavailable,
    /// The pinned image is absent and could not be pulled.
    ImageUnavailable,
    /// The runtime refused to create or start this container.
    LaunchFailed(String),
}

impl RuntimeError {
    /// A short, stable token for a log field. It carries none of the runtime's
    /// own words (EAC-FR-29).
    pub fn kind(&self) -> &'static str {
        match self {
            RuntimeError::Unavailable => "runtime_unavailable",
            RuntimeError::ImageUnavailable => "image_unavailable",
            RuntimeError::LaunchFailed(_) => "launch_failed",
        }
    }
}

/// EAC-FR-26, EAC-FR-QMVT: what the runtime answers to one removal that it did
/// not refuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerRemoval {
    /// The container is gone.
    Gone,
    /// The runtime already removes the container, which still exists.
    InProgress,
}

/// EAC-FR-GRVN: how one pull of a configured image ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PullEnd {
    /// The image is now in the local image store.
    Pulled,
    /// The runtime could not find or fetch the image. The cause is the
    /// runtime's own words, on one line and bounded, or `None` where it gave
    /// none. It names the image and the registry, and no credential: this
    /// application authenticates to no registry.
    Failed(Option<String>),
    /// The pull did not end in [`PULL_TIMEOUT`] and was stopped.
    TimedOut,
    /// The caller cancelled the launch during the pull, and the pull was
    /// stopped.
    Cancelled,
}

/// One container launch, fully described.
pub struct RunRequest<'a> {
    pub argv: &'a [String],
    /// EAC-FR-39: the same launch, described structurally rather than as the
    /// Docker CLI's rendering of it, so a backend that does not take an
    /// argument vector creates the *same* container.
    ///
    /// `None` where there is no container at all: the seam is also what a test
    /// drives a plain child process through, to exercise the waiter, the
    /// reader, the timeout, and the cancellation without a container runtime on
    /// the machine. Production always carries one.
    pub container: Option<&'a super::descriptor::ContainerSpec>,
    /// Variables set on the *docker client's* environment, whose values
    /// `--env NAME` then forwards into the container. The secret never reaches
    /// `argv` (EAC-FR-15).
    pub env: &'a BTreeMap<String, SecretString>,
    pub stdin: &'a [u8],
    pub timeout: Duration,
    pub cancel: CancellationToken,
    pub stdout_limit: usize,
    pub stderr_limit: usize,
    /// EAC-FR-32: who watches the run as it happens. `None` runs exactly as
    /// before — the capture is unchanged either way, so what an observer sees is
    /// an addition to the outcome rather than a substitute for it.
    pub observer: Option<&'a dyn StreamObserver>,
    /// EAC-FR-HZIE: the vendor's final event and its grace. `None` for a
    /// vendor that declares none, and for a run that is not an agent turn.
    pub final_event: Option<FinalEventRule>,
}

pub trait DockerRuntime: Send + Sync {
    /// Is there a usable runtime on this machine at all?
    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>>;

    /// EAC-FR-37: the program this seam settled on, once an operation has
    /// resolved one, for the record that says what was tried.
    ///
    /// A seam that runs no host program has none to name.
    fn resolved_program(&self) -> Option<String> {
        None
    }

    /// EAC-FR-38: is the configured image in the local image store?
    fn has_image<'a>(&'a self, image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>>;

    /// The entrypoint of a present image, for a program that runs in its place
    /// and starts it.
    fn image_entrypoint<'a>(
        &'a self,
        image: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, RuntimeError>> {
        let _ = image;
        Box::pin(async move { Err(RuntimeError::LaunchFailed("no image can be read".to_string())) })
    }

    /// EAC-FR-GRVN: pull the configured image, bounded by [`PULL_TIMEOUT`],
    /// and stop when `cancel` is cancelled.
    ///
    /// A seam that reaches no registry pulls nothing, so its pull fails.
    fn pull_image<'a>(
        &'a self,
        image: &'a str,
        cancel: CancellationToken,
    ) -> BoxFuture<'a, Result<PullEnd, RuntimeError>> {
        let _ = (image, cancel);
        Box::pin(async move { Ok(PullEnd::Failed(None)) })
    }

    fn run<'a>(
        &'a self,
        request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>>;

    /// EAC-FR-26: confirm the container is gone, whatever path the run took
    /// out. `--rm` covers a clean exit; a killed client does not necessarily
    /// take the container with it, so removal is asked for explicitly and
    /// waited on.
    fn remove_container<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<ContainerRemoval, RuntimeError>>;

    /// EAC-FR-GKSW: the group the Docker socket has in a container of the
    /// launch image. A seam that runs no helper container reads none, and the
    /// launch then uses the group of the host file (EAC-FR-QWNT). The helper
    /// stops when the launch is cancelled.
    fn socket_group<'a>(
        &'a self,
        probe: &'a SocketGroupProbe,
        cancel: CancellationToken,
    ) -> BoxFuture<'a, Result<u32, String>> {
        let _ = (probe, cancel);
        Box::pin(async move { Err("this runtime runs no helper container".to_string()) })
    }

    /// EAC-FR-HYHG: every volume that holds a build folder, whatever its
    /// execution directory is. A seam that has no volumes says so, and the
    /// launch then goes on without them (EAC-FR-JILL).
    fn build_volumes(&self) -> BoxFuture<'_, Result<Vec<BuildVolume>, RuntimeError>> {
        Box::pin(async move { Err(no_volumes()) })
    }

    /// EAC-FR-HYHG: create the volume with its label.
    fn create_build_volume<'a>(
        &'a self,
        volume: &'a BuildVolume,
    ) -> BoxFuture<'a, Result<(), RuntimeError>> {
        let _ = volume;
        Box::pin(async move { Err(no_volumes()) })
    }

    /// EAC-FR-WVBY: remove the volume, where no container uses it.
    fn remove_build_volume<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), RuntimeError>> {
        let _ = name;
        Box::pin(async move { Err(no_volumes()) })
    }
}

fn no_volumes() -> RuntimeError {
    RuntimeError::LaunchFailed("this runtime has no volumes".to_string())
}

/// EAC-FR-GKSW: what the helper container that reads the socket group needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocketGroupProbe {
    /// The image of the launch, already present.
    pub image: String,
    /// The host path the socket is mounted from.
    pub socket_source: String,
    pub host_uid: u32,
    pub host_gid: u32,
}

// ---------------------------------------------------------------------------
// The host Docker CLI
// ---------------------------------------------------------------------------

pub struct HostDockerCli {
    program: String,
    /// EAC-FR-37: where the seam may look when `PATH` does not hold the
    /// program, in order.
    ///
    /// Production searches the well-known locations. A caller that names its
    /// own program searches nowhere, because a stand-in that could not be
    /// started must fail as itself rather than quietly become the real runtime.
    search: Vec<String>,
    /// The program the search settled on, resolved once and kept.
    resolved: tokio::sync::OnceCell<String>,
    /// Arguments placed before the generated vector.
    ///
    /// Empty in production. It exists because `../infra/ACM-agentic-cli-mock.md`
    /// takes its own options *before* the vector it is validating
    /// (`--tool docker --scenario <path> --`), so standing in for the runtime
    /// needs somewhere to put them. The generated vector itself is untouched,
    /// which is the whole point: the mock then asserts the bytes production
    /// actually emits rather than a rewrite of them.
    arg_prefix: Vec<String>,
    /// EAC-FR-GRVN: the bound of one pull. [`PULL_TIMEOUT`] in production.
    pull_timeout: Duration,
}

impl Default for HostDockerCli {
    fn default() -> Self {
        HostDockerCli {
            program: DOCKER_PROGRAM.to_string(),
            search: docker_search_paths(),
            resolved: tokio::sync::OnceCell::new(),
            arg_prefix: Vec::new(),
            pull_timeout: PULL_TIMEOUT,
        }
    }
}

impl HostDockerCli {
    /// The same driver pointed at a different program.
    ///
    /// Production always names `docker`. A test uses this to drive a plain
    /// child process through the identical waiter, reader, and killer, which is
    /// how the timeout, the cancellation, and the bounded capture are exercised
    /// for real without a container runtime on the machine.
    pub fn with_program(program: impl Into<String>) -> Self {
        HostDockerCli {
            program: program.into(),
            search: Vec::new(),
            resolved: tokio::sync::OnceCell::new(),
            arg_prefix: Vec::new(),
            pull_timeout: PULL_TIMEOUT,
        }
    }

    /// The same driver looking in `search` when `program` is not on `PATH`.
    ///
    /// What production does, with the locations stated rather than compiled in,
    /// so a test can prove the search finds a runtime `PATH` does not hold
    /// without one being installed where the test is running.
    pub fn with_program_searching(program: impl Into<String>, search: Vec<String>) -> Self {
        HostDockerCli {
            program: program.into(),
            search,
            resolved: tokio::sync::OnceCell::new(),
            arg_prefix: Vec::new(),
            pull_timeout: PULL_TIMEOUT,
        }
    }

    /// The same driver with a different bound for one pull, so a test can
    /// show the bound without waiting 45 minutes.
    pub fn with_pull_timeout(mut self, bound: Duration) -> Self {
        self.pull_timeout = bound;
        self
    }

    /// The same driver placing `prefix` before every generated vector.
    pub fn with_arg_prefix(mut self, prefix: Vec<String>) -> Self {
        self.arg_prefix = prefix;
        self
    }

    /// EAC-FR-37: the program every operation of this seam runs.
    ///
    /// `PATH` first, because a machine that puts the runtime there is answered
    /// without looking anywhere else. Then each well-known location in turn,
    /// asked whether it is there rather than looked up on disk — starting a
    /// candidate is what proves it can be started, and a path that exists but
    /// cannot be run is passed over for the same reason an absent one is.
    ///
    /// Resolved once. A machine with no runtime at all settles on the plain
    /// name, so it fails exactly as it did before the search existed.
    async fn program(&self) -> &str {
        self.resolved
            .get_or_init(|| async {
                if self.search.is_empty() || Self::starts(&self.program).await {
                    return self.program.clone();
                }
                for candidate in &self.search {
                    if Self::starts(candidate).await {
                        return candidate.clone();
                    }
                }
                self.program.clone()
            })
            .await
    }

    /// Whether a program is there to be run at all.
    ///
    /// Asks the client for its own version, which needs no daemon: a runtime
    /// that is installed and stopped still answers, and is then reported as
    /// unavailable by [`DockerRuntime::ensure_available`] rather than as
    /// missing — two different corrections for the author.
    async fn starts(program: &str) -> bool {
        let run = tokio::process::Command::new(program)
            .with_inherited_hub_environment()
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status();
        matches!(tokio::time::timeout(RESOLVE_TIMEOUT, run).await, Ok(Ok(_)))
    }

    /// A short control command — a version query, an image inspect, a removal —
    /// bounded so an unresponsive daemon cannot wedge a launch.
    async fn control(&self, args: &[&str]) -> Result<std::process::Output, RuntimeError> {
        let run = tokio::process::Command::new(self.program().await)
            .with_inherited_hub_environment()
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output();

        match tokio::time::timeout(CONTROL_TIMEOUT, run).await {
            Ok(Ok(output)) => Ok(output),
            // The program is not on PATH, or could not be executed at all.
            Ok(Err(_)) => Err(RuntimeError::Unavailable),
            Err(_) => Err(RuntimeError::Unavailable),
        }
    }

    /// EAC-FR-HYHG: one `docker volume` command that must succeed.
    async fn volume_command(&self, args: &[String]) -> Result<std::process::Output, RuntimeError> {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = self.control(&args).await?;
        volumes::answered(&output)?;
        Ok(output)
    }
}

impl DockerRuntime for HostDockerCli {
    fn resolved_program(&self) -> Option<String> {
        self.resolved.get().cloned()
    }

    /// EAC-FR-GKSW: the helper container through the same CLI.
    fn socket_group<'a>(
        &'a self,
        probe: &'a SocketGroupProbe,
        cancel: CancellationToken,
    ) -> BoxFuture<'a, Result<u32, String>> {
        Box::pin(super::docker_in_docker::read_socket_group(self, probe, cancel))
    }

    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
        Box::pin(async move {
            let output = self.control(&["version", "--format", "{{.Server.Version}}"]).await?;
            if output.status.success() {
                Ok(())
            } else {
                // The CLI exists but the daemon does not answer, which is the
                // same correction as having no runtime: start or install one.
                Err(RuntimeError::Unavailable)
            }
        })
    }

    fn has_image<'a>(&'a self, image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
        Box::pin(async move {
            let output = self.control(&["image", "inspect", image]).await?;
            image_presence(output.status.success(), &output.stderr)
        })
    }

    fn image_entrypoint<'a>(
        &'a self,
        image: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, RuntimeError>> {
        Box::pin(async move {
            let format = "{{json .Config.Entrypoint}}";
            let output = self.control(&["image", "inspect", "--format", format, image]).await?;
            if !output.status.success() {
                return Err(RuntimeError::ImageUnavailable);
            }
            let read = serde_json::from_slice::<Option<Vec<String>>>(&output.stdout);
            Ok(read.ok().flatten().unwrap_or_default())
        })
    }

    /// EAC-FR-GRVN: one pull, with its own bound and the launch's token. A
    /// pull that fails means the image is not reachable, which is a different
    /// problem from having no runtime.
    fn pull_image<'a>(
        &'a self,
        image: &'a str,
        cancel: CancellationToken,
    ) -> BoxFuture<'a, Result<PullEnd, RuntimeError>> {
        Box::pin(async move {
            let program = self.program().await.to_string();
            pull::cli_pull(&program, image, self.pull_timeout, &cancel).await
        })
    }

    fn run<'a>(
        &'a self,
        request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        Box::pin(async move {
            let mut command = tokio::process::Command::new(self.program().await);
            // EMB-FR-MRDV: `--env NAME` reads the value from this process.
            command
                .with_inherited_hub_environment()
                .args(&self.arg_prefix)
                .args(request.argv)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                // EAC-FR-26: if this future is dropped, the child does not
                // outlive it.
                .kill_on_drop(true);

            // EAC-FR-24 requires terminating the whole process tree, and
            // `Child::kill` reaches the direct child alone. Making the child a
            // process-group leader gives us one handle that covers whatever it
            // forked — without it, a vendor CLI that spawns a helper leaves the
            // helper running after a timeout, holding the worktree mount open.
            #[cfg(unix)]
            command.process_group(0);

            // The secret is set here, on the client process's environment, and
            // reaches the container because the argv named the *variable*.
            for (name, value) in request.env {
                command.env(name, value.expose());
            }

            let mut child =
                command.spawn().map_err(|e| RuntimeError::LaunchFailed(e.kind().to_string()))?;

            let mut stdin = child.stdin.take();
            let mut stdout = child.stdout.take();
            let mut stderr = child.stderr.take();

            let input = request.stdin.to_vec();
            let stdout_limit = request.stdout_limit;
            let stderr_limit = request.stderr_limit;
            // EAC-FR-HZIE: the watch sees every line before the observer does.
            let watch =
                request.final_event.map(|rule| FinalEventWatch::new(rule, request.observer));
            let observer = observer_of(&watch, request.observer);

            // The three pipes are pumped concurrently with the wait. A child
            // that fills one pipe while nobody reads the other is the classic
            // way this deadlocks, and it is why capture cannot wait for exit.
            let pump = async move {
                let write = async {
                    if let Some(mut handle) = stdin.take() {
                        // A broken pipe here is not an error: the agent is
                        // entitled to stop reading once it has what it needs.
                        let _ = handle.write_all(&input).await;
                        let _ = handle.shutdown().await;
                    }
                };
                let read_out =
                    read_bounded(&mut stdout, stdout_limit, StreamChannel::Stdout, observer);
                let read_err =
                    read_bounded(&mut stderr, stderr_limit, StreamChannel::Stderr, observer);
                let (_, out, err) = tokio::join!(write, read_out, read_err);
                (out, err)
            };

            let cancel = request.cancel.clone();
            let timeout = request.timeout;
            let waiter = async {
                let deadline = tokio::time::sleep(timeout);
                tokio::pin!(deadline);
                // A caller that cancelled before the child was even spawned
                // should not have the turn run for a poll interval first.
                if cancel.is_cancelled() {
                    kill_tree(&mut child).await;
                    return (RunEnd::Cancelled, None);
                }
                loop {
                    tokio::select! {
                        finished = child.wait() => {
                            return match finished {
                                Ok(status) => match status.code() {
                                    Some(code) => (RunEnd::Exited, Some(code)),
                                    // No code means a signal ended it, and
                                    // nothing here asked for that.
                                    None => (RunEnd::Terminated, None),
                                },
                                Err(_) => (RunEnd::Terminated, None),
                            };
                        }
                        _ = &mut deadline => {
                            kill_tree(&mut child).await;
                            return (RunEnd::TimedOut, None);
                        }
                        _ = tokio::time::sleep(CANCEL_POLL) => {
                            if cancel.is_cancelled() {
                                kill_tree(&mut child).await;
                                return (RunEnd::Cancelled, None);
                            }
                            if watch.as_ref().is_some_and(FinalEventWatch::grace_over) {
                                kill_tree(&mut child).await;
                                return (RunEnd::EndedAfterFinalEvent, None);
                            }
                        }
                    }
                }
            };

            let ((stdout, stderr), (end, exit_code)) = tokio::join!(pump, waiter);

            Ok(RuntimeOutcome { end, exit_code, stdout, stderr, stop_unconfirmed: false })
        })
    }

    fn remove_container<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<ContainerRemoval, RuntimeError>> {
        Box::pin(async move {
            // `--force` because the container may still be running, and
            // removing one that is already gone is a success rather than a
            // failure to report — `--rm` may well have got there first.
            let output = self.control(&["rm", "--force", name]).await?;
            removal_outcome(output.status.success(), &output.stderr)
        })
    }

    fn build_volumes(&self) -> BoxFuture<'_, Result<Vec<BuildVolume>, RuntimeError>> {
        Box::pin(async move {
            let output = self.volume_command(&volumes::list_args()).await?;
            Ok(volumes::parse_list(&output.stdout))
        })
    }

    fn create_build_volume<'a>(
        &'a self,
        volume: &'a BuildVolume,
    ) -> BoxFuture<'a, Result<(), RuntimeError>> {
        Box::pin(
            async move { self.volume_command(&volumes::create_args(volume)).await.map(|_| ()) },
        )
    }

    fn remove_build_volume<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), RuntimeError>> {
        Box::pin(async move {
            let args = ["volume".to_string(), "rm".to_string(), name.to_string()];
            self.volume_command(&args).await.map(|_| ())
        })
    }
}

/// EAC-FR-26: what one `docker rm --force` answered. A container that is
/// already gone is removed, and EAC-FR-QMVT: one that is on its way out is not
/// refused. Every other answer is a removal that is not confirmed, because the
/// container can still run with its mounts.
pub(crate) fn removal_outcome(
    success: bool,
    stderr: &[u8],
) -> Result<ContainerRemoval, RuntimeError> {
    let text = String::from_utf8_lossy(stderr);
    let lower = text.to_lowercase();
    // Docker says "No such container"; Podman says "no container with name or ID".
    if success || lower.contains("no such container") || lower.contains("no container with") {
        return Ok(ContainerRemoval::Gone);
    }
    if removal_in_progress(&text) {
        return Ok(ContainerRemoval::InProgress);
    }
    Err(RuntimeError::LaunchFailed(text.trim().to_string()))
}

/// EAC-FR-QMVT: whether the runtime says that it already removes the
/// container. Docker's words are "removal of container X is already in
/// progress".
pub(crate) fn removal_in_progress(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("removal") && lower.contains("already in progress")
}

/// EAC-FR-17: read the answer of `image inspect`. Only an answer that names
/// the image as absent is an absent image. Any other failure means the runtime
/// did not answer the question, so no pull starts on it.
pub(crate) fn image_presence(success: bool, stderr: &[u8]) -> Result<bool, RuntimeError> {
    if success {
        return Ok(true);
    }
    let lower = String::from_utf8_lossy(stderr).to_lowercase();
    // Docker says "No such image" (older releases "No such object"); Podman
    // says "image not known".
    if lower.contains("no such image")
        || lower.contains("no such object")
        || lower.contains("image not known")
    {
        return Ok(false);
    }
    Err(RuntimeError::Unavailable)
}

/// Kill the child and, on Unix, everything it forked.
///
/// The child was made a process-group leader at spawn, so one `killpg` reaches
/// the group. The direct `kill` still runs: it is what reaps the child and what
/// covers the platforms with no process group to signal.
pub(crate) async fn kill_tree(child: &mut tokio::process::Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        // SAFETY: `killpg` touches no memory the caller owns. A failure means
        // the group is already gone, which is the outcome being asked for.
        unsafe {
            libc_killpg(pid as i32, LIBC_SIGKILL);
        }
    }
    let _ = child.kill().await;
}

#[cfg(unix)]
const LIBC_SIGKILL: i32 = 9;

#[cfg(unix)]
extern "C" {
    #[link_name = "killpg"]
    fn libc_killpg(pgrp: i32, sig: i32) -> i32;
}
