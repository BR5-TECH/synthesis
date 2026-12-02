//! The launch agent that runs the tmux server on macOS (TRS-FR-GJTU ..
//! TRS-FR-BPWZ, TRS-FR-GOZX).
//!
//! At a quit, macOS force-quits each process that an application leaves
//! behind, unless Background Task Management manages it. So on macOS the
//! server is not a child of the application: it is the program of a launch
//! agent of the bundle, which the module registers through `SMAppService`
//! and starts with `launchctl kickstart`.

use std::time::{Duration, Instant};

use super::commands::{server_probe, ServerStart};
use super::TmuxRunner;

/// TRS-FR-GJTU: the label of the launch agent.
pub const LABEL: &str = "tech.br5.synthesis.tmux";

/// TRS-FR-GJTU: the name of the agent's plist in `Contents/Library/LaunchAgents`.
pub const PLIST_NAME: &str = "tech.br5.synthesis.tmux.plist";

/// TRS-FR-EPDW: the argument that starts the executable as the server.
pub const SERVER_ARG: &str = "--tmux-server";

/// TRS-FR-GGBW: the longest wait for the started server to answer. The
/// program of the agent can need a login shell (5 s) and `tmux -V` (5 s)
/// before the server listens.
pub const ANSWER_LIMIT: Duration = Duration::from_secs(15);

/// The time between two checks while the module waits for the server.
const ANSWER_POLL: Duration = Duration::from_millis(100);

/// The launch agent, as the module reaches it.
pub trait ServerAgent: Send + Sync {
    /// TRS-FR-QTXR: `Err` with the cause where the agent cannot serve at all.
    fn available(&self) -> Result<(), &'static str>;
    /// Whether the agent's status is enabled.
    fn enabled(&self) -> bool;
    /// Registers the agent through `SMAppService`.
    fn register(&self) -> Result<(), &'static str>;
    /// Starts the agent's program.
    fn start(&self) -> Result<(), &'static str>;
}

/// TRS-FR-GOZX: a step of [`ensure`] that gets an `INFO` record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Registered,
    Started,
}

/// Whether the server answers. The call starts no server.
fn answers(runner: &dyn TmuxRunner) -> bool {
    runner.run(&server_probe()).is_ok()
}

/// TRS-FR-GGBW, TRS-FR-QTXR: makes sure that a server answers before a create.
/// Returns where the server of the create comes from, or the cause why the
/// agent cannot serve; the caller then starts the server with the create.
/// `note` gets each registration and each start.
pub fn ensure(
    runner: &dyn TmuxRunner,
    agent: &dyn ServerAgent,
    limit: Duration,
    note: &dyn Fn(Step),
) -> Result<ServerStart, &'static str> {
    if answers(runner) {
        return Ok(ServerStart::Agent);
    }
    agent.available()?;
    if !agent.enabled() {
        agent.register()?;
        note(Step::Registered);
        if !agent.enabled() {
            return Err("agent_not_enabled");
        }
    }
    agent.start()?;
    note(Step::Started);
    let deadline = Instant::now() + limit;
    loop {
        if answers(runner) {
            return Ok(ServerStart::Agent);
        }
        if Instant::now() >= deadline {
            return Err("agent_no_answer");
        }
        std::thread::sleep(ANSWER_POLL);
    }
}

/// Exit codes of the server mode (TRS-FR-EPDW).
pub const EXIT_NO_TMUX: i32 = 69;
pub const EXIT_EXEC_FAILED: i32 = 71;

/// TRS-FR-EPDW: what the server mode does.
#[derive(Debug)]
pub enum ServerMode {
    /// The process ends with this status.
    Exit(i32),
    /// The process becomes this tmux server.
    Exec(std::process::Command),
}

/// What the tmux of this machine is, as the server mode reads it.
pub struct ServerHost<'a> {
    /// The usable tmux, or `None`.
    pub usable_tmux: &'a dyn Fn() -> Option<String>,
    /// Whether a server answers on the socket, for the given tmux.
    pub answers: &'a dyn Fn(&str) -> bool,
}

/// TRS-FR-EPDW: the server mode for the arguments of the process, or `None`
/// where the arguments start the application.
pub fn server_mode(
    mut args: impl Iterator<Item = std::ffi::OsString>,
    host: &ServerHost,
) -> Option<ServerMode> {
    if args.nth(1)? != SERVER_ARG {
        return None;
    }
    let Some(program) = (host.usable_tmux)() else { return Some(ServerMode::Exit(EXIT_NO_TMUX)) };
    if (host.answers)(&program) {
        // A server that listens already keeps the socket; a second one
        // would take it over.
        return Some(ServerMode::Exit(0));
    }
    Some(ServerMode::Exec(server_command(&program)))
}

/// TRS-FR-EPDW: the command of the tmux server, with no variable that makes
/// tmux think it runs inside another tmux.
pub fn server_command(program: &str) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.args(server_args());
    for name in super::runner::NESTING_VARIABLES {
        command.env_remove(name);
    }
    command
}

/// TRS-FR-EPDW: where this process was started as the server of the launch
/// agent, replace it with the tmux server, and return the exit code where
/// that does not happen. `None` is the application.
#[cfg(unix)]
pub fn server_main_from_args() -> Option<i32> {
    use std::os::unix::process::CommandExt as _;
    let host = ServerHost {
        usable_tmux: &|| {
            let program = super::locate::find_tmux()?;
            let version = super::locate::read_version(&program)?;
            super::locate::version_usable(&version).then_some(program)
        },
        answers: &|program| {
            let tmux =
                super::runner::RealTmux { program: program.into(), socket: super::SOCKET.into() };
            tmux.run(&server_probe()).is_ok()
        },
    };
    match server_mode(std::env::args_os(), &host)? {
        ServerMode::Exit(code) => Some(code),
        ServerMode::Exec(mut command) => {
            // `exec` returns only where it failed.
            let _ = command.exec();
            Some(EXIT_EXEC_FAILED)
        }
    }
}

/// TRS-FR-EPDW: the arguments of the server: the arguments of every call, and
/// a server that stays in the foreground for launchd.
pub fn server_args() -> Vec<String> {
    let mut args = super::runner::base_args(super::SOCKET);
    args.push("-D".into());
    args
}

/// The launch agent of this process, where the platform has one.
pub fn host_agent() -> Option<std::sync::Arc<dyn ServerAgent>> {
    #[cfg(target_os = "macos")]
    {
        Some(std::sync::Arc::new(super::agent_macos::BundleAgent))
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

#[cfg(test)]
#[path = "agent_tests.rs"]
mod tests;
