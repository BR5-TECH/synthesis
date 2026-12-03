use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::*;
use crate::terminals::tmux::agent::JobInfo;
use crate::terminals::tmux::fake::{fake, FakeSource};
use crate::terminals::tmux::{NoTmux, Tmux, TmuxError, TmuxFacts, TmuxSource};

/// A launch agent with a fixed status and job.
struct Agent {
    plist: bool,
    status: AgentStatus,
    job_pid: Option<u32>,
    touched: AtomicBool,
}

impl ServerAgent for Agent {
    fn available(&self) -> Result<(), &'static str> {
        if self.plist {
            Ok(())
        } else {
            Err("no_bundle")
        }
    }
    fn has_plist(&self) -> bool {
        self.plist
    }
    fn service_available(&self) -> bool {
        true
    }
    fn status(&self) -> AgentStatus {
        self.status
    }
    fn register(&self) -> Result<(), &'static str> {
        self.touched.store(true, Ordering::SeqCst);
        Ok(())
    }
    fn start(&self) -> Result<(), &'static str> {
        self.touched.store(true, Ordering::SeqCst);
        Ok(())
    }
    fn job(&self) -> JobInfo {
        JobInfo { state: "running".into(), pid: self.job_pid }
    }
    fn open_settings(&self) -> Result<(), &'static str> {
        Ok(())
    }
}

fn agent(status: AgentStatus, job_pid: Option<u32>) -> Arc<Agent> {
    Arc::new(Agent { plist: true, status, job_pid, touched: AtomicBool::new(false) })
}

/// A fake tmux whose server answers with process id 77 and two sessions, and
/// whose source has `agent`.
fn answering(agent: Option<Arc<Agent>>) -> Context {
    let f = fake();
    f.runner.always("display-message", Ok("77\n".into()));
    f.runner.always("list-sessions", Ok("syn-a\nsyn-b\n".into()));
    let tmux = crate::terminals::tmux::Tmux {
        runner: f.runner.clone(),
        clients: f.clients.clone(),
        agent: agent.clone().map(|a| a as Arc<dyn ServerAgent>),
    };
    Context {
        tmux: Arc::new(FakeSource(Some(Arc::new(tmux)))),
        agent: agent.map(|a| a as Arc<dyn ServerAgent>),
    }
}

fn row<'a>(rows: &'a [DiagnosticItem], label: &str) -> &'a DiagnosticItem {
    rows.iter().find(|r| r.label == label).unwrap_or_else(|| panic!("no row {label}"))
}

// DGC-FR-ZCND: with no usable tmux, the section says so and checks no server.
#[test]
fn no_tmux() {
    let context = Context { tmux: Arc::new(NoTmux), agent: None };
    let rows = rows(&context);
    assert_eq!(row(&rows, "tmux").value, "not_found");
    assert_eq!(row(&rows, "tmux usable").value, "tmux_not_found");
    assert_eq!(row(&rows, "tmux usable").status, Status::Warn);
    assert!(rows.iter().all(|r| r.label != "Server answers"));
    assert_eq!(row(&rows, "Persistence status").value, "unavailable");
}

// DGC-FR-ZCND: the server rows: it answers, its process id, its sessions, and
// the persistence status. With no agent (Linux) there is no agent row.
#[test]
fn the_server_rows() {
    let rows = rows(&answering(None));
    assert_eq!(row(&rows, "Server answers").value, "yes");
    assert_eq!(row(&rows, "Server process id").value, "77");
    assert_eq!(row(&rows, "tmux sessions").value, "2");
    assert_eq!(row(&rows, "Persistence status").value, "available");
    assert_eq!(row(&rows, "Persistence status").status, Status::Ok);
    assert!(rows.iter().all(|r| !r.label.starts_with("Launch agent")));
}

