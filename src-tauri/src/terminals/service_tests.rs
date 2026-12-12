use super::*;
use crate::terminals::process::ProcessControl;
use crate::terminals::session::ProcessEnd;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{Listener, Manager};

use crate::project_scope::{context, ProjectScopes};

#[derive(Default)]
struct Control {
    terminated: AtomicUsize,
}

impl ProcessControl for Control {
    fn write(&self, _data: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
    fn resize(&self, _cols: u16, _rows: u16) -> std::io::Result<()> {
        Ok(())
    }
    fn terminate(&self) {
        self.terminated.fetch_add(1, Ordering::SeqCst);
    }
}

struct Fixture {
    app: tauri::App<tauri::test::MockRuntime>,
    announces: Arc<AtomicUsize>,
}

fn fixture() -> Fixture {
    let app = tauri::test::mock_app();
    app.manage(ProjectScopes::default());
    let announces = Arc::new(AtomicUsize::new(0));
    let counter = announces.clone();
    app.listen_any(TERMINALS_CHANGED, move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    Fixture { app, announces }
}

fn worktree(path: &str) -> TargetRef {
    TargetRef::Worktree { path: path.into() }
}

/// Adds a session of `target` to the project's registry, running on a fake control.
fn add(
    handle: &AppHandle<tauri::test::MockRuntime>,
    id: &str,
    target: TargetRef,
    pinned: bool,
) -> Arc<Control> {
    let session = registry(handle)
        .add(
            id.into(),
            String::new(),
            NewSession {
                target,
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
    let control = Arc::new(Control::default());
    assert!(session.started(control.clone(), None));
    session.push_output(b"history");
    session.set_pinned(pinned);
    control
}

// TRS-FR-CXSV, TRS-FR-EHXS: a close terminates the process once, removes the
// session and its history, and announces once; the id is then unknown.
#[test]
fn close_ends_and_removes_the_session() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        let control = add(&handle, "a", worktree("/r"), true);
        close(&handle, "a").unwrap();
        assert_eq!(control.terminated.load(Ordering::SeqCst), 1);
        assert!(registry(&handle).all().is_empty());
        assert_eq!(close(&handle, "a").unwrap_err().code, "unknown_terminal");
    });
    assert_eq!(f.announces.load(Ordering::SeqCst), 1);
}

// TRS-FR-BTMT, TRS-FR-EHXS: a rename trims the label, changes nothing else,
// and announces once; a bad label or an unknown id changes nothing.
#[test]
fn a_rename_sets_the_trimmed_label() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        add(&handle, "a", worktree("/r"), true);
        let before = registry(&handle).get("a").unwrap().summary();
        let summary = set_label(&handle, "a", "  my shell ").unwrap();
        assert_eq!(summary.label, "my shell");
        assert_eq!(TerminalSummary { label: before.label.clone(), ..summary.clone() }, before);
        assert_eq!(set_label(&handle, "a", "   ").unwrap_err().code, "invalid_label");
        assert_eq!(set_label(&handle, "a", &"x".repeat(65)).unwrap_err().code, "invalid_label");
        assert_eq!(set_label(&handle, "zz", "name").unwrap_err().code, "unknown_terminal");
        assert_eq!(registry(&handle).get("a").unwrap().summary().label, "my shell");
    });
    assert_eq!(f.announces.load(Ordering::SeqCst), 1);
}

// TRS-FR-BTMT: two sessions can hold the same label.
#[test]
fn two_sessions_can_share_a_label() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        add(&handle, "a", worktree("/r"), false);
        add(&handle, "b", worktree("/r"), false);
        set_label(&handle, "a", "same").unwrap();
        assert_eq!(set_label(&handle, "b", "same").unwrap().label, "same");
    });
}

// TRS-FR-DOMD, TRS-FR-EHXS: a theme change sets or clears the override, and
// announces once for each change; another value changes nothing.
#[test]
fn a_theme_change_sets_and_clears_the_override() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        add(&handle, "a", worktree("/r"), false);
        assert_eq!(registry(&handle).get("a").unwrap().summary().theme, None);
        assert_eq!(set_theme(&handle, "a", Some("sand")).unwrap().theme, Some(TerminalTheme::Sand));
        assert_eq!(set_theme(&handle, "a", Some("dark")).unwrap_err().code, "invalid_theme");
        assert_eq!(registry(&handle).get("a").unwrap().summary().theme, Some(TerminalTheme::Sand));
        assert_eq!(set_theme(&handle, "a", None).unwrap().theme, None);
        assert_eq!(set_theme(&handle, "zz", None).unwrap_err().code, "unknown_terminal");
    });
    assert_eq!(f.announces.load(Ordering::SeqCst), 2);
}

