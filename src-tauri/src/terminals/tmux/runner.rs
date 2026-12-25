//! The two seams to tmux: one command list that runs to its end, and one
//! client on a pseudo-terminal (TRS-FR-ZOZO, TRS-FR-BHCB).

use std::io;
use std::time::Duration;

use crate::host_program::RunError;
use crate::terminals::process::{terminal_env, HostCommand, ProcessHandle};

/// Why a tmux call failed. It names the cause and never holds output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TmuxError {
    /// tmux did not start.
    Spawn,
    /// tmux did not end in time.
    Timeout,
    /// tmux ended with a failure status, for example for a session that is gone.
    Status,
    /// tmux answered with output that the module cannot read.
    Output,
}

impl TmuxError {
    pub fn cause(self) -> &'static str {
        match self {
            TmuxError::Spawn => "tmux_spawn",
            TmuxError::Timeout => "tmux_timeout",
            TmuxError::Status => "tmux_status",
            TmuxError::Output => "tmux_output",
        }
    }
}

/// Runs one tmux command list on the application's socket.
pub trait TmuxRunner: Send + Sync {
    /// Runs `args` (commands joined by `;` arguments) and returns the standard
    /// output.
    fn run(&self, args: &[String]) -> Result<String, TmuxError>;
}

/// Starts a tmux client attached to one session, on a new pseudo-terminal.
pub trait ClientSpawner: Send + Sync {
    fn spawn(&self, session: &str, cols: u16, rows: u16) -> io::Result<ProcessHandle>;
}

/// The longest time one tmux call runs.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// Variables that make tmux think it runs inside another tmux.
pub const NESTING_VARIABLES: [&str; 2] = ["TMUX", "TMUX_PANE"];

/// The real tmux executable on one socket.
pub struct RealTmux {
    pub program: String,
    pub socket: String,
}

/// TRS-FR-ZOZO, TRS-FR-ANJK: the arguments of every tmux call: UTF-8 also
/// where the application has no locale, the application's socket, and no
/// configuration file of the user, also for a server that a client starts.
pub fn base_args(socket: &str) -> Vec<String> {
    vec!["-u".into(), "-L".into(), socket.into(), "-f".into(), "/dev/null".into()]
}

/// TRS-FR-BHCB: the command of a client attached to exactly one session.
pub fn client_command(program: &str, socket: &str, session: &str) -> HostCommand {
    let mut args = base_args(socket);
    args.extend(["attach-session".into(), "-t".into(), super::commands::exact(session)]);
    HostCommand {
        program: program.into(),
        args,
        cwd: "/".into(),
        env: terminal_env(),
        env_remove: NESTING_VARIABLES.iter().map(|s| s.to_string()).collect(),
    }
}

impl TmuxRunner for RealTmux {
    fn run(&self, args: &[String]) -> Result<String, TmuxError> {
        let mut command = std::process::Command::new(&self.program);
        command.args(base_args(&self.socket)).args(args);
        for name in NESTING_VARIABLES {
            command.env_remove(name);
        }
        run_bounded(command, CALL_TIMEOUT)
    }
}

/// Runs one tmux program to its end (TRS-FR-OMYR).
pub fn run_bounded(command: std::process::Command, timeout: Duration) -> Result<String, TmuxError> {
    crate::host_program::run_bounded(command, timeout).map_err(|error| match error {
        RunError::Spawn => TmuxError::Spawn,
        RunError::Timeout => TmuxError::Timeout,
        RunError::Status => TmuxError::Status,
    })
}

/// The real tmux client, on a host pseudo-terminal.
pub struct RealClients {
    pub program: String,
    pub socket: String,
}

#[cfg(unix)]
impl ClientSpawner for RealClients {
    fn spawn(&self, session: &str, cols: u16, rows: u16) -> io::Result<ProcessHandle> {
        let command = client_command(&self.program, &self.socket, session);
        crate::terminals::process::spawn_host(&command, cols, rows, None, None)
    }
}

#[cfg(not(unix))]
impl ClientSpawner for RealClients {
    fn spawn(&self, _session: &str, _cols: u16, _rows: u16) -> io::Result<ProcessHandle> {
        Err(io::Error::other("platform_unsupported"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TRS-FR-ZOZO, TRS-FR-ANJK, TRS-FR-BHCB: every call and every client uses
    // UTF-8, the module's socket, no user configuration, and an exact target,
    // and a client never sees the variables of an outer tmux.
    #[test]
    fn calls_and_clients_use_the_module_socket() {
        let base = base_args("sock");
        assert_eq!(base, ["-u", "-L", "sock", "-f", "/dev/null"]);
        let client = client_command("/bin/tmux", "sock", "syn-a-t1");
        assert_eq!(client.program, "/bin/tmux");
        assert!(client.args.starts_with(&base));
        assert!(client.args.ends_with(&["attach-session".into(), "-t".into(), "=syn-a-t1".into()]));
        assert_eq!(client.env_remove, ["TMUX", "TMUX_PANE"]);
        assert_eq!(client.env, terminal_env());
    }
}
