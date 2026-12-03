use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use super::*;
use crate::terminals::tmux::fake::FakeRunner;
use crate::terminals::tmux::TmuxError;

/// A launch agent whose answers a test sets.
struct FakeAgent {
    available: Result<(), &'static str>,
    enabled: AtomicBool,
    /// The status that a registration leaves.
    enabled_after_register: bool,
    register: Result<(), &'static str>,
    start: Result<(), &'static str>,
    registers: AtomicUsize,
    starts: AtomicUsize,
    /// The status while the agent is not enabled.
    status_off: AgentStatus,
    job_pid: Option<u32>,
}

impl FakeAgent {
    fn new() -> Self {
        Self {
            available: Ok(()),
            enabled: AtomicBool::new(false),
            enabled_after_register: true,
            register: Ok(()),
            start: Ok(()),
            registers: AtomicUsize::new(0),
            starts: AtomicUsize::new(0),
            status_off: AgentStatus::NotRegistered,
            job_pid: None,
        }
    }
}

impl ServerAgent for FakeAgent {
    fn available(&self) -> Result<(), &'static str> {
        self.available
    }
    fn has_plist(&self) -> bool {
        self.available.is_ok()
    }
    fn service_available(&self) -> bool {
        self.available.is_ok()
    }
    fn status(&self) -> AgentStatus {
        if self.enabled.load(Ordering::SeqCst) {
            AgentStatus::Enabled
        } else {
            self.status_off
        }
    }
    fn job(&self) -> JobInfo {
        let state = if self.job_pid.is_some() { "running" } else { "not running" };
        JobInfo { state: state.into(), pid: self.job_pid }
    }
    fn open_settings(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn register(&self) -> Result<(), &'static str> {
        self.registers.fetch_add(1, Ordering::SeqCst);
        self.register?;
        self.enabled.store(self.enabled_after_register, Ordering::SeqCst);
        Ok(())
    }
    fn start(&self) -> Result<(), &'static str> {
        self.starts.fetch_add(1, Ordering::SeqCst);
        self.start
    }
}

/// A runner whose server does not answer `times` probes, and then answers.
fn silent_for(times: usize) -> FakeRunner {
    let runner = FakeRunner::default();
    for _ in 0..times {
        runner.reply("show-options", Err(TmuxError::Status));
    }
    runner
}

/// A runner whose server never answers.
fn silent() -> FakeRunner {
    let runner = FakeRunner::default();
    runner.always("show-options", Err(TmuxError::Status));
    runner
}

fn run(runner: &FakeRunner, agent: &FakeAgent) -> (Result<ServerStart, &'static str>, Vec<Step>) {
    let steps = Mutex::new(Vec::new());
    let result = ensure(runner, agent, Duration::ZERO, &|step| steps.lock().unwrap().push(step));
    (result, steps.into_inner().unwrap())
}

// TRS-FR-GGBW: a server that answers serves the create; the agent is not
// touched and the probe starts no server.
#[test]
fn a_server_that_answers_needs_no_agent() {
    let runner = FakeRunner::default();
    let agent = FakeAgent::new();
    let (result, steps) = run(&runner, &agent);
    assert_eq!(result, Ok(ServerStart::Agent));
    assert!(steps.is_empty());
    assert_eq!(agent.registers.load(Ordering::SeqCst), 0);
    assert_eq!(agent.starts.load(Ordering::SeqCst), 0);
    assert_eq!(runner.calls(), vec![server_probe()]);
    assert!(!server_probe().iter().any(|a| a == "start-server" || a == "new-session"));
}

// TRS-FR-GGBW, TRS-FR-GOZX: a server that does not answer makes the module
// register the agent, start it, and wait for the answer. Each step is noted.
#[test]
fn a_silent_server_is_registered_started_and_awaited() {
    let runner = silent_for(2);
    let agent = FakeAgent::new();
    let steps = Mutex::new(Vec::new());
    // A long limit: the test checks the steps, not the limit.
    let limit = Duration::from_secs(600);
    let result = ensure(&runner, &agent, limit, &|s| steps.lock().unwrap().push(s));
    assert_eq!(result, Ok(ServerStart::Agent));
    assert_eq!(steps.into_inner().unwrap(), vec![Step::Registered, Step::Started]);
    assert_eq!(agent.registers.load(Ordering::SeqCst), 1);
    assert_eq!(agent.starts.load(Ordering::SeqCst), 1);
    assert_eq!(runner.calls_of("show-options").len(), 3);
}

