//! EAP-FR-KGSE / EAP-FR-QJIB: a long-lived process with piped stdio in the VM
//! of a sandbox scope, for the `acp_stdio` agent of a scoped turn.
//!
//! A CLI launch runs one process to its end in [`SandboxPool::launch`]. A stdio
//! agent lives for the whole turn, so the pool gives the two steps of a launch
//! apart: [`SandboxPool::ensure`] takes the scope's slot and boots or reuses
//! the VM, and [`HeldVm::start_stdio`] starts the agent in it. The slot
//! stays held until [`HeldStdio::release`], so no other launch of the scope
//! runs in the VM while the agent runs (EAC-FR-DWBS).

use tokio::sync::oneshot;

use super::*;
use crate::terminals::process::ProcessControl;

/// EAC-FR-KWXB: how long a killed stdio process is given to report its end
/// before its VM is stopped.
pub const STDIO_KILL_GRACE: Duration = Duration::from_secs(10);

/// One process with piped stdio in a running VM.
pub struct SandboxStdioProcess {
    /// The argument vector. Where `entrypoint` is true, the image's entrypoint
    /// runs it, as `docker run` places a command after the image
    /// (EAC-FR-HUXS). Otherwise the first entry is the program, as
    /// `docker exec` runs it.
    pub args: Vec<String>,
    pub entrypoint: bool,
    pub workdir: String,
    /// `<uid>:<gid>`, the host user's (EAC-FR-KTWO).
    pub user: String,
    /// Every variable, with its value, on this process alone (EAC-FR-PWLA).
    pub env: Vec<(String, SecretString)>,
}

/// The pipes of a running stdio process.
pub struct StdioPipes {
    pub stdin: Box<dyn tokio::io::AsyncWrite + Send + Unpin>,
    pub stdout: Box<dyn tokio::io::AsyncRead + Send + Unpin>,
    pub stderr: Box<dyn tokio::io::AsyncRead + Send + Unpin>,
}

/// A running stdio process, as the runtime gives it.
pub struct SandboxStdio {
    pub pipes: StdioPipes,
    /// The exit code once the process ended. `None` where no code is known.
    pub exit: oneshot::Receiver<Option<i32>>,
    /// `terminate` kills the process. It returns at once.
    pub control: Arc<dyn ProcessControl>,
}

/// The slot of a scope, held with its VM running (EAC-FR-DWBS). Dropping it
/// gives the slot back.
pub struct HeldVm {
    pub(super) vm: String,
    pub(super) booted: tokio::sync::OwnedMutexGuard<Option<Booted>>,
    pub(super) runtime: Arc<dyn SandboxRuntime>,
    pub(super) stdio_kill_grace: Duration,
}

impl HeldVm {
    /// The name of the VM the slot holds.
    pub fn vm(&self) -> &str {
        &self.vm
    }

    /// The runtime of the VM, for a command of the turn that holds the slot
    /// (EAP-FR-JHGK).
    pub fn runtime(&self) -> Arc<dyn SandboxRuntime> {
        self.runtime.clone()
    }
}

/// A stdio process that runs in a held VM. [`HeldStdio::release`] ends it
/// and gives the slot back.
pub struct HeldStdio {
    held: HeldVm,
    control: Arc<dyn ProcessControl>,
    exit: oneshot::Receiver<Option<i32>>,
}

impl HeldVm {
    /// EAP-FR-KGSE: the run step of a stdio launch. It starts `process` in the
    /// held VM and keeps the slot for the life of the process. A process that
    /// cannot start makes the VM untrusted, as for a CLI launch: it is
    /// stopped, and the next launch of the scope boots a new one.
    pub async fn start_stdio<S>(
        mut self,
        sink: &S,
        process: SandboxStdioProcess,
    ) -> Result<(StdioPipes, HeldStdio), SandboxLaunchError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        match self.runtime.start_stdio(&self.vm, process).await {
            Ok(started) => {
                logging::log_info(
                    sink,
                    &BUFFER,
                    &DOMAINS,
                    "sandbox stdio process started",
                    log_fields! { "vm" => self.vm.as_str() },
                );
                let running =
                    HeldStdio { held: self, control: started.control, exit: started.exit };
                Ok((started.pipes, running))
            }
            Err(error) => {
                if matches!(error, RuntimeError::LaunchFailed(_) | RuntimeError::Unavailable) {
                    logging::log_warn(
                        sink,
                        &BUFFER,
                        &DOMAINS,
                        "sandbox VM could not start the stdio process and will be rebooted",
                        log_fields! { "vm" => self.vm.as_str() },
                    );
                    *self.booted = None;
                    self.runtime.stop(&self.vm).await;
                }
                Err(SandboxLaunchError::Runtime(error))
            }
        }
    }
}

impl SandboxPool {
    /// A pool whose stdio processes have a kill grace other than
    /// [`STDIO_KILL_GRACE`], for a test.
    #[cfg(test)]
    pub fn with_stdio_kill_grace(mut self, grace: Duration) -> SandboxPool {
        self.stdio_kill_grace = grace;
        self
    }
}

impl HeldStdio {
    /// The name of the VM the process runs in.
    pub fn vm(&self) -> &str {
        &self.held.vm
    }

    /// The runtime of the VM, for a command that runs beside the process in
    /// the same VM (EAP-FR-JHGK).
    pub fn runtime(&self) -> Arc<dyn SandboxRuntime> {
        self.held.runtime.clone()
    }

    /// EAP-FR-QJIB / EAC-FR-KWXB: end the process, whatever state it is in,
    /// and give the slot back. The VM outlives the call, as it does for a CLI
    /// launch. A process whose end the VM does not report within the kill
    /// grace can still write in the mounted working copy, so its VM is
    /// stopped, and the next launch of the scope boots a new one.
    pub async fn release<S>(self, sink: &S)
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let HeldStdio { mut held, control, exit } = self;
        control.terminate();
        let ended = tokio::time::timeout(held.stdio_kill_grace, exit).await;
        if ended.is_err() {
            logging::log_warn(
                sink,
                &BUFFER,
                &DOMAINS,
                "sandbox stdio process did not report its end after the kill, so its VM is stopped",
                log_fields! { "vm" => held.vm.as_str() },
            );
            *held.booted = None;
            held.runtime.stop(&held.vm).await;
        } else {
            logging::log_info(
                sink,
                &BUFFER,
                &DOMAINS,
                "sandbox stdio process ended",
                log_fields! { "vm" => held.vm.as_str() },
            );
        }
        drop(held);
    }
}
