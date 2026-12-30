//! Approval, the ways to wait, a restart, and a cancel.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::*;
use crate::delegation::record;
use crate::remote_delegation::jobs::WaitMode;

fn never() -> bool {
    false
}

/// A server that keeps its task working until `finish` is set.
fn working_server(finish: Arc<AtomicBool>) -> MockServer {
    agent_server(REST, move |_, request| match request.name().as_str() {
        "POST /a2a/message:send" => Reply::Json(json!({ "task": task("TASK_STATE_WORKING") })),
        "GET /a2a/tasks/r1" if finish.load(Ordering::SeqCst) => Reply::Json(done("late")),
        "GET /a2a/tasks/r1" => Reply::Json(task("TASK_STATE_WORKING")),
        _ => Reply::Json(task("TASK_STATE_CANCELED")),
    })
}

/// Wait until the server has the task, and the jobs know its remote id.
fn started(server: &MockServer) {
    server.wait_for("GET /a2a/tasks/r1");
}

// RDG-FR-BIVT, RDG-FR-OWRF, RDG-FR-DAXM, RDG-FR-SZHG, RDG-FR-UGYK: nothing is
// sent for a message of an ask-first agent until the author approves it. A
// refusal ends the task, and nothing was sent.
#[test]
fn an_ask_first_message_is_sent_only_when_approved() {
    for approve in [false, true] {
        let server = agent_server(REST, |_, _| Reply::Json(json!({ "task": done("ok") })));
        let bench = Bench::new(&server, Approval::Ask);
        let at = bench.start("the brief");
        assert_eq!(bench.task().state, DelegatedTaskState::AwaitingApproval);
        assert_eq!(bench.host.events.lock().unwrap().approvals, ["d1-1"]);

        std::thread::scope(|scope| {
            // RDG-FR-DAXM: the approval wait does not count to the limit, so a
            // wait with no time at all still lasts until the author answers.
            let waiting = scope.spawn(|| {
                let at = std::slice::from_ref(&at);
                bench.jobs.wait(at, WaitMode::Wait, Duration::ZERO, &never)
            });
            // The pause gives a fault the time to show. No correct run fails by it.
            std::thread::sleep(Duration::from_millis(100));
            assert!(!waiting.is_finished(), "the approval wait does not count");
            assert!(server.calls().is_empty());
            bench.jobs.decide(&at, approve).unwrap();
            assert_eq!(bench.jobs.decide(&at, approve).unwrap_err(), "no_approval_waits");
        });
        let waited = bench.jobs.wait(&[at], WaitMode::Wait, NO_LIMIT, &never);
        let (state, calls) = (waited[0].1.state, server.calls());
        if approve {
            assert_eq!(state, DelegatedTaskState::Done);
            assert_eq!(calls, ["POST /a2a/message:send"]);
            let sent = &server.requests().pop().unwrap();
            assert_eq!(sent.version.as_deref(), Some("1.0"));
            assert_eq!(sent.authorization, Some(format!("Bearer {TOKEN}")));
            assert_eq!(sent.message()["metadata"]["synthesis.skill_id"], "write");
            assert_eq!(sent.message()["parts"][0]["text"], "the brief");
            assert_eq!(sent.body["configuration"]["returnImmediately"], true);
        } else {
            assert_eq!(state, DelegatedTaskState::Refused);
            assert!(calls.is_empty());
        }
    }
}

// RDG-FR-LNPJ, RDG-FR-OSTJ: an agent that the author turns off while its
// message waits gets nothing, and so does one whose token cannot be read then.
#[test]
fn a_message_that_fails_the_check_at_the_send_is_not_sent() {
    for (change, cause) in
        [("off", RemoteCause::NotOffered), ("locked", RemoteCause::AccessUnavailable)]
    {
        let server = agent_server(REST, |_, _| Reply::Json(json!({ "task": done("ok") })));
        let bench = Bench::new(&server, Approval::Ask);
        let at = bench.start("b");
        if change == "off" {
            let off = AgentSetting { enabled: false, approval: Approval::Ask };
            config::set_setting(&bench.world.root(), &bench.address, "Scribe/write", off).unwrap();
        } else {
            bench.world.secrets.lock_out(true);
        }
        bench.jobs.decide(&at, true).unwrap();
        let waited = bench.jobs.wait(&[at], WaitMode::Wait, NO_LIMIT, &never);
        assert_eq!(waited[0].1.remote.as_ref().unwrap().cause, Some(cause), "{change}");
        assert!(server.calls().is_empty(), "{change}");
    }
}

