//! The seam between the run logic and a machine: run a shell script, stream
//! its output, and open a reverse tunnel. One SSH implementation serves every
//! provider (CPV-FR-ONEP).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use tokio::io::AsyncRead;

use super::{ComputeError, ERR_REMOTE_COMMAND};

pub type ShellFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What a remote script reads on its standard input.
pub enum Input {
    None,
    Bytes(Vec<u8>),
    /// A stream, for data that is too large to hold, such as an image.
    Reader(Pin<Box<dyn AsyncRead + Send>>),
}

/// Who receives the output of a remote script.
pub trait OutputSink: Send {
    fn stdout(&mut self, chunk: &[u8]);
    fn stderr(&mut self, chunk: &[u8]);
}

/// The largest output that [`capture`] keeps of each stream.
const CAPTURE_LIMIT: usize = 4 * 1024 * 1024;

/// The output of one finished script.
#[derive(Default, Debug)]
pub struct Captured {
    pub status: u32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Captured {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim().to_string()
    }
}

impl OutputSink for Captured {
    fn stdout(&mut self, chunk: &[u8]) {
        let room = CAPTURE_LIMIT.saturating_sub(self.stdout.len());
        self.stdout.extend_from_slice(&chunk[..chunk.len().min(room)]);
    }

    fn stderr(&mut self, chunk: &[u8]) {
        let room = CAPTURE_LIMIT.saturating_sub(self.stderr.len());
        self.stderr.extend_from_slice(&chunk[..chunk.len().min(room)]);
    }
}

/// The output of a script, up to a limit that the caller sets. A larger output
/// is an error and not a part of it.
struct Whole {
    bytes: Vec<u8>,
    limit: usize,
    too_large: bool,
}

impl OutputSink for Whole {
    fn stdout(&mut self, chunk: &[u8]) {
        if self.bytes.len() + chunk.len() > self.limit {
            self.too_large = true;
        } else {
            self.bytes.extend_from_slice(chunk);
        }
    }

    fn stderr(&mut self, _chunk: &[u8]) {}
}

/// The whole standard output of a script that succeeds.
pub async fn read_whole(
    shell: &dyn RemoteShell,
    script: &str,
    limit: usize,
) -> Result<Vec<u8>, ComputeError> {
    let mut whole = Whole { bytes: Vec::new(), limit, too_large: false };
    let status = shell.run(script, Input::None, &mut whole).await?;
    if status != 0 || whole.too_large {
        return Err(ComputeError::new(
            super::ERR_REMOTE_COMMAND,
            "The files of the run could not be read from the machine.",
        ));
    }
    Ok(whole.bytes)
}

/// A reverse tunnel from the machine to a port of this computer. It stays open
/// as long as the connection that made it.
pub struct Tunnel {
    pub remote_port: u16,
}

/// One connection to one machine.
pub trait RemoteShell: Send + Sync {
    /// Run `script` with `sh` and answer its exit status. An error means that
    /// the connection was lost or never made, not that the script failed.
    fn run<'a>(
        &'a self,
        script: &'a str,
        input: Input,
        sink: &'a mut dyn OutputSink,
    ) -> ShellFuture<'a, Result<u32, ComputeError>>;

    /// REX-FR-SERV: make `127.0.0.1:<port>` on the machine reach
    /// `127.0.0.1:local_port` on this computer. `preferred` is the remote port
    /// an earlier tunnel of the same session used.
    fn reverse_tunnel<'a>(
        &'a self,
        local_port: u16,
        preferred: Option<u16>,
    ) -> ShellFuture<'a, Result<Tunnel, ComputeError>>;
}

pub type Shell = Arc<dyn RemoteShell>;

/// Run a script and keep its output.
pub async fn capture(
    shell: &dyn RemoteShell,
    script: &str,
    input: Input,
) -> Result<Captured, ComputeError> {
    let mut captured = Captured::default();
    captured.status = shell.run(script, input, &mut captured).await?;
    Ok(captured)
}

/// Run a script that must succeed. The error names the step and no output,
/// which can hold project content.
pub async fn check(
    shell: &dyn RemoteShell,
    script: &str,
    input: Input,
    step: &str,
) -> Result<Captured, ComputeError> {
    let captured = capture(shell, script, input).await?;
    if captured.status != 0 {
        return Err(ComputeError::new(
            ERR_REMOTE_COMMAND,
            format!("The step \"{step}\" failed on the machine (exit {}).", captured.status),
        ));
    }
    Ok(captured)
}

/// `text` as one word of `sh`.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Each word quoted, joined with a space.
pub fn quote_all<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    words.into_iter().map(quote).collect::<Vec<_>>().join(" ")
}
