//! The ends of persistent sessions that keep or drop them, and the server of
//! the launch agent (TRS-FR-CKIC, TRS-FR-HKHF, TRS-FR-HJZR, TRS-FR-GGBW,
//! TRS-FR-QTXR, TRS-FR-BPWZ, TRS-FR-GOZX).

use super::*;
use crate::terminals::tmux::agent::ServerAgent;

/// Ends the client `index` of the fake once it exists.
fn end_client(fx: &Fixture, index: usize) {
    wait_until("the client", || fx.f.clients.count() > index);
    fx.f.clients.all()[index].end();
}

// TRS-FR-CKIC, TRS-FR-DVBF: three clients that end in ten seconds while the
// pane lives make the session exited with a lost client. It stays listed, its
// tmux session stays, and a later close removes it.
#[test]
fn clients_that_end_again_keep_the_session_as_lost() {
    let fx = fixture();
    fx.f.runner.always("has-session", Ok("0\t\n".into()));
    let handle = fx.app.handle().clone();
    context::run_in("p", || {
        let session = started(&fx, "t1");
        let before = warnings("terminal tmux call failed");
        for index in 0..3 {
            end_client(&fx, index);
        }
        wait_until("the session ends", || session.state() == TerminalState::Exited);
        assert_eq!(session.summary().end_reason, Some(EndReason::ClientLost));
        assert!(registry(&handle).contains("t1"));
        assert!(fx.f.runner.calls_of("kill-session").is_empty());
        assert_eq!(warnings("terminal tmux call failed"), before + 1);
        close(&handle, "t1").unwrap();
        wait_until("the kill", || fx.f.runner.calls_of("kill-session").len() == 1);
    });
}

// TRS-FR-HKHF: a failed check of the pane at the first size of a restored
// session keeps it as a lost client, and its tmux session stays.
#[test]
fn a_failed_pane_check_at_the_first_size_is_a_lost_client() {
    let fx = fixture();
    let handle = fx.app.handle().clone();
    context::run_in("p", || {
        let session = restored_live(&fx);
        let before = warnings("terminal tmux call failed");
        fx.f.runner.reply("has-session", Err(TmuxError::Timeout));
        resize(&handle, "t1", 80, 24).unwrap();
        wait_until("the session ends", || session.state() == TerminalState::Exited);
        assert_eq!(warnings("terminal tmux call failed"), before + 1);
        assert_eq!(session.summary().end_reason, Some(EndReason::ClientLost));
        assert!(registry(&handle).contains("t1"));
        assert!(fx.f.runner.calls_of("kill-session").is_empty());
        assert_eq!(fx.f.clients.count(), 0);
    });
}

// TRS-FR-HKHF: a first client of a restored session that fails to attach
// keeps the session as a lost client.
#[test]
fn a_failed_attach_at_the_first_size_is_a_lost_client() {
    let fx = fixture();
    let handle = fx.app.handle().clone();
    context::run_in("p", || {
        let session = restored_live(&fx);
        fx.f.runner.reply("has-session", Ok("0\t\n".into()));
        fx.f.clients.fail.store(true, Ordering::SeqCst);
        resize(&handle, "t1", 80, 24).unwrap();
        wait_until("the session ends", || session.state() == TerminalState::Exited);
        let attach_failed = records("terminal tmux call failed").into_iter().any(|r| {
            r.fields.get("terminal_id").and_then(|v| v.as_str()) == Some("t1")
                && r.fields.get("cause").and_then(|v| v.as_str()) == Some("tmux_attach_failed")
        });
        assert!(attach_failed);
        assert_eq!(session.summary().end_reason, Some(EndReason::ClientLost));
        assert!(registry(&handle).contains("t1"));
        assert!(fx.f.runner.calls_of("kill-session").is_empty());
    });
}

// TRS-FR-KBOS, TRS-FR-HJZR, TRS-FR-DVBF: a tmux session that went with no
// exit status before the first client removes the session, with one announce.
#[test]
fn a_session_gone_before_the_first_size_is_removed() {
    let fx = fixture();
    let handle = fx.app.handle().clone();
    context::run_in("p", || {
        restored_live(&fx);
        let before = fx.announces.load(Ordering::SeqCst);
        fx.f.runner.reply("has-session", Err(TmuxError::Status));
        resize(&handle, "t1", 80, 24).unwrap();
        wait_until("the removal", || !registry(&handle).contains("t1"));
        wait_until("the announce", || fx.announces.load(Ordering::SeqCst) == before + 1);
        assert_eq!(fx.f.clients.count(), 0);
        assert!(fx.f.runner.calls_of("kill-session").is_empty());
    });
}