// TRS-FR-RKAW, TRS-FR-NPDK: every session of a gone target, live or ended,
// goes to target_gone with its history; another target stays as it is; a
// second call changes nothing.
#[test]
fn a_gone_target_ends_its_sessions_and_keeps_them() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        let live = add(&handle, "a", worktree("/gone"), false);
        let ended = add(&handle, "b", worktree("/gone"), false);
        registry(&handle).get("b").unwrap().process_ended(EndReason::ClientLost);
        let other = add(&handle, "c", worktree("/here"), false);
        end_for_target(&handle, &worktree("/gone"));
        let summaries = registry(&handle).summaries();
        let state = |id: &str| summaries.iter().find(|s| s.id == id).unwrap().clone();
        assert_eq!(state("a").state, TerminalState::TargetGone);
        assert_eq!(state("b").state, TerminalState::TargetGone);
        assert!(state("a").has_history && state("b").has_history);
        assert_eq!(state("c").state, TerminalState::Running);
        assert_eq!(live.terminated.load(Ordering::SeqCst), 1);
        assert_eq!(ended.terminated.load(Ordering::SeqCst), 0);
        assert_eq!(other.terminated.load(Ordering::SeqCst), 0);
        end_for_target(&handle, &worktree("/gone"));
        assert_eq!(live.terminated.load(Ordering::SeqCst), 1);
    });
    assert_eq!(f.announces.load(Ordering::SeqCst), 1);
}

// TRS-FR-OTLH, TRS-FR-KOYL: a project close ends every session, a pinned one too.
#[test]
fn a_project_close_ends_every_session() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        let pinned = add(&handle, "a", worktree("/r"), true);
        let plain = add(&handle, "b", worktree("/r"), false);
        end_for_project(&handle);
        assert_eq!(pinned.terminated.load(Ordering::SeqCst), 1);
        assert_eq!(plain.terminated.load(Ordering::SeqCst), 1);
        assert!(registry(&handle).all().is_empty());
    });
}

// PWN-FR-ISOL, TRS-FR-VTYD: the sessions of one project are not another's.
#[test]
fn projects_hold_their_own_sessions() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        add(&handle, "a", worktree("/r"), false);
    });
    context::run_in("q", || {
        assert!(registry(&handle).all().is_empty());
        assert_eq!(close(&handle, "a").unwrap_err().code, "unknown_terminal");
    });
}

// TRS-FR-AVNH: more than 64 KiB is refused, and a session that is not running
// receives nothing.
#[test]
fn input_rules() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        add(&handle, "a", worktree("/r"), false);
        let big = vec![b'x'; MAX_INPUT_BYTES + 1];
        assert_eq!(write_input(&handle, "a", &big).unwrap_err().code, "input_too_large");
        assert!(write_input(&handle, "a", b"ls\n").is_ok());
        registry(&handle).get("a").unwrap().process_ended(EndReason::ClientLost);
        assert_eq!(write_input(&handle, "a", b"ls\n").unwrap_err().code, "terminal_not_running");
    });
}

// TRS-FR-ZDUI, TRS-FR-QTAW: a running host session saves a pasted image and
// gets its path. A session in a VM, a session that is not running, and an
// unknown session save nothing.
#[test]
fn paste_image_rules() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        add(&handle, "host", worktree("/r"), false);
        let path = save_paste_image(&handle, "host", "image/png", b"\x89PNG").unwrap();
        let path = std::path::PathBuf::from(path);
        assert!(path.is_absolute());
        let folder = path.parent().unwrap();
        let access = crate::fs::FsAccess::builder().allow_root(folder).build().unwrap();
        assert_eq!(access.read_bytes(&path).unwrap(), b"\x89PNG");
        let _ = access.delete_path(&path, false);

        add_in_vm(&handle, "vm");
        let refused = save_paste_image(&handle, "vm", "image/png", b"x").unwrap_err();
        assert_eq!(refused.code, "image_paste_unsupported");

        registry(&handle).get("host").unwrap().process_ended(EndReason::ClientLost);
        let ended = save_paste_image(&handle, "host", "image/png", b"x").unwrap_err();
        assert_eq!(ended.code, "terminal_not_running");

        assert_eq!(
            save_paste_image(&handle, "gone", "image/png", b"x").unwrap_err().code,
            "unknown_terminal"
        );
    });
}

