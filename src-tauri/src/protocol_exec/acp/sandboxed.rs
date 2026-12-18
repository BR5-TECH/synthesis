//! The `acp_stdio` agent of a scoped turn under the Microsandbox isolation
//! (EAP-FR-KGSE, EAP-FR-QJIB, EAP-FR-JHGK, EAC-FR-QYBJ).
//!
//! The executor holds the scope's VM before the connection opens
//! ([`crate::tools::agent_exec::sandbox::SandboxPool::ensure`]), so the boot
//! has the launch context it needs. This launcher then starts the backend's
//! command in that VM with piped stdio and no terminal, and keeps the slot of
//! the scope until the turn removes the agent. A command the agent asks to
//! run goes to the same VM, as `docker exec` runs it in the agent's container.

use std::sync::{Arc, Mutex};

use tokio::io::AsyncReadExt;
use tokio::sync::{mpsc, oneshot};

use super::container::{
    collect_tail, StdioContainer, StdioContainerHandle, StdioContainerLauncher, StdioContainerSpec,
    MESSAGE_LIMIT, STDERR_QUEUE_LINES,
};
use super::exec::{
    ContainerExec, ExecCommand, TerminalContainer, TerminalContainerLauncher, TerminalContainerSpec,
};
use super::{one_line, BoxFuture, TransportError};
use crate::agentic::SecretString;
use crate::logging::LogSink;
use crate::terminals::process::{ProcessHandle, OUTPUT_QUEUE_CHUNKS};
use crate::tools::agent_exec::runtime::RuntimeError;
use crate::tools::agent_exec::sandbox::{
    HeldStdio, HeldVm, SandboxLaunchError, SandboxRuntime, SandboxStdioProcess,
};

/// EAP-FR-KGSE: starts the agent of one turn in the VM the turn holds.
pub struct VmStdioLauncher<S> {
    sink: S,
    /// Taken by the one start of the turn (EAP NFR: one connection per turn).
    held: Mutex<Option<HeldVm>>,
    /// `<uid>:<gid>`, the host user's (EAC-FR-KTWO).
    user: String,
}

impl<S> VmStdioLauncher<S> {
    pub fn new(sink: S, held: HeldVm, user: String) -> VmStdioLauncher<S> {
        VmStdioLauncher { sink, held: Mutex::new(Some(held)), user }
    }
}

/// The message of a VM that could not start the agent.
fn unavailable(message: &str) -> TransportError {
    TransportError::ImageUnavailable(one_line(message, MESSAGE_LIMIT))
}

/// `NAME=value` entries as the variables of a process. An entry with no `=`
/// names no value and is left out.
fn variables(entries: &[String]) -> Vec<(String, SecretString)> {
    entries
        .iter()
        .filter_map(|entry| entry.split_once('='))
        .map(|(name, value)| (name.to_string(), SecretString::new(value.to_string())))
        .collect()
}

impl<S> StdioContainerLauncher for VmStdioLauncher<S>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    fn start(
        &self,
        spec: StdioContainerSpec,
    ) -> BoxFuture<'_, Result<StdioContainer, TransportError>> {
        Box::pin(async move {
            let held = self
                .held
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
                .ok_or_else(|| unavailable("the sandbox VM of the turn is not held"))?;
            // EAP-FR-KGSE: the image's entrypoint runs the backend's command,
            // as `docker run` places it (EAC-FR-HUXS).
            let process = SandboxStdioProcess {
                args: spec.command.clone(),
                entrypoint: true,
                workdir: spec.workdir.clone().unwrap_or_else(|| "/".to_string()),
                user: self.user.clone(),
                env: variables(&spec.env_vars),
            };
            let (pipes, running) =
                held.start_stdio(&self.sink, process).await.map_err(|error| match error {
                    SandboxLaunchError::Sandbox(failure) => unavailable(&failure.message),
                    SandboxLaunchError::Runtime(RuntimeError::LaunchFailed(message)) => {
                        unavailable(&message)
                    }
                    SandboxLaunchError::Runtime(_) => {
                        unavailable("the sandbox runtime is not available")
                    }
                })?;
            // EAP-FR-QJIB: each stderr line goes to the executor.
            let (lines_tx, lines_rx) = mpsc::channel(STDERR_QUEUE_LINES);
            let tail = Arc::new(Mutex::new(Vec::new()));
            collect_tail(pipes.stderr, tail, Some(lines_tx));
            // EAP-FR-JHGK: a command of the agent runs in the agent's own VM.
            let exec: Arc<dyn ContainerExec> = Arc::new(VmExec {
                runtime: running.runtime(),
                vm: running.vm().to_string(),
                user: self.user.clone(),
                env_vars: spec.env_vars.clone(),
            });
            Ok(StdioContainer {
                stdin: pipes.stdin,
                stdout: pipes.stdout,
                handle: Box::new(VmHandle { running, sink: self.sink.clone() }),
                stderr: Some(lines_rx),
                exec: Some(exec),
            })
        })
    }
}

/// What the agent's process gives besides its stdio.
struct VmHandle<S> {
    running: HeldStdio,
    sink: S,
}

