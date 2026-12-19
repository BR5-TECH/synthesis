//! A sandbox runtime double whose stdio processes are in-process agents
//! (EAC-FR-VPNW). The tests of the pool's stdio launch and of the `acp_stdio`
//! agent in a VM bind it, so none needs virtualisation, an image, or a
//! network.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex as StdMutex;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;

use super::*;
use crate::terminals::process::ProcessControl;

/// The answers of an agent to one message it read on stdin.
pub type Replies = dyn Fn(&Value) -> Vec<Value> + Send + Sync;

/// One stdio process the double was asked to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StdioCall {
    pub vm: String,
    pub args: Vec<String>,
    pub entrypoint: bool,
    pub workdir: String,
    pub user: String,
    /// `NAME=value`, in the order given.
    pub env: Vec<String>,
}

/// A runtime that records every VM call and runs each stdio process as an
/// in-process agent. A process run with the entrypoint is the agent: it reads
/// one JSON-RPC message for each line and writes the replies. A process run
/// without it is a command: it writes `ran <args>` and exits with 0.
pub struct ScriptedVm {
    agent: Box<Replies>,
    /// The lines the agent writes to stderr when it starts.
    pub stderr_lines: Vec<String>,
    /// Where set, the next start is refused with this message.
    pub start_failure: StdMutex<Option<String>>,
    /// Where false, a killed process does not report its end (EAC-FR-KWXB).
    pub confirms_kill: bool,
    pub stdio: StdMutex<Vec<StdioCall>>,
    /// `boot <vm> <image>`, `stop <vm>`, and `refresh <vm>`, in order.
    pub lifecycle: StdMutex<Vec<String>>,
    pub kills: AtomicUsize,
}

impl ScriptedVm {
    pub fn new(agent: impl Fn(&Value) -> Vec<Value> + Send + Sync + 'static) -> ScriptedVm {
        ScriptedVm {
            agent: Box::new(agent),
            stderr_lines: Vec::new(),
            start_failure: StdMutex::new(None),
            confirms_kill: true,
            stdio: StdMutex::new(Vec::new()),
            lifecycle: StdMutex::new(Vec::new()),
            kills: AtomicUsize::new(0),
        }
    }

    pub fn lifecycle(&self) -> Vec<String> {
        self.lifecycle.lock().unwrap().clone()
    }

    pub fn stdio_calls(&self) -> Vec<StdioCall> {
        self.stdio.lock().unwrap().clone()
    }
}

/// Ends the process: the exit goes to its receiver where the double confirms
/// kills.
struct FakeControl {
    exit: StdMutex<Option<oneshot::Sender<Option<i32>>>>,
    confirms: bool,
    /// The double that counts the kills of its agents. A command counts none.
    owner: Option<Arc<ScriptedVm>>,
}

impl ProcessControl for FakeControl {
    fn write(&self, _data: &[u8]) -> std::io::Result<()> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "no input"))
    }

    fn resize(&self, _cols: u16, _rows: u16) -> std::io::Result<()> {
        Ok(())
    }

    fn terminate(&self) {
        if let Some(owner) = &self.owner {
            owner.kills.fetch_add(1, Ordering::SeqCst);
        }
        // An unconfirmed kill keeps the exit open, as a VM that never reports
        // the end does.
        if self.confirms {
            if let Some(sender) = self.exit.lock().unwrap().take() {
                let _ = sender.send(None);
            }
        }
    }
}

impl SandboxRuntime for Arc<ScriptedVm> {
    fn boot<'a>(
        &'a self,
        vm: &'a str,
        spec: &'a SandboxSpec,
        _image: &'a BootImage,
    ) -> BoxFuture<'a, Result<(), BootError>> {
        Box::pin(async move {
            self.lifecycle.lock().unwrap().push(format!("boot {vm} {}", spec.image));
            Ok(())
        })
    }

    fn load_export<'a>(
        &'a self,
        _archive: &'a Path,
        _reference: &'a str,
    ) -> BoxFuture<'a, Result<(), BootError>> {
        Box::pin(async { Ok(()) })
    }

    fn reopen_catalog(&self) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn run<'a>(
        &'a self,
        _vm: &'a str,
        _process: SandboxProcess<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        Box::pin(async { Err(RuntimeError::LaunchFailed("no CLI runs here".into())) })
    }

    fn refresh<'a>(&'a self, vm: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.lifecycle.lock().unwrap().push(format!("refresh {vm}"));
            Ok(())
        })
    }

    fn stop<'a>(&'a self, vm: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.lifecycle.lock().unwrap().push(format!("stop {vm}"));
        })
    }

    fn start_docker_daemon<'a>(
        &'a self,
        _vm: &'a str,
        _group: u32,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn start_stdio<'a>(
        &'a self,
        vm: &'a str,
        process: super::SandboxStdioProcess,
    ) -> BoxFuture<'a, Result<SandboxStdio, RuntimeError>> {
        Box::pin(async move {
            self.stdio.lock().unwrap().push(StdioCall {
                vm: vm.to_string(),
                args: process.args.clone(),
                entrypoint: process.entrypoint,
                workdir: process.workdir.clone(),
                user: process.user.clone(),
                env: process
                    .env
                    .iter()
                    .map(|(name, value)| format!("{name}={}", value.expose()))
                    .collect(),
            });
            if let Some(message) = self.start_failure.lock().unwrap().take() {
                return Err(RuntimeError::LaunchFailed(message));
            }
            let (client_in, agent_in) = tokio::io::duplex(64 * 1024);
            let (mut agent_out, client_out) = tokio::io::duplex(64 * 1024);
            let (mut agent_err, client_err) = tokio::io::duplex(64 * 1024);
            let (exit_tx, exit_rx) = oneshot::channel();
            if process.entrypoint {
                let me = Arc::clone(self);
                let lines = self.stderr_lines.clone();
                tokio::spawn(async move {
                    for line in lines {
                        let _ = agent_err.write_all(format!("{line}\n").as_bytes()).await;
                    }
                    drop(agent_err);
                    let mut reader = BufReader::new(agent_in).lines();
                    while let Ok(Some(line)) = reader.next_line().await {
                        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
                        for reply in (me.agent)(&message) {
                            let text = format!("{reply}\n");
                            if agent_out.write_all(text.as_bytes()).await.is_err() {
                                return;
                            }
                        }
                    }
                });
            } else {
                let text = format!("ran {}\n", process.args.join(" "));
                let _ = agent_out.write_all(text.as_bytes()).await;
                drop(agent_out);
                drop(agent_err);
                drop(agent_in);
                let _ = exit_tx.send(Some(0));
                return Ok(SandboxStdio {
                    pipes: StdioPipes {
                        stdin: Box::new(client_in),
                        stdout: Box::new(client_out),
                        stderr: Box::new(client_err),
                    },
                    exit: exit_rx,
                    control: Arc::new(FakeControl {
                        exit: StdMutex::new(None),
                        confirms: true,
                        owner: None,
                    }),
                });
            }
            let control = Arc::new(FakeControl {
                exit: StdMutex::new(Some(exit_tx)),
                confirms: self.confirms_kill,
                owner: Some(Arc::clone(self)),
            });
            Ok(SandboxStdio {
                pipes: StdioPipes {
                    stdin: Box::new(client_in),
                    stdout: Box::new(client_out),
                    stderr: Box::new(client_err),
                },
                exit: exit_rx,
                control,
            })
        })
    }
}