/// A process that reads no input until the test drops the sender.
struct Stuck(std::sync::Mutex<std::sync::mpsc::Receiver<()>>);

impl ProcessControl for Stuck {
    fn write(&self, _data: &[u8]) -> std::io::Result<()> {
        let _ = self.0.lock().unwrap().recv();
        Ok(())
    }
    fn resize(&self, _cols: u16, _rows: u16) -> std::io::Result<()> {
        Ok(())
    }
    fn terminate(&self) {}
}

// TRS-FR-GSYR, TRS-FR-DUME, CEX-FR-VWRP: input to a process that reads nothing
// returns at once, and once more than 1 MiB waits the call returns
// `input_backlog_full`. The refusal is logged without the input.
#[test]
fn input_to_a_process_that_reads_nothing_never_blocks() {
    let f = fixture();
    let handle = f.app.handle().clone();
    let (release, stuck) = std::sync::mpsc::channel::<()>();
    context::run_in("p", || {
        add(&handle, "stuck", worktree("/r"), false);
        let session = registry(&handle).get("stuck").unwrap();
        assert!(session.started(Arc::new(Stuck(std::sync::Mutex::new(stuck))), None));
        let chunk = vec![b'k'; MAX_INPUT_BYTES];
        let limit = crate::terminals::input::MAX_QUEUED_INPUT_BYTES / MAX_INPUT_BYTES + 1;
        for _ in 0..limit {
            write_input(&handle, "stuck", &chunk).unwrap();
        }
        assert_eq!(write_input(&handle, "stuck", b"x").unwrap_err().code, "input_backlog_full");
        assert_eq!(write_input(&handle, "stuck", b"y").unwrap_err().code, "input_backlog_full");
        // TRS-FR-DUME: a resize and an acknowledgement return while the
        // writer thread waits on the process.
        resize(&handle, "stuck", 100, 30).unwrap();
        acknowledge(&handle, "stuck", 1024).unwrap();
    });
    drop(release);
    let refused: Vec<_> = records("terminal input backlog full")
        .into_iter()
        .filter(|r| r.fields.get("terminal_id").and_then(|v| v.as_str()) == Some("stuck"))
        .collect();
    assert_eq!(refused.len(), 1);
    assert!(!format!("{:?}", refused[0].fields).contains("kkkk"));
}

/// A process that records the input it receives.
#[derive(Default)]
struct Recorder(std::sync::Mutex<Vec<u8>>);

impl ProcessControl for Recorder {
    fn write(&self, data: &[u8]) -> std::io::Result<()> {
        self.0.lock().unwrap().extend_from_slice(data);
        Ok(())
    }
    fn resize(&self, _cols: u16, _rows: u16) -> std::io::Result<()> {
        Ok(())
    }
    fn terminate(&self) {}
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::yield_now();
    }
}

// TRS-FR-GSYR: after the process starts again, input goes to the new process
// and not to the one before it.
#[test]
fn input_after_a_restart_goes_to_the_new_process() {
    let f = fixture();
    let handle = f.app.handle().clone();
    let old = Arc::new(Recorder::default());
    let new = Arc::new(Recorder::default());
    context::run_in("p", || {
        add(&handle, "r", worktree("/r"), false);
        let session = registry(&handle).get("r").unwrap();
        assert!(session.started(old.clone(), None));
        write_input(&handle, "r", b"one").unwrap();
        wait_for("the first input", || old.0.lock().unwrap().as_slice() == b"one");
        assert!(session.started(new.clone(), None));
        write_input(&handle, "r", b"two").unwrap();
        wait_for("the second input", || new.0.lock().unwrap().as_slice() == b"two");
    });
    assert_eq!(old.0.lock().unwrap().as_slice(), b"one");
}