// RDG-FR-OSTJ: a running job is read later where the token or the trust cannot
// be read now. No request goes without the token.
#[test]
fn a_job_is_read_later_when_the_token_or_the_trust_cannot_be_read() {
    const PROJECT: &str = ".synthesis/project.toml";
    for broken in ["keychain", "project file"] {
        let server = working_server(Arc::new(AtomicBool::new(true)));
        let bench = Bench::new(&server, Approval::Auto);
        bench.stored(DelegatedTaskState::Working, &crate::notes::now_rfc3339());
        let root = bench.world.root();
        let project = root.read_text(PROJECT).unwrap();
        match broken {
            "keychain" => bench.world.secrets.lock_out(true),
            _ => root.write_text_atomic(PROJECT, "<<<<<<< ours\n").unwrap(),
        }
        bench.jobs.resume(bench.world.store(), bench.host.clone());
        bench.host.wait_for_unreadable();
        assert!(server.calls().is_empty(), "{broken}");

        bench.world.secrets.lock_out(false);
        root.write_text_atomic(PROJECT, &project).unwrap();
        assert_eq!(bench.host.settled().1, DelegatedTaskState::Done, "{broken}");
        let read = server.requests().pop().unwrap();
        assert_eq!(read.authorization, Some(format!("Bearer {TOKEN}")), "{broken}");
    }
}

// RDG-FR-KRDW: a `background` call does not wait for a server that holds the
// answer of the send.
#[test]
fn a_background_call_returns_while_the_server_holds_the_send() {
    let server = agent_server(REST, |_, _| Reply::Silent);
    let bench = Bench::new(&server, Approval::Auto);
    let at = bench.start("b");
    let waited = bench.jobs.wait(&[at], WaitMode::Background, NO_LIMIT, &never);
    let task = &waited[0].1;
    assert_eq!(task.state, DelegatedTaskState::Working);
    assert!(task.remote.as_ref().unwrap().background);
    bench.jobs.close();
}

// RDG-FR-KRDW, RDG-FR-YPCE, RDG-FR-QHMS: the turn waits for the result, over
// each binding, with and without a stream. A stream that ends before the task
// settles is followed by reads, a read of a busy server is tried again, and the
// message is not sent again.
#[test]
fn a_waiting_call_gets_the_result_over_each_binding() {
    for (card, lost) in [
        (REST, false),
        (Card { binding: "HTTP+JSON", streaming: true }, false),
        (Card { binding: "HTTP+JSON", streaming: true }, true),
        (Card { binding: "JSONRPC", streaming: false }, false),
        (Card { binding: "JSONRPC", streaming: true }, false),
    ] {
        let events = move || {
            let mut events = vec![
                json!({ "task": task("TASK_STATE_WORKING") }),
                json!({ "artifactUpdate": { "taskId": "r1", "artifact":
                    { "artifactId": "a", "parts": [{ "text": "the answer" }] } } }),
                json!({ "statusUpdate": { "taskId": "r1",
                    "status": { "state": "TASK_STATE_COMPLETED" } } }),
            ];
            if lost {
                events.truncate(1);
            }
            events
        };
        let busy = AtomicBool::new(true);
        let server = agent_server(card, move |_, request| match request.name().as_str() {
            "POST /a2a/message:stream" | "SendStreamingMessage" => Reply::Events(events()),
            "POST /a2a/message:send" | "SendMessage" => {
                Reply::Json(json!({ "task": task("TASK_STATE_SUBMITTED") }))
            }
            _ if busy.swap(false, Ordering::SeqCst) => Reply::Status(429),
            _ => Reply::Json(done("the answer")),
        });
        let bench = Bench::new(&server, Approval::Auto);
        let at = bench.start("b");
        let waited = bench.jobs.wait(&[at], WaitMode::Wait, NO_LIMIT, &never);
        let task = &waited[0].1;
        assert_eq!(
            (task.state, task.result.as_deref(), task.remote.as_ref().unwrap().background),
            (DelegatedTaskState::Done, Some("the answer"), false),
            "{} {} {lost}",
            card.binding,
            card.streaming
        );
        let sends = server.calls().iter().filter(|c| c.contains("essage")).count();
        assert_eq!(sends, 1, "{} {lost}", card.binding);
    }
}

