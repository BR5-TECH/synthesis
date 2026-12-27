//! A host that is a folder of this computer. The program is installed from its
//! package, as on a real host.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use synthesis_lib::compute::shell::{Input, OutputSink, RemoteShell, ShellFuture, Tunnel};
use synthesis_lib::compute::{ComputeError, ERR_SSH_UNREACHABLE};
use synthesis_lib::environment::laptop::reach::{Asks, Failure, Machine, Machines, Reader, Writer};
use synthesis_lib::runtime::AppHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A host whose home is a folder. It can be out of reach.
pub struct Host {
    pub home: PathBuf,
    pub reachable: AtomicBool,
    pub tunnels: Mutex<Vec<tokio::process::Child>>,
}

impl Host {
    pub fn sh(&self, script: &str) -> tokio::process::Command {
        let mut sh = tokio::process::Command::new("sh");
        sh.args(["-c", script]).env("HOME", &self.home).env_remove("SYNTHESIS_HOST_HOME");
        let path = std::env::var("PATH").unwrap_or_default();
        sh.env("PATH", format!("{}:{path}", self.home.join("bin").display()));
        sh.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        sh
    }

    /// Lose each connection, as a laptop that closes does.
    pub fn cut(&self) {
        for mut tunnel in self.tunnels.lock().unwrap().drain(..) {
            tunnel.start_kill().unwrap();
        }
    }
}

pub struct Shell(pub Arc<Host>);

impl RemoteShell for Shell {
    fn run<'a>(
        &'a self,
        script: &'a str,
        input: Input,
        sink: &'a mut dyn OutputSink,
    ) -> ShellFuture<'a, Result<u32, ComputeError>> {
        Box::pin(async move {
            let mut child = self.0.sh(script).spawn().unwrap();
            let mut stdin = child.stdin.take().unwrap();
            match input {
                Input::None => {}
                Input::Bytes(bytes) => stdin.write_all(&bytes).await.unwrap(),
                Input::Reader(mut reader) => {
                    let mut bytes = Vec::new();
                    reader.read_to_end(&mut bytes).await.unwrap();
                    stdin.write_all(&bytes).await.unwrap();
                }
            }
            drop(stdin);
            let done = child.wait_with_output().await.unwrap();
            sink.stdout(&done.stdout);
            sink.stderr(&done.stderr);
            Ok(done.status.code().unwrap_or(255) as u32)
        })
    }

    fn reverse_tunnel<'a>(
        &'a self,
        _local_port: u16,
        _preferred: Option<u16>,
    ) -> ShellFuture<'a, Result<Tunnel, ComputeError>> {
        unreachable!("a connection to an environment makes no reverse tunnel")
    }
}

impl Machine for Shell {
    fn join<'a>(
        &'a self,
        script: &'a str,
    ) -> ShellFuture<'a, Result<(Reader, Writer), ComputeError>> {
        Box::pin(async move {
            let mut child = self.0.sh(script).spawn().unwrap();
            let (reader, writer) = (child.stdout.take().unwrap(), child.stdin.take().unwrap());
            self.0.tunnels.lock().unwrap().push(child);
            Ok((Box::new(reader) as Reader, Box::new(writer) as Writer))
        })
    }

    fn address(&self) -> String {
        "box".to_string()
    }
}

/// Each SSH host is the one with its name, or the first one.
pub struct Hosts(pub Vec<(&'static str, Arc<Host>)>);

/// Where the host asks the author for an approval.
pub const APPROVAL: &str = "https://login.example.com/a/1f2";

impl Machines for Hosts {
    fn open<'a>(
        &'a self,
        _app: &'a AppHandle,
        host: &'a str,
        asks: Asks<'a>,
    ) -> ShellFuture<'a, Result<Arc<dyn Machine>, Failure>> {
        let named = self.0.iter().find(|(name, _)| *name == host).unwrap_or(&self.0[0]);
        let host = named.1.clone();
        Box::pin(async move {
            if host.reachable.load(Ordering::SeqCst) {
                asks(Some(APPROVAL));
                asks(None);
                Ok(Arc::new(Shell(host)) as Arc<dyn Machine>)
            } else {
                Err(ComputeError { code: ERR_SSH_UNREACHABLE, message: "No way.".into() }.into())
            }
        })
    }
}

/// The package that a build makes. The debug program has hundreds of megabytes, and each
/// test packs and installs it: so it goes without its symbols, as in a release, and with
/// the fastest compression.
pub fn package(at: &Path) {
    let whole = tempfile::tempdir().unwrap();
    let program = whole.path().join("synthesis-host");
    std::fs::copy(env!("CARGO_BIN_EXE_synthesis-host"), &program).unwrap();
    std::fs::create_dir_all(at).unwrap();
    let stripped = std::process::Command::new("strip").arg(&program).status().unwrap();
    assert!(stripped.success());
    let system = if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let name = format!("synthesis-host-{system}-{}.tar.gz", std::env::consts::ARCH);
    let mut tar = std::process::Command::new("tar")
        .args(["cf", "-", "-C"])
        .arg(whole.path())
        .arg("synthesis-host")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let packed = std::process::Command::new("gzip")
        .arg("-1")
        .stdin(tar.stdout.take().unwrap())
        .stdout(std::fs::File::create(at.join(name)).unwrap())
        .status()
        .unwrap();
    assert!(tar.wait().unwrap().success() && packed.success());
}

pub fn repository(at: &Path) -> String {
    std::fs::create_dir_all(at).unwrap();
    std::fs::write(at.join("README.md"), "# Widgets\n").unwrap();
    let steps =
        ["init -q -b main", "add .", "-c user.name=A -c user.email=a@example.com commit -qm First"];
    for step in steps {
        let git = std::process::Command::new("git").args(step.split(' ')).current_dir(at).status();
        assert!(git.unwrap().success());
    }
    at.canonicalize().unwrap().to_string_lossy().into_owned()
}

/// Ends the service of the test, also where the test fails.
pub struct Ends(pub Arc<Host>);

impl Drop for Ends {
    fn drop(&mut self) {
        let _ = std::process::Command::new(env!("CARGO_BIN_EXE_synthesis-host"))
            .arg("stop")
            .env("SYNTHESIS_HOST_HOME", self.0.home.join(".synthesis-host"))
            .output();
    }
}