// TRS-FR-HJZR, TRS-FR-TFAN: a dead pane with no exit status is dropped too,
// also after the live sessions past the limit, which stay unlisted.
#[test]
fn a_dead_pane_past_the_limit_is_dropped() {
    let fx = fixture();
    let mut listing: Vec<String> = (0..MAX_SESSIONS + 1)
        .map(|i| {
            let id = format!("t{i:02}");
            let meta = record(&id, "Host shell", &format!("2026-11-22T10:00:{i:02}Z"), false);
            line(KEY, &id, &meta, "0\t")
        })
        .collect();
    let late = record("t99", "Host shell", "2026-11-22T10:59:00Z", false);
    listing.push(line(KEY, "t99", &late, "1\t"));
    fx.f.runner.reply("list-sessions", Ok(listing.join("\n")));
    let handle = fx.app.handle().clone();
    context::run_in("p", || {
        assert_eq!(restore(&fx, Some(&[fact("/repo")])), MAX_SESSIONS);
        assert!(!registry(&handle).contains("t99"));
        assert!(!registry(&handle).contains(&format!("t{MAX_SESSIONS:02}")));
        assert_eq!(
            fx.f.runner.calls_of("kill-session"),
            vec![commands::kill(&session_name(KEY, "t99"))]
        );
    });
    let read = records("terminal restore read").pop().unwrap();
    assert_eq!(read.fields.get("finished").and_then(|v| v.as_u64()), Some(1));
    assert_eq!(read.fields.get("past_limit").and_then(|v| v.as_u64()), Some(1));
}

// TRS-FR-HJZR, TRS-FR-LXIE: a dead pane whose kill fails is still not added,
// and the failure is a WARN record.
#[test]
fn a_dead_pane_whose_kill_fails_is_not_added() {
    let fx = fixture();
    let meta = record("t1", "Host shell 1", "2026", false);
    fx.f.runner.reply("list-sessions", Ok(line(KEY, "t1", &meta, "1\t3")));
    fx.f.runner.reply("kill-session", Err(TmuxError::Timeout));
    let handle = fx.app.handle().clone();
    context::run_in("p", || {
        let before = warnings("terminal tmux call failed");
        assert_eq!(restore(&fx, Some(&[fact("/repo")])), 0);
        assert!(registry(&handle).is_empty());
        assert_eq!(warnings("terminal tmux call failed"), before + 1);
    });
    assert!(records("terminal finished while closed").iter().any(|r| r
        .fields
        .get("terminal_id")
        .and_then(|v| v.as_str())
        == Some("t1")));
    assert_eq!(fx.announces.load(Ordering::SeqCst), 0);
}

// TRS-FR-QCOP: a dead pane of a gone target comes back as target gone.
#[test]
fn a_dead_pane_of_a_gone_target_is_target_gone() {
    let fx = fixture();
    let meta = record("t1", "Host shell 1", "2026", false);
    fx.f.runner.reply("list-sessions", Ok(line(KEY, "t1", &meta, "1\t3")));
    let handle = fx.app.handle().clone();
    context::run_in("p", || {
        assert_eq!(restore(&fx, Some(&[fact("/other")])), 1);
        assert_eq!(registry(&handle).get("t1").unwrap().state(), TerminalState::TargetGone);
    });
}

/// A launch agent whose availability and registration a test sets.
struct Agent {
    available: Result<(), &'static str>,
    enabled: std::sync::atomic::AtomicBool,
    job_pid: Option<u32>,
}

impl ServerAgent for Agent {
    fn available(&self) -> Result<(), &'static str> {
        self.available
    }
    fn has_plist(&self) -> bool {
        self.available.is_ok()
    }
    fn service_available(&self) -> bool {
        self.available.is_ok()
    }
    fn status(&self) -> crate::terminals::tmux::agent::AgentStatus {
        use crate::terminals::tmux::agent::AgentStatus;
        if self.enabled.load(Ordering::SeqCst) {
            AgentStatus::Enabled
        } else {
            AgentStatus::NotRegistered
        }
    }
    fn register(&self) -> Result<(), &'static str> {
        self.enabled.store(true, Ordering::SeqCst);
        Ok(())
    }
    fn start(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn job(&self) -> crate::terminals::tmux::agent::JobInfo {
        crate::terminals::tmux::agent::JobInfo { state: "running".into(), pid: self.job_pid }
    }
    fn open_settings(&self) -> Result<(), &'static str> {
        Ok(())
    }
}

/// The fake tmux of `fx` with `agent` as its launch agent.
fn with_agent(fx: &Fixture, available: Result<(), &'static str>) -> Arc<Tmux> {
    let agent =
        Agent { available, enabled: std::sync::atomic::AtomicBool::new(false), job_pid: None };
    Arc::new(Tmux {
        runner: fx.f.runner.clone(),
        clients: fx.f.clients.clone(),
        agent: Some(Arc::new(agent)),
    })
}