// RDG-FR-KRDW, RDG-FR-MZUL, RDG-FR-GTAH, RDG-FR-VOSD: a short wait, a
// background call, and a wait that reaches the time limit leave the task as a
// background job, which reports when it settles.
#[test]
fn a_task_that_still_runs_becomes_a_background_job() {
    for (mode, limit) in [
        (WaitMode::Short, NO_LIMIT),
        (WaitMode::Background, NO_LIMIT),
        (WaitMode::Wait, Duration::from_millis(50)),
    ] {
        let finish = Arc::new(AtomicBool::new(false));
        let server = working_server(finish.clone());
        let bench = Bench::new(&server, Approval::Auto);
        let at = bench.start("b");
        started(&server);
        let waited = bench.jobs.wait(std::slice::from_ref(&at), mode, limit, &never);
        assert_eq!(waited[0].1.state, DelegatedTaskState::Working, "{mode:?}");
        assert!(waited[0].1.remote.as_ref().unwrap().background);
        assert!(bench.jobs.unreported("talk").is_empty());

        finish.store(true, Ordering::SeqCst);
        assert_eq!(bench.host.settled(), ("d1-1".to_string(), DelegatedTaskState::Done));
        assert_eq!(bench.jobs.unreported("talk").len(), 1);
        bench.jobs.shown_to("next", vec![at]);
        bench.jobs.turn_ended("next", true);
        assert!(bench.jobs.unreported("talk").is_empty());
    }
}

// RDG-FR-XCOV, RDG-FR-QHMS, RDG-FR-IYBD: a background job continues after a
// restart, and its message is not sent a second time.
#[test]
fn a_background_job_gives_its_result_after_a_restart() {
    let finish = Arc::new(AtomicBool::new(false));
    let server = working_server(finish.clone());
    let bench = Bench::new(&server, Approval::Auto);
    let at = bench.start("b");
    started(&server);
    bench.jobs.wait(&[at], WaitMode::Background, NO_LIMIT, &never);
    bench.jobs.close();
    assert!(bench.jobs.get("d1").is_none());

    finish.store(true, Ordering::SeqCst);
    let again = RemoteJobs::new(timing());
    again.resume(bench.world.store(), bench.host.clone());
    assert_eq!(bench.host.settled().1, DelegatedTaskState::Done);
    assert_eq!(again.get("d1").unwrap().tasks[0].result.as_deref(), Some("late"));
    let sends = server.calls().iter().filter(|c| c.starts_with("POST /a2a/message")).count();
    assert_eq!(sends, 1);
}

// RDG-FR-XCOV, RDG-FR-QHMS, RDG-FR-BIVT: what a restart makes of a task by what
// was sent of it.
#[test]
fn a_restart_keeps_only_what_was_sent() {
    let server = agent_server(REST, |_, _| Reply::Status(500));
    let bench = Bench::new(&server, Approval::Ask);
    let mut record = bench.record("b", &[]);
    let mut lost = record.tasks[0].clone();
    lost.id = "d1-2".into();
    lost.state = DelegatedTaskState::Working;
    lost.remote.as_mut().unwrap().messages[0].sent_at = Some(crate::notes::now_rfc3339());
    record.tasks.push(lost);
    record::save(&bench.world.store(), &record).unwrap();

    bench.jobs.resume(bench.world.store(), bench.host.clone());
    let stored = record::load(&bench.world.store(), "d1").unwrap().unwrap();
    let states: Vec<_> =
        stored.tasks.iter().map(|t| (t.state, t.remote.as_ref().unwrap().cause)).collect();
    assert_eq!(
        states,
        [
            (DelegatedTaskState::Interrupted, None),
            (DelegatedTaskState::Failed, Some(RemoteCause::ConnectionLost)),
        ]
    );
    assert!(server.calls().is_empty());
}

// RDG-FR-DIBN, RDG-FR-NEIQ, RDG-FR-JEYM: a cancel of the author, of the turn,
// and the removal of the discussion each reach the server.
#[test]
fn a_cancel_reaches_the_server() {
    for cause in ["author", "turn", "discussion"] {
        let server = working_server(Arc::default());
        let bench = Bench::new(&server, Approval::Auto);
        let at = bench.start("b");
        started(&server);
        bench.jobs.wait(std::slice::from_ref(&at), WaitMode::Background, NO_LIMIT, &never);
        match cause {
            "author" => {
                let record = bench.jobs.cancel("d1", None).unwrap().unwrap();
                assert_eq!(record.tasks[0].state, DelegatedTaskState::Cancelled);
            }
            "turn" => {
                let asked = AtomicUsize::new(0);
                let cancelled = move || asked.fetch_add(1, Ordering::SeqCst) == 0;
                bench.jobs.wait(&[at], WaitMode::Wait, NO_LIMIT, &cancelled);
                assert_eq!(bench.task().state, DelegatedTaskState::Cancelled);
            }
            _ => {
                record::remove_discussion(&bench.world.store(), "talk").unwrap();
                assert!(bench.jobs.get("d1").is_none());
                assert!(record::load(&bench.world.store(), "d1").unwrap().is_none());
            }
        }
        server.wait_for("POST /a2a/tasks/r1:cancel");
    }
}

