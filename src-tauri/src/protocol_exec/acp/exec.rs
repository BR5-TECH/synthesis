//! Commands an ACP agent asks to run (`../tools/EAP-execute-acp-agent.md`
//! EAP-FR-RBXQ, EAP-FR-JHGK, EAP-FR-OMXF).
//!
//! A command runs in a running container: the agent's own container for
//! `acp_stdio`, or one terminal container of the turn for a remote transport.
//! Both are behind [`ContainerExec`], so the executor's tests run with no
//! container runtime.
//!
//! The variables of a command go into the container alone. The process of the
//! container client on the host never gets them, so an agent cannot change
//! what the client does (`DOCKER_HOST`, `LD_PRELOAD`, `PATH`).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

use super::cleanup::RemoveOnDrop;
use super::{one_line, BoxFuture};
use crate::terminals::process::{ProcessControl, ProcessHandle, OUTPUT_QUEUE_CHUNKS};

/// One command to run in a container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecCommand {
    pub program: String,
    pub args: Vec<String>,
    /// Variables the agent set for the command. They are set in the
    /// container, never on the host client.
    pub env: Vec<(String, String)>,
    /// The container path the command stands in.
    pub cwd: String,
}

/// EAP-FR-RBXQ: whether `name` can name a variable: a letter or `_`, then
/// letters, digits, and `_`.
pub fn valid_variable_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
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

/// EAP-FR-RBXQ: the Docker terminal launcher of a remote turn. A turn without
/// a sandbox scope uses Docker whatever the isolation is (EAC-FR-QYBJ). A
/// scoped turn under the Microsandbox isolation does not come here: the
/// executor holds the scope's VM and runs the commands in it
/// ([`super::sandboxed::VmTerminals`]). Should one come here all the same,
/// every start is refused.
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
        return Box::new(RefusingTerminals("the sandbox VM of the turn is not held"));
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

/// What a kill runs before the local client is killed: the kill of the
/// process inside the container (EAP-FR-OMXF).
pub type KillInside = Box<dyn FnOnce() -> BoxFuture<'static, ()> + Send>;

/// How long the kill inside the container may take.
const KILL_INSIDE_LIMIT: Duration = Duration::from_secs(30);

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

/// Start `command` with piped output. `input` is written to its stdin, which
/// then ends; without it the command has no input. Its stdout and stderr
/// arrive on one channel, and its exit code on the exit receiver. A kill runs
/// `kill_inside` first, then kills the local process.
pub fn spawn_piped(
    mut command: tokio::process::Command,
    input: Option<Vec<u8>>,
    kill_inside: Option<KillInside>,
    environment_name: Option<String>,
) -> Result<ProcessHandle, String> {
    command
        .stdin(match input {
            Some(_) => std::process::Stdio::piped(),
            None => std::process::Stdio::null(),
        })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|e| one_line(&e.to_string(), 300))?;
    if let (Some(bytes), Some(mut stdin)) = (input, child.stdin.take()) {
        tokio::spawn(async move {
            let _ = stdin.write_all(&bytes).await;
            let _ = stdin.shutdown().await;
        });
    }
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
                if let Some(kill) = kill_inside {
                    let _ = tokio::time::timeout(KILL_INSIDE_LIMIT, kill()).await;
                }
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

/// The shell line that runs a command and first writes its process id to the
/// file `$0`, so a kill can reach the process inside the container. A file
/// that cannot be written does not stop the command.
pub const PID_WRAPPER: &str = "echo $$ > \"$0\" 2>/dev/null; exec \"$@\"";

/// The shell line that kills the process whose id the file `$0` holds.
pub const PID_KILL: &str = "kill -KILL \"$(cat \"$0\")\" 2>/dev/null; rm -f \"$0\"";

/// Where the process id of one command is kept in the container.
pub fn pid_file() -> String {
    format!(
        "/tmp/.synthesis-terminal-{}.pid",
        crate::tools::agent_exec::descriptor::new_session_id()
    )
}

