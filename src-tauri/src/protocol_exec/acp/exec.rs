//! Commands an ACP agent asks to run (`../tools/EAP-execute-acp-agent.md`
//! EAP-FR-RBXQ, EAP-FR-JHGK, EAP-FR-OMXF).
//!
//! A command runs in a running container: the agent's own container for
//! `acp_stdio`, or one terminal container of the turn for a remote transport.
//! Both are behind [`ContainerExec`], so the executor's tests run with no
//! container runtime.

use std::sync::{Arc, Mutex};

use tokio::io::AsyncReadExt;
use tokio::sync::{mpsc, oneshot};

use super::{one_line, BoxFuture};
use crate::terminals::process::{ProcessControl, ProcessHandle, OUTPUT_QUEUE_CHUNKS};

/// One command to run in a container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecCommand {
    pub program: String,
    pub args: Vec<String>,
    /// Variables the agent set for the command. Passed by name on the argument
    /// vector, and by value on the client's own environment.
    pub env: Vec<(String, String)>,
    /// The container path the command stands in.
    pub cwd: String,
}

/// Runs commands in one running container.
pub trait ContainerExec: Send + Sync {
    /// Start `command`. The output of both streams arrives on one channel, in
    /// the order it was read.
    fn exec(&self, command: ExecCommand) -> BoxFuture<'_, Result<ProcessHandle, String>>;
}

/// EAP-FR-RBXQ: the terminal container of a remote turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalContainerSpec {
    /// The container name, unique for this turn.
    pub name: String,
    pub image: String,
    /// The host path of the execution directory.
    pub host_directory: String,
    /// Where the directory is mounted: the workspace root.
    pub target: String,
}

/// A running terminal container.
pub trait TerminalContainer: ContainerExec {
    /// Remove the container, whatever state it is in. It never fails.
    fn remove(&self) -> BoxFuture<'_, ()>;
}

/// Starts the terminal container of a remote turn.
pub trait TerminalContainerLauncher: Send + Sync {
    fn start(
        &self,
        spec: TerminalContainerSpec,
    ) -> BoxFuture<'_, Result<Arc<dyn TerminalContainer>, String>>;
}

/// The command the terminal container keeps running, so later commands run in
/// it. It ends at once on `SIGTERM`.
pub const KEEP_ALIVE: [&str; 2] =
    ["-c", "trap 'exit 0' TERM INT; while :; do sleep 3600 & wait $!; done"];

/// A launcher that refuses every start with one message.
pub struct RefusingTerminals(pub &'static str);

impl TerminalContainerLauncher for RefusingTerminals {
    fn start(
        &self,
        _spec: TerminalContainerSpec,
    ) -> BoxFuture<'_, Result<Arc<dyn TerminalContainer>, String>> {
        let message = self.0;
        Box::pin(async move { Err(message.to_string()) })
    }
}

/// EAP-FR-RBXQ: the terminal launcher of the machine's isolation runtime. A
/// turn without a sandbox scope uses Docker whatever the isolation is
/// (EAC-FR-QYBJ). The Microsandbox isolation has no terminal container yet, so
/// under it every start of a scoped turn is refused with a message that says
/// so.
pub fn production_terminals(
    store: &crate::global_settings::GlobalSettingsStore,
    scoped: bool,
) -> Box<dyn TerminalContainerLauncher> {
    if scoped
        && matches!(
            crate::isolation::resolve_isolation(store),
            Ok(crate::isolation::ResolvedIsolation::Microsandbox(_))
        )
    {
        return Box::new(RefusingTerminals(
            "the Microsandbox isolation cannot run an agent terminal yet",
        ));
    }
    match crate::docker::resolve_docker_backend(store) {
        Ok(crate::docker::ResolvedDockerBackend::Cli { path }) => {
            Box::new(DockerCliTerminals { program: path })
        }
        Ok(crate::docker::ResolvedDockerBackend::Engine { endpoint }) => {
            Box::new(super::exec_engine::EngineTerminals { endpoint })
        }
        Err(_) => Box::new(RefusingTerminals("the Docker backend is not verified")),
    }
}

// ---------------------------------------------------------------------------
// A process with piped streams
// ---------------------------------------------------------------------------

/// Ends a piped process: the kill signal goes to the task that waits for it.
struct PipedControl {
    kill: Mutex<Option<oneshot::Sender<()>>>,
}

impl ProcessControl for PipedControl {
    fn write(&self, _data: &[u8]) -> std::io::Result<()> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "no input"))
    }

    fn resize(&self, _cols: u16, _rows: u16) -> std::io::Result<()> {
        Ok(())
    }

    fn terminate(&self) {
        let sender = self.kill.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(sender) = sender {
            let _ = sender.send(());
        }
    }
}

/// Read one stream into the shared output channel.
fn pump(
    mut stream: Box<dyn tokio::io::AsyncRead + Send + Unpin>,
    output: mpsc::Sender<Vec<u8>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut buffer = vec![0u8; 16 * 1024];
        while let Ok(read) = stream.read(&mut buffer).await {
            if read == 0 || output.send(buffer[..read].to_vec()).await.is_err() {
                break;
            }
        }
    })
}

