//! The outside dependencies — the filesystem and another program — behind
//! traits, and the real implementations of them.

use super::*;
use crate::embeddings::InheritedEnvironment;

// ---------------------------------------------------------------------------
// The outside dependencies, behind traits
// ---------------------------------------------------------------------------

/// The filesystem, narrowed to the two questions this module asks of it.
pub trait FileProbe: Send + Sync {
    /// Does a regular file exist at this path?
    fn exists(&self, path: &Path) -> bool;
    /// Is it executable by this process? Unix-only in practice; on Windows
    /// existence is the whole test.
    fn is_executable(&self, path: &Path) -> bool;

    /// Does a directory exist at this path? Used only to decide whether a
    /// vendor's own login directory is on this machine (AIC-FR-30); nothing
    /// here opens it or reads a byte of it.
    ///
    /// Required, so that no probe reaches the disk by a default: a test probe
    /// answers from its own fixture, and the real probe asks through the named
    /// exception of `crate::fs::path_probe`.
    fn dir_exists(&self, path: &Path) -> bool;
}

/// What a finished child process said.
#[derive(Clone, Debug, Default)]
pub struct CliOutput {
    pub stdout: String,
    pub stderr: String,
    pub success: bool,
}

impl CliOutput {
    /// Version banners land on stdout for some CLIs and stderr for others, so
    /// every inspection reads both.
    pub fn combined(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }
}

/// Why running a binary did not produce output.
#[derive(Debug, PartialEq, Eq)]
pub enum RunError {
    NotFound,
    NotExecutable,
    /// Exceeded the bounded timeout; the child was terminated (AIC-FR-04).
    TimedOut,
    Failed(String),
}

/// Running a child process, narrowed to the one shape this module needs: a
/// bounded, argument-fixed invocation whose output is captured.
pub trait CliRunner: Send + Sync {
    fn run(&self, path: &Path, args: &[&str], timeout: Duration) -> Result<CliOutput, RunError>;
}

/// Production filesystem probe.
pub struct RealFileProbe;

/// FSA-FR-19 exception, deliberate: `path` is a CLI binary the *user* named
/// (AII-FR-05) or one detection found on `PATH` — `/usr/local/bin/claude`,
/// somewhere in a Homebrew prefix, anywhere on the machine — or a vendor's own
/// login folder. It is not project content and lies outside every allowlisted
/// root by construction, so routing it through the shared instance would
/// refuse every real path. Each answer comes from the named probes of
/// `crate::fs::path_probe`, which read nothing.
impl FileProbe for RealFileProbe {
    fn exists(&self, path: &Path) -> bool {
        crate::fs::probe_is_file(path)
    }

    fn is_executable(&self, path: &Path) -> bool {
        crate::fs::probe_is_executable(path)
    }

    fn dir_exists(&self, path: &Path) -> bool {
        crate::fs::probe_is_dir(path)
    }
}

/// Production child-process runner.
///
/// The timeout is enforced by polling rather than by blocking on the child:
/// `wait_with_output` consumes the handle, which would leave nothing to kill
/// when the deadline passed. Output is drained on threads so a binary that fills
/// a pipe buffer cannot deadlock against our own wait.
///
/// AIC-FR-04: the child leads a process group of its own, so the kill on the
/// deadline reaches every process it started, and the wait for the drain
/// threads is bounded. A process that holds a pipe open cannot stop the call
/// from returning.
pub struct RealCliRunner;

/// How long the drain threads are given to see the end of their pipe after
/// the child has ended, before what still holds the pipe is killed.
const DRAIN_GRACE: Duration = Duration::from_secs(2);