// TRS-FR-GGBW: an agent that is enabled already is started, not registered.
#[test]
fn an_enabled_agent_is_only_started() {
    let runner = silent_for(1);
    let agent = FakeAgent::new();
    agent.enabled.store(true, Ordering::SeqCst);
    let (result, steps) = run(&runner, &agent);
    assert_eq!(result, Ok(ServerStart::Agent));
    assert_eq!(steps, vec![Step::Started]);
    assert_eq!(agent.registers.load(Ordering::SeqCst), 0);
}

// TRS-FR-QTXR: each cause why the agent cannot serve comes back, and the
// steps after it do not run.
#[test]
fn each_cause_of_a_fallback_is_named() {
    let mut no_bundle = FakeAgent::new();
    no_bundle.available = Err("no_bundle");
    let (result, steps) = run(&silent(), &no_bundle);
    assert_eq!(result, Err("no_bundle"));
    assert!(steps.is_empty());
    assert_eq!(no_bundle.registers.load(Ordering::SeqCst), 0);

    let mut too_old = FakeAgent::new();
    too_old.available = Err("macos_too_old");
    assert_eq!(run(&silent(), &too_old).0, Err("macos_too_old"));

    let mut refused = FakeAgent::new();
    refused.register = Err("agent_register_refused");
    let (result, steps) = run(&silent(), &refused);
    assert_eq!(result, Err("agent_register_refused"));
    assert!(steps.is_empty());
    assert_eq!(refused.starts.load(Ordering::SeqCst), 0);

    let mut turned_off = FakeAgent::new();
    turned_off.enabled_after_register = false;
    let (result, steps) = run(&silent(), &turned_off);
    assert_eq!(result, Err("agent_not_enabled"));
    assert_eq!(steps, vec![Step::Registered]);
    assert_eq!(turned_off.starts.load(Ordering::SeqCst), 0);

    let mut no_start = FakeAgent::new();
    no_start.start = Err("agent_start_failed");
    let (result, steps) = run(&silent(), &no_start);
    assert_eq!(result, Err("agent_start_failed"));
    assert_eq!(steps, vec![Step::Registered]);
}

// TRS-FR-GGBW, TRS-FR-QTXR: a started server that never answers is a
// fallback once the wait ends. The limit is zero, so the test waits for no
// time: the module checks once after the start and gives up.
#[test]
fn a_started_server_that_never_answers_is_a_fallback() {
    let runner = silent();
    let agent = FakeAgent::new();
    let (result, steps) = run(&runner, &agent);
    assert_eq!(result, Err("agent_no_answer"));
    assert_eq!(steps, vec![Step::Registered, Step::Started]);
    assert_eq!(runner.calls_of("show-options").len(), 2);
}

fn args(words: &[&str]) -> impl Iterator<Item = std::ffi::OsString> {
    words.iter().map(std::ffi::OsString::from).collect::<Vec<_>>().into_iter()
}

// TRS-FR-EPDW: only `--tmux-server` as the first argument starts the server
// mode; any other start is the application.
#[test]
fn only_the_server_argument_starts_the_server_mode() {
    let host = ServerHost { usable_tmux: &|| panic!("not read"), answers: &|_| panic!("not read") };
    assert!(server_mode(args(&["synthesis"]), &host).is_none());
    assert!(server_mode(args(&["synthesis", "--other"]), &host).is_none());
    assert!(server_mode(args(&["synthesis", "x", SERVER_ARG]), &host).is_none());
}

// TRS-FR-EPDW: the server mode becomes the server, exits with 0 where a
// server answers already, and exits with a failure where no tmux is usable.
#[test]
fn the_server_mode_starts_one_server() {
    let none = ServerHost { usable_tmux: &|| None, answers: &|_| false };
    assert!(matches!(
        server_mode(args(&["synthesis", SERVER_ARG]), &none),
        Some(ServerMode::Exit(EXIT_NO_TMUX))
    ));
    let running = ServerHost { usable_tmux: &|| Some("/t/tmux".into()), answers: &|_| true };
    assert!(matches!(
        server_mode(args(&["synthesis", SERVER_ARG]), &running),
        Some(ServerMode::Exit(0))
    ));
    let free = ServerHost { usable_tmux: &|| Some("/t/tmux".into()), answers: &|_| false };
    let Some(ServerMode::Exec(command)) = server_mode(args(&["synthesis", SERVER_ARG]), &free)
    else {
        panic!("the server mode execs tmux");
    };
    assert_eq!(command.get_program(), "/t/tmux");
    let given: Vec<String> = command.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(given, server_args());
    let removed: Vec<_> =
        command.get_envs().filter(|(_, v)| v.is_none()).map(|(k, _)| k.to_owned()).collect();
    assert!(removed.contains(&"TMUX".into()) && removed.contains(&"TMUX_PANE".into()));
}