// TRS-FR-UNIL: a size outside the bounds is refused.
#[test]
fn resize_refuses_a_size_outside_the_bounds() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        add(&handle, "a", worktree("/r"), false);
        assert_eq!(resize(&handle, "a", 1, 24).unwrap_err().code, "invalid_size");
        assert!(resize(&handle, "a", 120, 40).is_ok());
    });
}

// TRS-FR-DVBF, TRS-FR-HWNA, TRS-FR-CKIC: a VM process with no exit code ended
// with its VM, a lost client keeps its session, and every other end removes
// the session.
#[test]
fn the_end_reason_of_each_end() {
    assert_eq!(end_reason_for(true, ProcessEnd::Exited(None)), Some(EndReason::VmStopped));
    assert_eq!(end_reason_for(true, ProcessEnd::Exited(Some(0))), None);
    assert_eq!(end_reason_for(false, ProcessEnd::Exited(None)), None);
    assert_eq!(end_reason_for(false, ProcessEnd::Exited(Some(1))), None);
    assert_eq!(end_reason_for(false, ProcessEnd::Lost), Some(EndReason::ClientLost));
    assert_eq!(end_reason_for(true, ProcessEnd::Lost), Some(EndReason::ClientLost));
}

/// Makes the session `id` a Microsandbox shell, in place of the host shell
/// that [`add`] makes.
fn add_in_vm(handle: &AppHandle<tauri::test::MockRuntime>, id: &str) -> Arc<Session> {
    let session = registry(handle)
        .add(
            id.into(),
            String::new(),
            NewSession {
                target: worktree("/r"),
                target_name: "repo".into(),
                branch: None,
                kind: TerminalKind::MicrosandboxShell,
                vendor: None,
                runs_in: RunsIn::Microsandbox,
                busy_run_id: None,
                initial_state: TerminalState::Running,
            },
        )
        .unwrap();
    assert!(session.started(Arc::new(Control::default()), None));
    session
}

// TRS-FR-DVBF, TRS-FR-EHXS, TRS-FR-LXIE: a process that ends on its own, with
// any exit code, removes its session and its history with one announce and
// one INFO record that names the exit code and no path or output.
#[test]
fn a_process_end_removes_the_session() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        let control = add(&handle, "done", worktree("/secret/done"), true);
        let session = registry(&handle).get("done").unwrap();
        settle_end(&handle, &session, ProcessEnd::Exited(Some(3)));
        assert_eq!(control.terminated.load(Ordering::SeqCst), 0, "no signal");
        assert_eq!(registry(&handle).get("done").err().unwrap().code, "unknown_terminal");
        assert!(!session.has_history());
        assert_eq!(f.announces.load(Ordering::SeqCst), 1);
    });
    let finished: Vec<_> = records("terminal finished")
        .into_iter()
        .filter(|r| r.fields.get("terminal_id").and_then(|v| v.as_str()) == Some("done"))
        .collect();
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0].fields.get("exit_code").and_then(|v| v.as_i64()), Some(3));
    let text = serde_json::to_string(&finished[0].fields).unwrap();
    assert!(!text.contains("/secret/done"));
    assert!(!text.contains("history"));
}

// TRS-FR-HWNA, TRS-FR-CKIC, TRS-FR-DVBF: a stopped VM and a lost client keep
// their session, exited, with its history.
#[test]
fn a_stopped_vm_and_a_lost_client_keep_their_session() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        let vm = add_in_vm(&handle, "vm");
        settle_end(&handle, &vm, ProcessEnd::Exited(None));
        add(&handle, "lost", worktree("/r"), false);
        let lost = registry(&handle).get("lost").unwrap();
        settle_end(&handle, &lost, ProcessEnd::Lost);
        for (id, reason) in [("vm", EndReason::VmStopped), ("lost", EndReason::ClientLost)] {
            let summary = registry(&handle).get(id).unwrap().summary();
            assert_eq!(summary.state, TerminalState::Exited, "{id}");
            assert_eq!(summary.end_reason, Some(reason), "{id}");
        }
        assert!(lost.has_history());
        assert_eq!(f.announces.load(Ordering::SeqCst), 2);
    });
}

