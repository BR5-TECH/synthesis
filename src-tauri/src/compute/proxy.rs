//! The program that carries an SSH connection (CPV-FR-JXME), as `ProxyCommand`
//! does for `ssh`. It runs on the computer that connects.

use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use process_wrap::tokio::{ChildWrapper, CommandWrap};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};
use tokio::process::{ChildStdin, ChildStdout};

use super::ssh::SshTarget;
use super::{ComputeError, ERR_PROVIDER_INVALID, ERR_SSH_UNREACHABLE};

/// How much of the error output is kept, and how much of it the author sees.
const TAIL_BYTES: usize = 4 * 1024;
const LONGEST_LINE: usize = 300;
/// A command that fails ends its output soon after its stream.
const END_LIMIT: Duration = Duration::from_secs(1);

/// The words that stand for the target. A word that is not known stays.
fn expand(command: &str, host: &str, port: u16, user: &str) -> String {
    let mut text = String::with_capacity(command.len());
    let mut rest = command.chars();
    while let Some(c) = rest.next() {
        if c != '%' {
            text.push(c);
            continue;
        }
        match rest.next() {
            Some('h' | 'n') => text.push_str(host),
            Some('p') => text.push_str(&port.to_string()),
            Some('r') => text.push_str(user),
            Some('%') => text.push('%'),
            other => {
                text.push('%');
                text.extend(other);
            }
        }
    }
    text
}

/// Whether a host or a user is one word for each shell, and no option of a
/// program.
fn is_plain(word: &str) -> bool {
    let known = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '@' | '+');
    !word.is_empty() && !word.starts_with('-') && word.chars().all(known)
}

/// The search path of the login shell, because an application that the desktop
/// starts has a short one.
async fn search_path() -> Option<&'static str> {
    #[cfg(unix)]
    return tokio::task::spawn_blocking(crate::terminals::tmux::locate::login_path)
        .await
        .ok()
        .flatten();
    #[cfg(not(unix))]
    None
}

fn in_a_shell(line: &str) -> tokio::process::Command {
    #[cfg(not(windows))]
    {
        let mut command = tokio::process::Command::new("/bin/sh");
        command.args(["-c", line]);
        command
    }
    #[cfg(windows)]
    {
        let mut command = tokio::process::Command::new("cmd");
        command.raw_arg("/D /S /C \"").raw_arg(line).raw_arg("\"");
        command
    }
}

/// A proxy command that runs. Its end is the end of this value.
pub struct Proxy {
    child: Box<dyn ChildWrapper>,
    streams: Option<(ChildStdout, ChildStdin)>,
    said: Arc<Mutex<Vec<u8>>>,
    reader: Option<tokio::task::JoinHandle<()>>,
}

impl Proxy {
    pub async fn start(command: &str, target: &SshTarget) -> Result<Self, ComputeError> {
        if !is_plain(&target.host) || !is_plain(&target.user) {
            return Err(ComputeError::new(
                ERR_PROVIDER_INVALID,
                "The host or the user has a character that a proxy command cannot take. Edit the SSH host.",
            ));
        }
        let mut command = in_a_shell(&expand(command, &target.host, target.port, &target.user));
        if let Some(path) = search_path().await {
            command.env("PATH", path);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut wrapped = CommandWrap::from(command);
        // The end reaches each process that the command started.
        #[cfg(unix)]
        wrapped.wrap(process_wrap::tokio::ProcessGroup::leader());
        #[cfg(windows)]
        wrapped.wrap(process_wrap::tokio::JobObject);
        let not_started =
            || ComputeError::new(ERR_SSH_UNREACHABLE, "The proxy command did not start.");
        let mut child = wrapped.spawn().map_err(|_| not_started())?;
        let streams = child.stdout().take().zip(child.stdin().take());
        let said = Arc::new(Mutex::new(Vec::new()));
        let reader = child.stderr().take().map(|errors| tokio::spawn(keep(errors, said.clone())));
        Ok(Self { child, streams: Some(streams.ok_or_else(not_started)?), said, reader })
    }

    /// The bytes of the SSH connection. They are given one time.
    pub fn stream(
        &mut self,
    ) -> Result<impl AsyncRead + AsyncWrite + Unpin + Send + 'static, russh::Error> {
        let (stdout, stdin) = self.streams.take().ok_or(russh::Error::Disconnect)?;
        Ok(tokio::io::join(stdout, stdin))
    }

    /// CPV-FR-KZJA: the last line of the error output, or `otherwise`.
    pub async fn why_it_ended(&mut self, otherwise: &str) -> String {
        if let Some(reader) = self.reader.take() {
            let _ = tokio::time::timeout(END_LIMIT, reader).await;
        }
        let said = self.said.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let said = String::from_utf8_lossy(&said);
        let last = said.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default();
        let last: String =
            last.trim().chars().filter(|c| !c.is_control()).take(LONGEST_LINE).collect();
        match last.is_empty() {
            true => format!("{otherwise} The connection goes through the proxy command."),
            false => format!("The proxy command made no connection. It says: {last}"),
        }
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

/// Read to the end, so that the command does not wait for room, and keep the
/// last part.
async fn keep(mut errors: impl AsyncRead + Unpin, said: Arc<Mutex<Vec<u8>>>) {
    let mut bytes = [0u8; 1024];
    while let Ok(count @ 1..) = errors.read(&mut bytes).await {
        let mut said = said.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        said.extend_from_slice(&bytes[..count]);
        let too_many = said.len().saturating_sub(TAIL_BYTES);
        said.drain(..too_many);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // CPV-FR-JXME.
    #[test]
    fn the_words_of_a_command_stand_for_the_target() {
        for (command, expected) in [
            ("nc %h %p", "nc box 2222"),
            ("ssm %r@%n 100%%", "ssm me@box 100%"),
            ("date +%s %", "date +%s %"),
        ] {
            assert_eq!(expand(command, "box", 2222, "me"), expected, "{command}");
        }
        for (word, plain) in [
            ("box.example.com", true),
            ("fd7a:115c:a1e0::1", true),
            ("i-0abc", true),
            ("-oProxy", false),
            ("a;b", false),
            ("$(id)", false),
            ("", false),
        ] {
            assert_eq!(is_plain(word), plain, "{word}");
        }
    }
}