/// EAP-FR-RBXQ: the argument vector of `docker exec` for `command` in
/// `container`. On Unix the variables are read from the client's stdin
/// (`--env-file /dev/stdin`), so no value is on the argument vector or on the
/// client's environment. The command writes its process id to `pid_file`.
pub fn docker_exec_args(container: &str, command: &ExecCommand, pid_file: &str) -> Vec<String> {
    let mut args: Vec<String> = vec!["exec".into(), "--workdir".into(), command.cwd.clone()];
    if !command.env.is_empty() {
        if cfg!(unix) {
            args.push("--env-file".into());
            args.push("/dev/stdin".into());
        } else {
            for (name, value) in &command.env {
                args.push("--env".into());
                args.push(format!("{name}={value}"));
            }
        }
    }
    args.push(container.to_string());
    args.extend(["/bin/sh".to_string(), "-c".to_string(), PID_WRAPPER.to_string()]);
    args.push(pid_file.to_string());
    args.push(command.program.clone());
    args.extend(command.args.iter().cloned());
    args
}

/// The env file text of `command`: one `NAME=value` line for each variable.
/// The caller checked that no name or value holds a line break.
pub fn env_file_text(command: &ExecCommand) -> String {
    command.env.iter().map(|(name, value)| format!("{name}={value}\n")).collect()
}

/// Runs commands in a named container through the Docker CLI.
pub struct DockerCliExec {
    pub program: String,
    pub container: String,
}

impl ContainerExec for DockerCliExec {
    fn exec(&self, command: ExecCommand) -> BoxFuture<'_, Result<ProcessHandle, String>> {
        Box::pin(async move {
            if command.env.iter().any(|(name, _)| !valid_variable_name(name)) {
                return Err("a variable name is not valid".to_string());
            }
            let pid_file = pid_file();
            let mut process = tokio::process::Command::new(&self.program);
            process.args(docker_exec_args(&self.container, &command, &pid_file));
            // EAP-FR-RBXQ: the client gets no variable of the agent.
            let input = (cfg!(unix) && !command.env.is_empty())
                .then(|| env_file_text(&command).into_bytes());
            let program = self.program.clone();
            let container = self.container.clone();
            let kill: KillInside = Box::new(move || {
                Box::pin(async move {
                    let _ = tokio::process::Command::new(&program)
                        .args(["exec", &container, "/bin/sh", "-c", PID_KILL, &pid_file])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .kill_on_drop(true)
                        .status()
                        .await;
                })
            });
            spawn_piped(process, input, Some(kill), Some(self.container.clone()))
        })
    }
}

/// Remove the container `name` through the Docker CLI `program`.
async fn remove_by_name(program: String, name: String) {
    use crate::tools::agent_exec::runtime::DockerRuntime;
    let runtime = crate::tools::agent_exec::runtime::HostDockerCli::with_program(program);
    let _ = runtime.remove_container(&name).await;
}

impl TerminalContainer for DockerCliExec {
    fn remove(&self) -> BoxFuture<'_, ()> {
        Box::pin(remove_by_name(self.program.clone(), self.container.clone()))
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
            // EAP-FR-OMXF: a start that fails or is dropped can leave the
            // container behind, so it is removed by name.
            let (program, name) = (self.program.clone(), spec.name.clone());
            let guard = RemoveOnDrop::new(move || Box::pin(remove_by_name(program, name)));
            let output = tokio::process::Command::new(&self.program)
                .args(terminal_run_args(&spec))
                .stdin(std::process::Stdio::null())
                .kill_on_drop(true)
                .output()
                .await;
            let failure = match output {
                Ok(output) if output.status.success() => None,
                Ok(output) => Some(one_line(&String::from_utf8_lossy(&output.stderr), 300)),
                Err(e) => Some(one_line(&e.to_string(), 300)),
            };
            if let Some(message) = failure {
                guard.remove_now().await;
                return Err(message);
            }
            guard.disarm();
            let container: Arc<dyn TerminalContainer> =
                Arc::new(DockerCliExec { program: self.program.clone(), container: spec.name });
            Ok(container)
        })
    }
}

#[cfg(test)]
#[path = "tests/exec_cli.rs"]
mod tests;