// TRS-FR-DVBF, TRS-FR-CXSV, TRS-FR-NPDK: the end of a process that a close or
// a gone target ended already removes nothing and announces nothing.
#[test]
fn an_end_after_a_close_or_a_gone_target_changes_nothing() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        add(&handle, "closed", worktree("/r"), false);
        let closed = registry(&handle).get("closed").unwrap();
        close(&handle, "closed").unwrap();
        add(&handle, "gone", worktree("/g"), false);
        end_for_target(&handle, &worktree("/g"));
        let gone = registry(&handle).get("gone").unwrap();
        let before = f.announces.load(Ordering::SeqCst);
        settle_end(&handle, &closed, ProcessEnd::Exited(Some(0)));
        settle_end(&handle, &gone, ProcessEnd::Exited(Some(0)));
        assert_eq!(f.announces.load(Ordering::SeqCst), before);
        assert_eq!(registry(&handle).get("gone").unwrap().state(), TerminalState::TargetGone);
    });
    let finished = records("terminal finished")
        .into_iter()
        .filter(|r| {
            let id = r.fields.get("terminal_id").and_then(|v| v.as_str());
            id == Some("closed") || id == Some("gone")
        })
        .count();
    assert_eq!(finished, 0);
}

// TRS-FR-BGDL: the queue scope of a worktree is the graduation queue key.
#[test]
fn the_queue_scope_is_the_graduation_queue_key() {
    assert_eq!(
        worktree("/repo/wt").queue_scope(),
        crate::graduation::worktree_queue_key("/repo/wt")
    );
}

fn records(message: &str) -> Vec<crate::logging::LogRecord> {
    crate::logging::BUFFER
        .query(&crate::logging::LogFilter::default(), None, 10_000)
        .unwrap()
        .records
        .into_iter()
        .filter(|r| r.message == message)
        .collect()
}

// TRS-FR-LXIE, TRS-FR-CLDC: a close emits one INFO record that names the
// session, its kind, and its state, and holds no path, input, or output.
#[test]
fn a_close_is_logged_without_a_path_or_output() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        add(&handle, "logged", worktree("/secret/checkout"), false);
        write_input(&handle, "logged", b"echo hidden-input\n").unwrap();
        close(&handle, "logged").unwrap();
    });
    let closed: Vec<_> = records("terminal closed")
        .into_iter()
        .filter(|r| r.fields.get("terminal_id").and_then(|v| v.as_str()) == Some("logged"))
        .collect();
    assert_eq!(closed.len(), 1);
    let record = &closed[0];
    assert_eq!(record.level, crate::logging::LogLevel::Info);
    for key in ["terminal_id", "kind", "vendor", "runs_in", "state"] {
        assert!(record.fields.contains_key(key), "missing {key}");
    }
    let text = serde_json::to_string(&record.fields).unwrap();
    assert!(!text.contains("/secret/checkout"));
    assert!(!text.contains("hidden-input"));
    assert!(!text.contains("history"));
}

// TRS-FR-YZMR: the platform check refuses on Windows alone.
#[test]
fn the_platform_check() {
    let result = list(&tauri::test::mock_app().handle().clone());
    if cfg!(windows) {
        assert_eq!(result.unwrap_err().code, "platform_unsupported");
    } else {
        assert!(result.is_ok());
    }
}

// TRS-FR-ZZZN: a start folder with a kind other than a Host shell is refused
// before anything starts, and no session is recorded.
#[cfg(unix)]
#[test]
fn a_start_folder_with_another_kind_is_refused() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        for kind in
            [TerminalKind::ContainerShell, TerminalKind::MicrosandboxShell, TerminalKind::AgentCli]
        {
            let err = create(&handle, worktree("/r"), kind, None, Some("docs".into())).unwrap_err();
            assert_eq!(err.code, "start_folder_unsupported");
        }
        assert!(registry(&handle).all().is_empty());
    });
    assert_eq!(f.announces.load(Ordering::SeqCst), 0);
}

// TRS-FR-ZZZN: an empty start folder is no start folder, so another kind is
// not refused for it.
#[cfg(unix)]
#[test]
fn an_empty_start_folder_is_no_start_folder() {
    let f = fixture();
    let handle = f.app.handle().clone();
    context::run_in("p", || {
        let result = create(
            &handle,
            worktree("/r"),
            TerminalKind::ContainerShell,
            None,
            Some(String::new()),
        );
        assert_ne!(result.err().map(|e| e.code), Some("start_folder_unsupported"));
    });
}