// DGC-FR-ZCND: a server that does not answer gives no process id.
#[test]
fn a_silent_server() {
    let f = fake();
    f.runner.always("show-options", Err(TmuxError::Status));
    let tmux = crate::terminals::tmux::Tmux {
        runner: f.runner.clone(),
        clients: f.clients.clone(),
        agent: None,
    };
    let context = Context { tmux: Arc::new(FakeSource(Some(Arc::new(tmux)))), agent: None };
    let rows = rows(&context);
    assert_eq!(row(&rows, "Server answers").value, "no");
    assert!(rows.iter().all(|r| r.label != "Server process id"));
}

// DGC-FR-MFET, DGC-FR-FYSY, DGC-FR-EUTQ: the agent rows. An enabled agent whose
// job is not the server is a warning; an agent that needs approval is a
// warning; the checks register and start nothing.
#[test]
fn the_agent_rows() {
    let foreign = agent(AgentStatus::Enabled, Some(12));
    let rows = rows(&answering(Some(foreign.clone())));
    assert_eq!(row(&rows, "Launch agent plist in bundle").value, "yes");
    assert_eq!(row(&rows, "Launch agent status").value, "enabled");
    assert_eq!(row(&rows, "Launch agent process id").value, "12");
    assert_eq!(row(&rows, "Server from launch agent").value, "no");
    assert_eq!(row(&rows, "Server from launch agent").status, Status::Warn);
    assert!(!foreign.touched.load(Ordering::SeqCst));

    let own = rows_of(agent(AgentStatus::Enabled, Some(77)));
    assert_eq!(row(&own, "Server from launch agent").value, "yes");
    assert_eq!(row(&own, "Server from launch agent").status, Status::Info);

    let approval = rows_of(agent(AgentStatus::RequiresApproval, None));
    assert_eq!(row(&approval, "Launch agent status").value, "requires_approval");
    assert_eq!(row(&approval, "Launch agent status").status, Status::Warn);
    assert_eq!(row(&approval, "Persistence status").value, "needs_approval");
    assert_eq!(row(&approval, "Launch agent process id").value, "none");

    let no_plist = Arc::new(Agent {
        plist: false,
        status: AgentStatus::NotFound,
        job_pid: None,
        touched: AtomicBool::new(false),
    });
    let missing = rows_of(no_plist);
    assert_eq!(row(&missing, "Launch agent plist in bundle").status, Status::Fail);
}

fn rows_of(agent: Arc<Agent>) -> Vec<DiagnosticItem> {
    rows(&answering(Some(agent)))
}

// DGC-FR-DWQM, DGC-FR-PJXV: the last terminal tmux records show as rows with
// their message and cause, and no other field.
#[test]
fn recent_terminal_records() {
    let sink = crate::logging::Unpublished;
    for n in 0..12 {
        crate::logging::log_warn(
            &sink,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "terminal tmux call failed",
            crate::log_fields! { "cause" => format!("tmux_cause_{n}"), "path" => "/secret/project" },
        );
    }
    crate::logging::log_info(
        &sink,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        "terminal created",
        crate::log_fields! {},
    );
    let records = recent_records();
    assert_eq!(records.len(), RECENT_RECORDS);
    assert!(records.iter().all(|r| r.label == "Log" && r.status == Status::Warn));
    assert!(records.last().unwrap().value.ends_with("terminal tmux call failed tmux_cause_11"));
    assert!(records[0].value.ends_with("tmux_cause_2"));
    assert!(records.iter().all(|r| !r.value.contains("secret")));
}

// DGC-FR-ZCND: the parent process id of this test process is known.
#[cfg(unix)]
#[test]
fn the_parent_of_a_process() {
    // SAFETY: neither call has a precondition.
    let (me, parent) = unsafe { (libc::getpid(), libc::getppid()) };
    assert_eq!(parent_pid(me as u32), Some(parent as u32));
}

/// A source that found a tmux, with the facts the Diagnostics show.
struct Found(Arc<Tmux>);

impl TmuxSource for Found {
    fn probe(&self) -> Result<Arc<Tmux>, &'static str> {
        Ok(self.0.clone())
    }
    fn describe(&self) -> TmuxFacts {
        TmuxFacts {
            path: Some(format!("{}/bin/tmux", std::env::var("HOME").unwrap_or_default())),
            version: Some("tmux 3.5a".into()),
            usable: Ok(()),
        }
    }
}