/// Start `command` with piped output and no input. Its stdout and stderr
/// arrive on one channel, and its exit code on the exit receiver.
pub fn spawn_piped(
    mut command: tokio::process::Command,
    environment_name: Option<String>,
) -> Result<ProcessHandle, String> {
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|e| one_line(&e.to_string(), 300))?;
    let (output_tx, output_rx) = mpsc::channel::<Vec<u8>>(OUTPUT_QUEUE_CHUNKS);
    let stdout = child.stdout.take().map(|s| pump(Box::new(s), output_tx.clone()));
    let stderr = child.stderr.take().map(|s| pump(Box::new(s), output_tx.clone()));
    drop(output_tx);
    let (exit_tx, exit_rx) = oneshot::channel::<Option<i32>>();
    let (kill_tx, kill_rx) = oneshot::channel::<()>();
    tokio::spawn(async move {
        let status = tokio::select! {
            status = child.wait() => status.ok(),
            _ = kill_rx => {
                let _ = child.start_kill();
                child.wait().await.ok()
            }
        };
        for pumped in [stdout, stderr].into_iter().flatten() {
            let _ = pumped.await;
        }
        let _ = exit_tx.send(status.and_then(|s| s.code()));
    });
    Ok(ProcessHandle {
        output: output_rx,
        exit: exit_rx,
        control: Arc::new(PipedControl { kill: Mutex::new(Some(kill_tx)) }),
        environment_name,
    })
}

// ---------------------------------------------------------------------------
// The Docker CLI
// ---------------------------------------------------------------------------

/// The argument vector of `docker exec` for `command` in `container`. Each
/// variable is named, and its value is set on the client's environment.
pub fn docker_exec_args(container: &str, command: &ExecCommand) -> Vec<String> {
    let mut args: Vec<String> = vec!["exec".into(), "--workdir".into(), command.cwd.clone()];
    for (name, _) in &command.env {
        args.push("--env".into());
        args.push(name.clone());
    }
    args.push(container.to_string());
    args.push(command.program.clone());
    args.extend(command.args.iter().cloned());
    args
}

/// Runs commands in a named container through the Docker CLI.
pub struct DockerCliExec {
    pub program: String,
    pub container: String,
}

impl ContainerExec for DockerCliExec {
    fn exec(&self, command: ExecCommand) -> BoxFuture<'_, Result<ProcessHandle, String>> {
        Box::pin(async move {
            let mut process = tokio::process::Command::new(&self.program);
            process.args(docker_exec_args(&self.container, &command));
            for (name, value) in &command.env {
                process.env(name, value);
            }
            spawn_piped(process, Some(self.container.clone()))
        })
    }
}

impl TerminalContainer for DockerCliExec {
    fn remove(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let runtime = crate::tools::agent_exec::runtime::HostDockerCli::with_program(
                self.program.clone(),
            );
            use crate::tools::agent_exec::runtime::DockerRuntime;
            let _ = runtime.remove_container(&self.container).await;
        })
    }
}

/// The argument vector of `docker run` for a terminal container: detached,
/// removed when it stops, the directory mounted at the workspace root, and the
/// host user, so a file a command writes belongs to the author.
pub fn terminal_run_args(spec: &TerminalContainerSpec) -> Vec<String> {
    let (uid, gid) = crate::tools::agent_exec::descriptor::host_ids();
    let mut args: Vec<String> = vec![
        "run".into(),
        "--detach".into(),
        "--rm".into(),
        "--name".into(),
        spec.name.clone(),
        "--user".into(),
        format!("{uid}:{gid}"),
        "--mount".into(),
        format!("type=bind,source={},target={}", spec.host_directory, spec.target),
        "--workdir".into(),
        spec.target.clone(),
        "--entrypoint".into(),
        "/bin/sh".into(),
        spec.image.clone(),
    ];
    args.extend(KEEP_ALIVE.iter().map(|s| s.to_string()));
    args
}

/// Starts terminal containers through the Docker CLI the author verified.
pub struct DockerCliTerminals {
    pub program: String,
}

impl TerminalContainerLauncher for DockerCliTerminals {
    fn start(
        &self,
        spec: TerminalContainerSpec,
    ) -> BoxFuture<'_, Result<Arc<dyn TerminalContainer>, String>> {
        Box::pin(async move {
            let output = tokio::process::Command::new(&self.program)
                .args(terminal_run_args(&spec))
                .stdin(std::process::Stdio::null())
                .output()
                .await
                .map_err(|e| one_line(&e.to_string(), 300))?;
            if !output.status.success() {
                let message = String::from_utf8_lossy(&output.stderr);
                return Err(one_line(&message, 300));
            }
            let container: Arc<dyn TerminalContainer> =
                Arc::new(DockerCliExec { program: self.program.clone(), container: spec.name });
            Ok(container)
        })
    }
}