// TRS-FR-GGBW: the wait covers a login shell and a version check of the
// agent's program.
#[test]
fn the_wait_for_the_agent_is_fifteen_seconds() {
    assert_eq!(ANSWER_LIMIT, Duration::from_secs(15));
}

// TRS-FR-EPDW, TRS-FR-ZOZO: the server of the agent runs on the
// application's socket, with no configuration file, in the foreground.
#[test]
fn the_server_runs_on_the_application_socket_in_the_foreground() {
    let args = server_args();
    assert_eq!(args, vec!["-u", "-L", "synthesis", "-f", "/dev/null", "-D"]);
}

// TRS-FR-GJTU, TRS-FR-EPDW: the plist that the bundle ships names the label,
// the argument of the server, and no start at load or after an end.
#[test]
fn the_bundled_plist_matches_the_agent() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("macos").join(PLIST_NAME);
    let fs = crate::fs::FsAccess::builder().read_only_file(&path).build().unwrap();
    let text = fs.read_text(&path).unwrap();
    let squeezed: String = text.split_whitespace().collect();
    assert!(squeezed.contains(&format!("<key>Label</key><string>{LABEL}</string>")), "{text}");
    assert!(squeezed.contains(&format!("<string>{SERVER_ARG}</string>")));
    assert!(squeezed.contains("<key>BundleProgram</key><string>Contents/MacOS/synthesis</string>"));
    assert!(squeezed.contains("<key>RunAtLoad</key><false/>"));
    assert!(squeezed.contains("<key>KeepAlive</key><false/>"));
    let conf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
    let fs = crate::fs::FsAccess::builder().read_only_file(&conf).build().unwrap();
    let conf = fs.read_text(&conf).unwrap();
    assert!(
        conf.contains(&format!("\"Library/LaunchAgents/{PLIST_NAME}\": \"macos/{PLIST_NAME}\""))
    );
}

// TRS-FR-NMKC, DGC-FR-MFET: the state and the process id of the job are the
// first lines at one tab; deeper lines belong to other parts of the job.
#[test]
fn the_job_text_gives_its_state_and_pid() {
    let text = "gui/501/x = {\n\tactive count = 1\n\tstate = running\n\tpid = 4242\n\tresource coalition = {\n\t\tstate = active\n\t}\n}\n";
    assert_eq!(parse_job(text), JobInfo { state: "running".into(), pid: Some(4242) });
    let idle = "gui/501/x = {\n\tstate = not running\n\t\tpid = 9\n}\n";
    assert_eq!(parse_job(idle), JobInfo { state: "not running".into(), pid: None });
}

/// A runner whose server answers with the process id `pid`.
fn server_with_pid(pid: u32) -> FakeRunner {
    let runner = FakeRunner::default();
    runner.always("display-message", Ok(format!("{pid}\n")));
    runner
}

// TRS-FR-NMKC: a server that answers and is not the agent's job, while the
// agent is enabled, is noted; the create still uses it.
#[test]
fn a_foreign_server_is_noted_and_used() {
    let mut agent = FakeAgent::new();
    agent.enabled.store(true, Ordering::SeqCst);
    agent.job_pid = Some(456);
    let (result, steps) = run(&server_with_pid(123), &agent);
    assert_eq!(result, Ok(ServerStart::Agent));
    assert_eq!(steps, vec![Step::ForeignServer]);
    assert_eq!(agent.starts.load(Ordering::SeqCst), 0);

    agent.job_pid = Some(123);
    assert!(run(&server_with_pid(123), &agent).1.is_empty(), "the agent's own server");

    let mut off = FakeAgent::new();
    off.job_pid = Some(456);
    assert!(run(&server_with_pid(123), &off).1.is_empty(), "no check while not enabled");

    let no_job = FakeAgent::new();
    no_job.enabled.store(true, Ordering::SeqCst);
    assert_eq!(
        run(&server_with_pid(123), &no_job).1,
        vec![Step::ForeignServer],
        "a job with no pid"
    );

    let mut no_bundle = FakeAgent::new();
    no_bundle.enabled.store(true, Ordering::SeqCst);
    no_bundle.available = Err("no_bundle");
    no_bundle.job_pid = Some(456);
    assert!(run(&server_with_pid(123), &no_bundle).1.is_empty(), "no agent to compare with");

    let silent_pid = FakeAgent::new();
    silent_pid.enabled.store(true, Ordering::SeqCst);
    assert!(run(&FakeRunner::default(), &silent_pid).1.is_empty(), "a server that gives no pid");
}