impl<S> StdioContainerHandle for VmHandle<S>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    fn start_failure(&mut self) -> BoxFuture<'_, Option<String>> {
        // The start waits until the guest started the program, and a program
        // that could not start is refused there.
        Box::pin(async { None })
    }

    fn remove(self: Box<Self>) -> BoxFuture<'static, ()> {
        // EAP-FR-QJIB / EAP-FR-ZEWQ: the agent ends, and the slot of the scope
        // is given back, whatever the outcome of the turn.
        Box::pin(async move {
            let VmHandle { running, sink } = *self;
            running.release(&sink).await;
        })
    }
}

/// EAP-FR-JHGK: runs the agent's commands in the VM of the agent.
pub struct VmExec {
    pub runtime: Arc<dyn SandboxRuntime>,
    pub vm: String,
    pub user: String,
    /// The backend's `NAME=value` variables. A variable of the command
    /// replaces one of the same name.
    pub env_vars: Vec<String>,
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

impl ContainerExec for VmExec {
    fn exec(&self, command: ExecCommand) -> BoxFuture<'_, Result<ProcessHandle, String>> {
        Box::pin(async move {
            let mut env = variables(&self.env_vars);
            for (name, value) in &command.env {
                env.retain(|(held, _)| held != name);
                env.push((name.clone(), SecretString::new(value.clone())));
            }
            let mut args = vec![command.program.clone()];
            args.extend(command.args.iter().cloned());
            let process = SandboxStdioProcess {
                args,
                entrypoint: false,
                workdir: command.cwd.clone(),
                user: self.user.clone(),
                env,
            };
            let started =
                self.runtime.start_stdio(&self.vm, process).await.map_err(|error| match error {
                    RuntimeError::LaunchFailed(message) => one_line(&message, MESSAGE_LIMIT),
                    _ => "the sandbox runtime is not available".to_string(),
                })?;
            // The command takes no input: its stdin ends at once.
            drop(started.pipes.stdin);
            let (output_tx, output_rx) = mpsc::channel::<Vec<u8>>(OUTPUT_QUEUE_CHUNKS);
            let stdout = pump(started.pipes.stdout, output_tx.clone());
            let stderr = pump(started.pipes.stderr, output_tx);
            let (exit_tx, exit_rx) = oneshot::channel::<Option<i32>>();
            let exit = started.exit;
            tokio::spawn(async move {
                let code = exit.await.ok().flatten();
                for pumped in [stdout, stderr] {
                    let _ = pumped.await;
                }
                let _ = exit_tx.send(code);
            });
            Ok(ProcessHandle {
                output: output_rx,
                exit: exit_rx,
                control: started.control,
                environment_name: Some(self.vm.clone()),
            })
        })
    }
}

// ---------------------------------------------------------------------------
// The terminals of a remote turn
// ---------------------------------------------------------------------------

/// EAP-FR-RBXQ, EAP-FR-JHGK, EAC-FR-QYBJ: the terminals of a scoped remote
/// turn under the Microsandbox isolation. The executor holds the scope's VM,
/// booted from the terminal image with the execution directory mounted at
/// the workspace root, before the connection opens. The first
/// `terminal/create` takes it, and every command of the turn runs in it.
pub struct VmTerminals {
    held: Mutex<Option<HeldVm>>,
    /// `<uid>:<gid>`, the host user's (EAC-FR-KTWO).
    user: String,
}

impl VmTerminals {
    pub fn new(held: HeldVm, user: String) -> VmTerminals {
        VmTerminals { held: Mutex::new(Some(held)), user }
    }
}

/// The held VM of a remote turn, as its terminal container. Its removal
/// gives the slot of the scope back and keeps the VM, as for a CLI launch.
struct VmTerminal {
    exec: VmExec,
    held: Mutex<Option<HeldVm>>,
}

impl ContainerExec for VmTerminal {
    fn exec(&self, command: ExecCommand) -> BoxFuture<'_, Result<ProcessHandle, String>> {
        self.exec.exec(command)
    }
}

impl TerminalContainer for VmTerminal {
    fn remove(&self) -> BoxFuture<'_, ()> {
        let held = self.held.lock().unwrap_or_else(|e| e.into_inner()).take();
        drop(held);
        Box::pin(async {})
    }
}

impl TerminalContainerLauncher for VmTerminals {
    fn start(
        &self,
        _spec: TerminalContainerSpec,
    ) -> BoxFuture<'_, Result<Arc<dyn TerminalContainer>, String>> {
        let held = self.held.lock().unwrap_or_else(|e| e.into_inner()).take();
        let user = self.user.clone();
        Box::pin(async move {
            let held = held.ok_or_else(|| "the sandbox VM of the turn is not held".to_string())?;
            let exec = VmExec {
                runtime: held.runtime(),
                vm: held.vm().to_string(),
                user,
                env_vars: Vec::new(),
            };
            let container: Arc<dyn TerminalContainer> =
                Arc::new(VmTerminal { exec, held: Mutex::new(Some(held)) });
            Ok(container)
        })
    }
}