const LONG_AGO: &str = "2020-01-01T00:00:00Z";

// RDG-FR-SLGP, RDG-FR-EOQL, RDG-FR-OSTJ: after a restart an old task is read
// one time, also when the keychain is locked at first. It gives its result
// where it ended. Else it expires and is cancelled.
#[test]
fn an_old_task_expires_and_is_cancelled() {
    for (ended, locked, state, result, cause) in [
        (false, false, DelegatedTaskState::Failed, None, Some(RemoteCause::Expired)),
        (true, false, DelegatedTaskState::Done, Some("late"), None),
        (true, true, DelegatedTaskState::Done, Some("late"), None),
    ] {
        let server = working_server(Arc::new(AtomicBool::new(ended)));
        let bench = Bench::new(&server, Approval::Auto);
        bench.stored(DelegatedTaskState::Working, LONG_AGO);
        bench.world.secrets.lock_out(locked);

        bench.jobs.resume(bench.world.store(), bench.host.clone());
        if locked {
            bench.host.wait_for_unreadable();
            bench.world.secrets.lock_out(false);
        }
        assert_eq!(bench.host.settled(), ("d1-1".to_string(), state));
        let task = bench.task();
        assert_eq!((task.result.as_deref(), task.remote.unwrap().cause), (result, cause));
        if ended {
            assert_eq!(server.calls(), ["GET /a2a/tasks/r1"]);
        } else {
            server.wait_for("POST /a2a/tasks/r1:cancel");
        }
    }
}

// RDG-FR-SLGP, RDG-FR-CWLT: a task that waits for input does not expire, and an
// answer starts the 7 days again.
#[test]
fn an_answer_to_an_old_task_is_sent_and_gives_its_result() {
    let server = agent_server(REST, |_, request| match request.name().as_str() {
        "POST /a2a/message:send" => Reply::Json(json!({ "task": task("TASK_STATE_WORKING") })),
        _ => Reply::Json(done("new")),
    });
    let bench = Bench::new(&server, Approval::Auto);
    bench.stored(DelegatedTaskState::InputRequired, LONG_AGO);
    bench.jobs.resume(bench.world.store(), bench.host.clone());
    assert_eq!(bench.task().state, DelegatedTaskState::InputRequired);

    let at = TaskRef::new("d1", "d1-1");
    let message = draft::message("a".into(), &[], Approval::Auto);
    bench.jobs.answer(&at, message, Vec::new()).unwrap();
    let waited = bench.jobs.wait(&[at], WaitMode::Wait, NO_LIMIT, &never);
    assert_eq!(waited[0].1.result.as_deref(), Some("new"));
    assert_eq!(server.calls(), ["POST /a2a/message:send", "GET /a2a/tasks/r1"]);
}

// RDG-FR-EOQL, RDG-FR-QHMS: a failed send names its cause and is not repeated.
// A request that left and got no answer is a lost connection.
#[test]
fn a_failed_send_names_its_cause() {
    const RPC: Card = Card { binding: "JSONRPC", streaming: false };
    for (card, hangup, cause) in [
        (REST, false, RemoteCause::Rejected),
        (REST, true, RemoteCause::ConnectionLost),
        (RPC, true, RemoteCause::ConnectionLost),
    ] {
        let server = agent_server(card, move |_, _| match hangup {
            true => Reply::Hangup,
            false => Reply::Status(401),
        });
        let bench = Bench::new(&server, Approval::Auto);
        let at = bench.start("b");
        let waited = bench.jobs.wait(&[at], WaitMode::Wait, NO_LIMIT, &never);
        let got = waited[0].1.remote.as_ref().unwrap().cause;
        assert_eq!(got, Some(cause), "{} {hangup}", card.binding);
        assert_eq!(bench.host.events.lock().unwrap().failures, [cause]);
        assert_eq!(server.calls().len(), 1, "{} {hangup}", card.binding);
    }
}
