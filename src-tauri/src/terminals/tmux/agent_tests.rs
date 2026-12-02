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
        }
    }
}

impl ServerAgent for FakeAgent {
    fn available(&self) -> Result<(), &'static str> {
        self.available
    }
    fn enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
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