/// Starts a persistent Host shell `id` with `tmux`, and gives the create list.
fn create_list(fx: &Fixture, id: &str, tmux: Arc<Tmux>) -> Vec<String> {
    let handle = fx.app.handle();
    let session = registry(handle)
        .add(
            id.into(),
            "2026-11-22T10:00:00Z".into(),
            NewSession {
                target: worktree("/repo"),
                target_name: "repo".into(),
                branch: None,
                kind: TerminalKind::HostShell,
                vendor: None,
                runs_in: RunsIn::Host,
                busy_run_id: None,
                initial_state: TerminalState::Running,
            },
        )
        .unwrap();
    start(handle, &session, tmux, KEY, &command()).unwrap();
    fx.f.runner.calls().into_iter().find(|c| c.contains(&"new-session".to_string())).unwrap()
}

fn has(list: &[String], words: &[&str]) -> bool {
    list.windows(words.len()).any(|w| w.iter().zip(words).all(|(a, b)| a == b))
}

// TRS-FR-GGBW, TRS-FR-BPWZ: where the server answers, the create starts no
// server and turns exit-empty on after the new session.
#[test]
fn a_server_of_the_agent_ends_with_its_last_session() {
    let fx = fixture();
    context::run_in("p", || {
        let list = create_list(&fx, "t1", with_agent(&fx, Ok(())));
        assert!(!list.contains(&"start-server".to_string()));
        assert!(list.ends_with(&commands::join(vec![vec![
            "set-option".into(),
            "-s".into(),
            "exit-empty".into(),
            "on".into(),
        ]])));
        assert_eq!(fx.f.runner.calls_of("show-options").len(), 1);
    });
}

// TRS-FR-QTXR: an agent that cannot serve gives a WARN record with its cause,
// and the create starts the server.
#[test]
fn an_agent_that_cannot_serve_falls_back_to_the_create() {
    let fx = fixture();
    fx.f.runner.always("show-options", Err(TmuxError::Status));
    context::run_in("p", || {
        let before = warnings("terminal tmux server not in launch agent");
        let list = create_list(&fx, "t1", with_agent(&fx, Err("no_bundle")));
        assert_eq!(list.first().map(String::as_str), Some("start-server"));
        assert!(!has(&list, &["exit-empty", "on"]));
        assert_eq!(warnings("terminal tmux server not in launch agent"), before + 1);
    });
    let warned = records("terminal tmux server not in launch agent").pop().unwrap();
    assert_eq!(warned.fields.get("cause").and_then(|v| v.as_str()), Some("no_bundle"));
}

// TRS-FR-GOZX: a registration and a start of the agent each emit an INFO
// record of the backend domain.
#[test]
fn a_registration_and_a_start_are_recorded() {
    let fx = fixture();
    fx.f.runner.reply("show-options", Err(TmuxError::Status));
    context::run_in("p", || {
        let list = create_list(&fx, "t7", with_agent(&fx, Ok(())));
        assert!(!list.contains(&"start-server".to_string()));
    });
    for message in ["terminal tmux agent registered", "terminal tmux agent started"] {
        let found: Vec<_> = records(message)
            .into_iter()
            .filter(|r| r.fields.get("terminal_id").and_then(|v| v.as_str()) == Some("t7"))
            .collect();
        assert_eq!(found.len(), 1, "{message}");
        assert_eq!(found[0].level, crate::logging::LogLevel::Info);
        assert_eq!(found[0].domains, vec![crate::logging::Domain::Backend]);
    }
}

// TRS-FR-QTXR: a platform with no launch agent, as Linux, starts the server
// with the create and never checks for a server.
#[test]
fn no_agent_means_no_server_check() {
    let fx = fixture();
    context::run_in("p", || {
        let list = create_list(&fx, "t1", fx.f.tmux.clone());
        assert_eq!(list.first().map(String::as_str), Some("start-server"));
        assert!(fx.f.runner.calls_of("show-options").is_empty());
    });
}

// TRS-FR-NMKC: a server that answers and is not the agent's, while the agent
// is enabled, gives a WARN with the cause `foreign_server`, and the create
// still uses that server.
#[test]
fn a_foreign_server_is_warned_and_used() {
    let fx = fixture();
    fx.f.runner.always("display-message", Ok("77\n".into()));
    let agent = Agent {
        available: Ok(()),
        enabled: std::sync::atomic::AtomicBool::new(true),
        job_pid: Some(12),
    };
    let tmux = Arc::new(Tmux {
        runner: fx.f.runner.clone(),
        clients: fx.f.clients.clone(),
        agent: Some(Arc::new(agent)),
    });
    context::run_in("p", || {
        let list = create_list(&fx, "t9", tmux);
        assert!(!list.contains(&"start-server".to_string()));
    });
    let warned = records("terminal tmux server not in launch agent")
        .into_iter()
        .filter(|r| r.fields.get("terminal_id").and_then(|v| v.as_str()) == Some("t9"))
        .collect::<Vec<_>>();
    assert_eq!(warned.len(), 1);
    assert_eq!(warned[0].level, crate::logging::LogLevel::Warn);
    assert_eq!(warned[0].fields.get("cause").and_then(|v| v.as_str()), Some("foreign_server"));
}
