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

/// The status of the agent, as `SMAppService` gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    NotRegistered,
    Enabled,
    RequiresApproval,
    NotFound,
}

impl AgentStatus {
    /// DGC-FR-MFET: the status as the Diagnostics panel names it.
    pub fn code(self) -> &'static str {
        match self {
            AgentStatus::NotRegistered => "not_registered",
            AgentStatus::Enabled => "enabled",
            AgentStatus::RequiresApproval => "requires_approval",
            AgentStatus::NotFound => "not_found",
        }
    }
}

/// The launchd job of the agent: its state and its process id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobInfo {
    /// `running`, `not running`, or `not_loaded` where launchd has no job.
    pub state: String,
    pub pid: Option<u32>,
}

/// The launch agent, as the module reaches it.
pub trait ServerAgent: Send + Sync {
    /// TRS-FR-QTXR: `Err` with the cause where the agent cannot serve at all.
    fn available(&self) -> Result<(), &'static str>;
    /// DGC-FR-MFET: whether the bundle holds the plist of the agent.
    fn has_plist(&self) -> bool;
    /// DGC-FR-MFET: whether this macOS has `SMAppService`.
    fn service_available(&self) -> bool;
    /// The agent's status.
    fn status(&self) -> AgentStatus;
    /// Whether the agent's status is enabled.
    fn enabled(&self) -> bool {
        self.status() == AgentStatus::Enabled
    }
    /// Registers the agent through `SMAppService`.
    fn register(&self) -> Result<(), &'static str>;
    /// Starts the agent's program.
    fn start(&self) -> Result<(), &'static str>;
    /// TRS-FR-NMKC, DGC-FR-MFET: the launchd job of the agent.
    fn job(&self) -> JobInfo;
    /// TRS-FR-JMUM: opens the Login Items of System Settings.
    fn open_settings(&self) -> Result<(), &'static str>;
}

/// TRS-FR-GOZX, TRS-FR-NMKC: a step of [`ensure`] that gets a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Registered,
    Started,
    /// The server that answers is not the agent's.
    ForeignServer,
}

/// The `launchctl print` text of a job, read for its state and its process
/// id. The first lines of these names at one tab belong to the job itself.
pub fn parse_job(text: &str) -> JobInfo {
    let value = |key: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix('\t')?.strip_prefix(key))
            .map(|v| v.trim().to_string())
    };
    JobInfo {
        state: value("state = ").unwrap_or_else(|| "unknown".into()),
        pid: value("pid = ").and_then(|v| v.parse().ok()),
    }
}

/// DGC-FR-ZCND, TRS-FR-NMKC: the process id of the server that answers, or
/// `None` where it does not say. The call starts no server.
pub fn server_pid(runner: &dyn TmuxRunner) -> Option<u32> {
    let args = ["display-message", "-p", "#{pid}"].map(String::from);
    runner.run(&args).ok()?.trim().parse().ok()
}

/// TRS-FR-NMKC: whether the server that answers is not the agent's, while
/// the agent is enabled. A server or a job with no process id is no proof.
fn foreign_server(runner: &dyn TmuxRunner, agent: &dyn ServerAgent) -> bool {
    if agent.available().is_err() || !agent.enabled() {
        return false;
    }
    match (server_pid(runner), agent.job().pid) {
        (Some(server), Some(job)) => server != job,
        (Some(_), None) => true,
        _ => false,
    }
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
        if foreign_server(runner, agent) {
            note(Step::ForeignServer);
        }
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

/// TRS-FR-YRLA: whether a persistent session survives a quit of the
/// application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PersistenceStatus {
    Available,
    NeedsApproval,
    Unavailable,
}

impl PersistenceStatus {
    pub fn code(self) -> &'static str {
        match self {
            PersistenceStatus::Available => "available",
            PersistenceStatus::NeedsApproval => "needs_approval",
            PersistenceStatus::Unavailable => "unavailable",
        }
    }
}

/// TRS-FR-YRLA: the persistence status of this machine. It reads, and never
/// registers or starts the agent.
pub fn persistence_status(source: &dyn super::TmuxSource) -> PersistenceStatus {
    let Ok(tmux) = source.probe() else { return PersistenceStatus::Unavailable };
    let Some(agent) = tmux.agent.as_ref() else { return PersistenceStatus::Available };
    if agent.available().is_err() {
        return PersistenceStatus::Unavailable;
    }
    match agent.status() {
        AgentStatus::Enabled | AgentStatus::NotRegistered => PersistenceStatus::Available,
        AgentStatus::RequiresApproval => PersistenceStatus::NeedsApproval,
        AgentStatus::NotFound => PersistenceStatus::Unavailable,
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