impl CliRunner for RealCliRunner {
    fn run(&self, path: &Path, args: &[&str], timeout: Duration) -> Result<CliOutput, RunError> {
        use std::process::{Command, Stdio};

        let mut command = Command::new(path);
        command
            .with_inherited_hub_environment()
            .args(args)
            // AIC-FR-04: a working directory this module chooses. The open
            // project's path is deliberately not used — nothing about the
            // project reaches a CLI from here.
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => {
                return Err(match e.kind() {
                    std::io::ErrorKind::NotFound => RunError::NotFound,
                    std::io::ErrorKind::PermissionDenied => RunError::NotExecutable,
                    _ => RunError::Failed(e.to_string()),
                })
            }
        };

        let out_drain = drain(child.stdout.take());
        let err_drain = drain(child.stderr.take());

        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        // AIC-FR-04: terminate rather than wait indefinitely.
                        // The group goes first, while its leader is not yet
                        // reaped, so the group id cannot name another group.
                        // The reaping `wait` is what keeps a zombie from being
                        // left behind.
                        kill_group(&child);
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = collect(&out_drain, &err_drain, None, None);
                        return Err(RunError::TimedOut);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => {
                    kill_group(&child);
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(RunError::Failed(e.to_string()));
                }
            }
        };

        // The child has ended. A process it started can still hold a pipe
        // open, and the drain would then wait for that process. It is given a
        // grace, and then the rest of the group is killed. The leader is
        // reaped, but a process that holds the pipe keeps the group, and the
        // system does not give a group id that is in use to a new process.
        let (mut stdout, mut stderr) = collect(&out_drain, &err_drain, None, None);
        if stdout.is_none() || stderr.is_none() {
            kill_group(&child);
            (stdout, stderr) = collect(&out_drain, &err_drain, stdout, stderr);
        }

        Ok(CliOutput {
            stdout: stdout.unwrap_or_default(),
            stderr: stderr.unwrap_or_default(),
            success: status.success(),
        })
    }
}

/// Read one pipe to its end on a thread of its own, and send the text when the
/// pipe closes. The caller waits for it with a bound.
fn drain<R: std::io::Read + Send + 'static>(pipe: Option<R>) -> std::sync::mpsc::Receiver<String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    crate::project_scope::context::thread_spawn(move || {
        let text = pipe.map(read_lossy).unwrap_or_default();
        // The caller may have stopped waiting; nothing reads the text then.
        let _ = sender.send(text);
    });
    receiver
}

/// AIC-FR-05: read a pipe to its end as text. A byte that is not UTF-8
/// becomes U+FFFD, so one bad byte in a banner does not make the whole output
/// empty. A read error keeps the bytes that came before it, and is logged.
fn read_lossy<R: std::io::Read>(mut pipe: R) -> String {
    let mut bytes = Vec::new();
    if let Err(error) = pipe.read_to_end(&mut bytes) {
        logging::log_warn(
            &logging::Unpublished,
            &logging::BUFFER,
            &[Domain::Backend],
            "agentic CLI output read failed",
            log_fields! { "error_kind" => format!("{:?}", error.kind()), "bytes_read" => bytes.len() },
        );
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Wait, for one [`DRAIN_GRACE`] in all, for the text of the drains that have
/// not given it yet.
fn collect(
    out_drain: &std::sync::mpsc::Receiver<String>,
    err_drain: &std::sync::mpsc::Receiver<String>,
    stdout: Option<String>,
    stderr: Option<String>,
) -> (Option<String>, Option<String>) {
    let until = Instant::now() + DRAIN_GRACE;
    let take = |drain: &std::sync::mpsc::Receiver<String>, held: Option<String>| {
        held.or_else(|| drain.recv_timeout(until.saturating_duration_since(Instant::now())).ok())
    };
    let stdout = take(out_drain, stdout);
    let stderr = take(err_drain, stderr);
    (stdout, stderr)
}

/// AIC-FR-04: kill every process of the child's group. A group that is gone
/// already is the outcome that is asked for.
fn kill_group(child: &std::process::Child) {
    #[cfg(unix)]
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        // SAFETY: `killpg` touches no memory of this process.
        unsafe {
            libc::killpg(group, libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    let _ = child;
}