// DGC-FR-ZCND, DGC-FR-TFLX: a found tmux shows its path under the home folder
// with `~`, and its version.
#[test]
fn a_found_tmux() {
    let f = fake();
    let tmux = Arc::new(Tmux { runner: f.runner.clone(), clients: f.clients.clone(), agent: None });
    let rows = rows(&Context { tmux: Arc::new(Found(tmux)), agent: None });
    if std::env::var("HOME").is_ok_and(|h| h.len() > 1) {
        assert_eq!(row(&rows, "tmux").value, "~/bin/tmux");
    }
    assert_eq!(row(&rows, "tmux").status, Status::Ok);
    assert_eq!(row(&rows, "tmux version").value, "tmux 3.5a");
    assert_eq!(row(&rows, "tmux usable").value, "yes");
}

/// An agent whose launchd text names a project path.
struct Hostile;

impl ServerAgent for Hostile {
    fn available(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn has_plist(&self) -> bool {
        true
    }
    fn service_available(&self) -> bool {
        true
    }
    fn status(&self) -> AgentStatus {
        AgentStatus::Enabled
    }
    fn register(&self) -> Result<(), &'static str> {
        panic!("a check registers nothing");
    }
    fn start(&self) -> Result<(), &'static str> {
        panic!("a check starts nothing");
    }
    fn job(&self) -> JobInfo {
        JobInfo { state: "/Users/someone/acme-secret".into(), pid: Some(5) }
    }
    fn open_settings(&self) -> Result<(), &'static str> {
        panic!("a check opens nothing");
    }
}

// DGC-FR-PJXV, DGC-FR-MFET, DGC-FR-DWQM, DGC-FR-EUTQ: text from outside that
// names a project never reaches a value: a job state is a known word, a
// server pid that is not a number is `unknown`, and a cause that is not a code
// is `redacted`. The checks send only calls that start no server.
#[test]
fn outside_text_never_reaches_a_value() {
    crate::logging::log_warn(
        &crate::logging::Unpublished,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        "terminal tmux call failed",
        crate::log_fields! { "cause" => "/Users/someone/acme-secret" },
    );
    let f = fake();
    f.runner.always("display-message", Ok("/Users/someone/acme-secret\n".into()));
    f.runner.always("list-sessions", Ok("syn-acme-secret\n".into()));
    let tmux = Arc::new(Tmux { runner: f.runner.clone(), clients: f.clients.clone(), agent: None });
    let context = Context {
        tmux: Arc::new(FakeSource(Some(tmux))),
        agent: Some(Arc::new(Hostile) as Arc<dyn ServerAgent>),
    };
    let rows = rows(&context);
    for row in &rows {
        assert!(!row.value.contains("acme"), "{}: {}", row.label, row.value);
    }
    assert_eq!(row(&rows, "Launch agent job").value, "unknown");
    assert_eq!(row(&rows, "Server process id").value, "unknown");
    assert!(rows
        .iter()
        .any(|r| r.label == "Log" && r.value.ends_with("terminal tmux call failed redacted")));
    let sent: Vec<String> = f.runner.calls().iter().map(|c| c[0].clone()).collect();
    for command in &sent {
        assert!(
            ["show-options", "display-message", "list-sessions"].contains(&command.as_str()),
            "{command}"
        );
    }
}

// DGC-FR-DWQM: a log row starts with the time of its record.
#[test]
fn a_log_row_starts_with_its_time() {
    crate::logging::log_warn(
        &crate::logging::Unpublished,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        "terminal not persistent",
        crate::log_fields! { "cause" => "tmux_not_found" },
    );
    let last = recent_records().pop().unwrap();
    let (time, rest) = last.value.split_once(' ').unwrap();
    let parts: Vec<&str> = time.split(':').collect();
    assert_eq!(parts.len(), 3, "{time}");
    assert!(parts.iter().all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_digit())));
    assert_eq!(rest, "terminal not persistent tmux_not_found");
}
