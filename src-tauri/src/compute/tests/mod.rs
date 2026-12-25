//! The doubles of compute that tests share: a secret store in memory, a shell
//! that runs scripts on this computer in place of a machine, a connector that
//! hands it out, and a second provider that no run logic knows
//! (CPV-FR-ONEP).

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::shell::{Input, OutputSink, RemoteShell, Shell, ShellFuture, Tunnel};
use super::ssh::SshTarget;
use super::{ComputeError, ERR_SSH_UNREACHABLE};
use crate::github_tokens::{SecretStore, SecretUnavailable};

mod aws;
mod aws_login;
mod commands;
mod fake_api;
mod hetzner;
mod host_tools;
mod lifetime;
mod manager;
mod provider_fake;
mod registry;
mod set_aside;
mod ssh;
mod ssh_server;
mod world;

pub(crate) use provider_fake::FakeProvider;

#[derive(Default)]
pub(crate) struct MemorySecrets(pub(crate) Mutex<HashMap<String, String>>);

impl SecretStore for MemorySecrets {
    fn set(&self, id: &str, secret: &str) -> Result<(), SecretUnavailable> {
        self.0.lock().unwrap().insert(id.to_string(), secret.to_string());
        Ok(())
    }
    fn get(&self, id: &str) -> Result<Option<String>, SecretUnavailable> {
        Ok(self.0.lock().unwrap().get(id).cloned())
    }
    fn delete(&self, id: &str) -> Result<(), SecretUnavailable> {
        self.0.lock().unwrap().remove(id);
        Ok(())
    }
}

/// A machine that is this computer: each script runs in `sh`, with the given
/// environment in front of the inherited one. A test can cut the link of the
/// next scripts that hold a marker.
#[derive(Default)]
pub(crate) struct LocalMachine {
    pub(crate) env: Vec<(String, String)>,
    pub(crate) scripts: Mutex<Vec<String>>,
    pub(crate) cut_marker: &'static str,
    pub(crate) cuts: AtomicU32,
    /// A script goes on after its future is dropped, as over SSH.
    pub(crate) detaches: AtomicBool,
    /// A script that holds this text gets no answer.
    pub(crate) unanswered: Mutex<&'static str>,
}

impl LocalMachine {
    pub(crate) fn new(env: Vec<(String, String)>) -> Arc<Self> {
        Arc::new(Self { env, ..Default::default() })
    }
}

/// Run one script in `sh`, as the SSH server of a machine does.
async fn run_sh(
    script: &str,
    env: &[(String, String)],
    input: Input,
    sink: &mut dyn OutputSink,
    kill_on_drop: bool,
) -> std::io::Result<u32> {
    let mut child = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(kill_on_drop)
        .spawn()?;
    let mut stdin = child.stdin.take().expect("piped");
    let writer = tokio::spawn(async move {
        match input {
            Input::None => {}
            Input::Bytes(bytes) => {
                let _ = stdin.write_all(&bytes).await;
            }
            Input::Reader(mut reader) => {
                let _ = tokio::io::copy(&mut reader, &mut stdin).await;
            }
        }
    });
    let mut stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    let (mut out, mut err) = ([0u8; 4096], [0u8; 4096]);
    let (mut out_open, mut err_open) = (true, true);
    while out_open || err_open {
        tokio::select! {
            read = stdout.read(&mut out), if out_open => match read? {
                0 => out_open = false,
                n => sink.stdout(&out[..n]),
            },
            read = stderr.read(&mut err), if err_open => match read? {
                0 => err_open = false,
                n => sink.stderr(&err[..n]),
            },
        }
    }
    let status = child.wait().await?;
    writer.abort();
    Ok(status.code().unwrap_or(255) as u32)
}

fn lost() -> ComputeError {
    ComputeError::new(ERR_SSH_UNREACHABLE, "The link was lost.")
}

impl RemoteShell for LocalMachine {
    fn run<'a>(
        &'a self,
        script: &'a str,
        input: Input,
        sink: &'a mut dyn OutputSink,
    ) -> ShellFuture<'a, Result<u32, ComputeError>> {
        Box::pin(async move {
            // The host key change of a new VM must not run on this computer.
            assert!(!script.contains("ssh_host_"), "a script that changes the host keys");
            self.scripts.lock().unwrap().push(script.to_string());
            let cut = !self.cut_marker.is_empty()
                && script.contains(self.cut_marker)
                && self.cuts.load(Ordering::SeqCst) > 0;
            if cut {
                self.cuts.fetch_sub(1, Ordering::SeqCst);
                return Err(lost());
            }
            let unanswered = *self.unanswered.lock().unwrap();
            if !unanswered.is_empty() && script.contains(unanswered) {
                std::future::pending::<()>().await;
            }
            let kill = !self.detaches.load(Ordering::SeqCst);
            run_sh(script, &self.env, input, sink, kill).await.map_err(|_| lost())
        })
    }

    fn reverse_tunnel<'a>(
        &'a self,
        local_port: u16,
        _preferred: Option<u16>,
    ) -> ShellFuture<'a, Result<Tunnel, ComputeError>> {
        // The machine is this computer, so the port is reachable already.
        Box::pin(async move { Ok(Tunnel { remote_port: local_port }) })
    }
}

/// Hands out one shell for every target, and records each target.
pub(crate) struct FixedConnector {
    pub(crate) shell: Shell,
    pub(crate) targets: Mutex<Vec<(String, Option<String>)>>,
    /// The connections that fail before one succeeds.
    pub(crate) refusals: AtomicU32,
    /// The code of these failures, where it is not that of a lost link.
    pub(crate) refusal: Mutex<Option<&'static str>>,
    /// A connection waits while this is set.
    pub(crate) slow: AtomicBool,
}

impl FixedConnector {
    pub(crate) fn new(shell: Shell) -> Arc<Self> {
        let (targets, refusals, refusal, slow) = Default::default();
        Arc::new(Self { shell, targets, refusals, refusal, slow })
    }
}

impl super::manager::Connector for FixedConnector {
    fn connect<'a>(
        &'a self,
        target: &'a SshTarget,
    ) -> ShellFuture<'a, Result<Shell, ComputeError>> {
        Box::pin(async move {
            self.targets.lock().unwrap().push((target.host.clone(), target.fingerprint.clone()));
            while self.slow.load(Ordering::SeqCst) {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            if self.refusals.load(Ordering::SeqCst) > 0 {
                self.refusals.fetch_sub(1, Ordering::SeqCst);
                let code = *self.refusal.lock().unwrap();
                return Err(code.map_or_else(lost, |code| ComputeError::new(code, "Refused.")));
            }
            Ok(self.shell.clone())
        })
    }
}

/// A folder with executable stand-ins for programs of a machine.
#[cfg(target_os = "linux")]
pub(crate) fn fake_programs(
    dir: &std::path::Path,
    programs: &[(&str, &str)],
) -> std::path::PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for (name, body) in programs {
        let path = bin.join(name);
        std::fs::write(&path, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    bin
}