/// [`source_with`] with an agent that the test keeps.
fn source_with_arc(
    agent: Option<std::sync::Arc<FakeAgent>>,
    usable: bool,
) -> crate::terminals::tmux::fake::FakeSource {
    let f = crate::terminals::tmux::fake::fake();
    let tmux = crate::terminals::tmux::Tmux {
        runner: f.runner.clone(),
        clients: f.clients.clone(),
        agent: agent.map(|a| a as std::sync::Arc<dyn ServerAgent>),
    };
    crate::terminals::tmux::fake::FakeSource(usable.then(|| std::sync::Arc::new(tmux)))
}

/// A source whose tmux has `agent`, or no tmux.
fn source_with(agent: Option<FakeAgent>, usable: bool) -> crate::terminals::tmux::fake::FakeSource {
    let f = crate::terminals::tmux::fake::fake();
    let tmux = crate::terminals::tmux::Tmux {
        runner: f.runner.clone(),
        clients: f.clients.clone(),
        agent: agent.map(|a| std::sync::Arc::new(a) as std::sync::Arc<dyn ServerAgent>),
    };
    crate::terminals::tmux::fake::FakeSource(usable.then(|| std::sync::Arc::new(tmux)))
}

// TRS-FR-YRLA: the persistence status for each agent status, with no tmux,
// with no agent (Linux), and with an agent that cannot serve. The read
// registers and starts nothing.
#[test]
fn the_persistence_status() {
    use PersistenceStatus::*;
    assert_eq!(persistence_status(&source_with(None, false)), Unavailable);
    assert_eq!(persistence_status(&source_with(None, true)), Available);
    let cases = [
        (AgentStatus::NotRegistered, Available),
        (AgentStatus::RequiresApproval, NeedsApproval),
        (AgentStatus::NotFound, Unavailable),
    ];
    for (status, expected) in cases {
        let mut agent = FakeAgent::new();
        agent.status_off = status;
        let agent = std::sync::Arc::new(agent);
        assert_eq!(
            persistence_status(&source_with_arc(Some(agent.clone()), true)),
            expected,
            "{status:?}"
        );
        assert_eq!(agent.registers.load(Ordering::SeqCst), 0, "the read registers nothing");
        assert_eq!(agent.starts.load(Ordering::SeqCst), 0, "the read starts nothing");
    }
    let enabled = FakeAgent::new();
    enabled.enabled.store(true, Ordering::SeqCst);
    assert_eq!(persistence_status(&source_with(Some(enabled), true)), Available);
    let mut no_bundle = FakeAgent::new();
    no_bundle.available = Err("no_bundle");
    no_bundle.status_off = AgentStatus::RequiresApproval;
    assert_eq!(persistence_status(&source_with(Some(no_bundle), true)), Unavailable);
    assert_eq!(Available.code(), "available");
    assert_eq!(NeedsApproval.code(), "needs_approval");
    assert_eq!(serde_json::to_string(&NeedsApproval).unwrap(), "\"needs_approval\"");
}

// DGC-FR-MFET: the numbers of `SMAppServiceStatus` and their codes.
#[cfg(target_os = "macos")]
#[test]
fn the_smappservice_status_numbers() {
    use crate::terminals::tmux::agent_macos::status_of;
    assert_eq!(status_of(Some(0)), AgentStatus::NotRegistered);
    assert_eq!(status_of(Some(1)), AgentStatus::Enabled);
    assert_eq!(status_of(Some(2)), AgentStatus::RequiresApproval);
    assert_eq!(status_of(Some(3)), AgentStatus::NotFound);
    assert_eq!(status_of(None), AgentStatus::NotFound);
    assert_eq!(AgentStatus::RequiresApproval.code(), "requires_approval");
}
