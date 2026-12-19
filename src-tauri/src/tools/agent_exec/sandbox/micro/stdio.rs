//! EAP-FR-KGSE / EAP-FR-QJIB: one process with piped stdin, stdout, and
//! stderr, and no terminal, in a running VM: the agent of an `acp_stdio` turn,
//! or one command it runs (EAP-FR-JHGK).
//!
//! The VM map is locked only to look up the VM, as every other call into a VM
//! does. Two tasks own the process: one writes what arrives on the stdin pipe
//! to the guest, and one gives the guest's output to the stdout and stderr
//! pipes and the exit code to the exit receiver.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use microsandbox::ExecEvent;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

use super::super::super::runtime::RuntimeError;
use super::super::{compose_env, SandboxStdio, SandboxStdioProcess, StdioPipes};
use super::BootedVm;
use crate::terminals::process::ProcessControl;

/// The size of each pipe between the process and its reader.
const PIPE_BYTES: usize = 64 * 1024;

/// Kills the process: the request goes to the task that owns its control.
struct KillControl {
    kill: mpsc::UnboundedSender<()>,
}

impl ProcessControl for KillControl {
    fn write(&self, _data: &[u8]) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "the stdin pipe takes the input"))
    }

    fn resize(&self, _cols: u16, _rows: u16) -> io::Result<()> {
        Ok(())
    }

    fn terminate(&self) {
        let _ = self.kill.send(());
    }
}

/// Start `process` in `vm`. Refused with `LaunchFailed` where the runtime
/// holds no VM of the name, or where the guest could not start the program.
pub(super) async fn start(
    vms: &tokio::sync::Mutex<HashMap<String, BootedVm>>,
    vm: &str,
    process: SandboxStdioProcess,
) -> Result<SandboxStdio, RuntimeError> {
    let Some(booted) = vms.lock().await.get(vm).cloned() else {
        return Err(RuntimeError::LaunchFailed("the sandbox VM is not running".into()));
    };
    // EAC-FR-HUXS: the image's entrypoint runs the command, as `docker run`
    // places it. A command of the agent runs as `docker exec` runs it.
    let mut argv: Vec<String> = if process.entrypoint {
        booted.entrypoint.iter().cloned().chain(process.args.iter().cloned()).collect()
    } else {
        process.args.clone()
    };
    if argv.is_empty() {
        return Err(RuntimeError::LaunchFailed("the process names no program".into()));
    }
    let program = argv.remove(0);
    // EAC-FR-PWLA: the image's `Env` first, and the process's own over it.
    let env: Vec<(String, String)> = compose_env(&booted.image_env, &process.env)
        .into_iter()
        .map(|(name, value)| (name, value.expose().to_string()))
        .collect();
    let workdir = process.workdir.clone();
    let user = process.user.clone();
    let mut handle = booted
        .sandbox
        .exec_stream_with(program, move |o| {
            o.args(argv).cwd(workdir).user(user).envs(env).stdin_pipe().tty(false)
        })
        .await
        .map_err(|e| RuntimeError::LaunchFailed(e.to_string()))?;
    // A program that cannot start gives `Failed` before any output, so the
    // start waits for the first event that says which it is.
    let mut early = Vec::new();
    loop {
        match handle.recv().await {
            Some(ExecEvent::Started { .. }) => break,
            Some(ExecEvent::Failed(error)) => {
                return Err(RuntimeError::LaunchFailed(super::exec_failure_text(&error)));
            }
            Some(ExecEvent::StdinError(_)) => {}
            Some(event) => {
                early.push(event);
                break;
            }
            None => {
                return Err(RuntimeError::LaunchFailed(
                    "the sandbox process ended before it started".into(),
                ))
            }
        }
    }

    let sink = handle.take_stdin();
    let control = handle.control();
    let (client_stdin, mut guest_stdin) = tokio::io::duplex(PIPE_BYTES);
    let (mut guest_stdout, client_stdout) = tokio::io::duplex(PIPE_BYTES);
    let (mut guest_stderr, client_stderr) = tokio::io::duplex(PIPE_BYTES);
    let (kill_tx, mut kill_rx) = mpsc::unbounded_channel::<()>();

    // The input task: the client's bytes go to the guest. The end of the pipe
    // closes the guest's stdin. A kill request kills the process.
    tokio::spawn(async move {
        let mut buffer = vec![0u8; 16 * 1024];
        let mut open = true;
        loop {
            tokio::select! {
                read = guest_stdin.read(&mut buffer), if open => match read {
                    Ok(0) | Err(_) => {
                        open = false;
                        if let Some(sink) = &sink {
                            let _ = sink.close().await;
                        }
                    }
                    Ok(read) => {
                        if let Some(sink) = &sink {
                            let _ = sink.write(&buffer[..read]).await;
                        }
                    }
                },
                kill = kill_rx.recv() => {
                    if kill.is_some() {
                        let _ = control.kill().await;
                    }
                    break;
                }
            }
        }
    });

    // The output task: stdout and stderr to their pipes, the exit code last.
    let (exit_tx, exit_rx) = oneshot::channel::<Option<i32>>();
    tokio::spawn(async move {
        let mut code = None;
        let mut pending = early.into_iter();
        loop {
            let event = match pending.next() {
                Some(event) => Some(event),
                None => handle.recv().await,
            };
            match event {
                Some(ExecEvent::Stdout(bytes)) => {
                    // A reader that went away does not stop the process; its
                    // end comes through the kill.
                    let _ = guest_stdout.write_all(&bytes).await;
                }
                Some(ExecEvent::Stderr(bytes)) => {
                    let _ = guest_stderr.write_all(&bytes).await;
                }
                Some(ExecEvent::Exited { code: exited }) => {
                    code = Some(exited);
                    break;
                }
                Some(ExecEvent::Failed(_)) | None => break,
                Some(_) => {}
            }
        }
        drop(guest_stdout);
        drop(guest_stderr);
        let _ = exit_tx.send(code);
    });

    Ok(SandboxStdio {
        pipes: StdioPipes {
            stdin: Box::new(client_stdin),
            stdout: Box::new(client_stdout),
            stderr: Box::new(client_stderr),
        },
        exit: exit_rx,
        control: Arc::new(KillControl { kill: kill_tx }),
    })
}
