//! EAP: what an ACP turn serves the agent: files, terminals, and permissions.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex as StdMutex};

use serde_json::{json, Value};

use super::acp_fake::*;
use super::support::*;
use super::*;
use crate::agent_protocols::{PermissionPolicy, ProtocolBackendRecord, Transport};
use crate::implementation_agents::connected::ConnectedTurnError;

/// A turn whose agent runs `body` between the session and the answer. Each
/// answer `body` gets back is kept.
fn serving<F, Fut>(record: ProtocolBackendRecord, body: F) -> (Harness, Arc<FakeAgent>)
where
    F: FnOnce(AgentSide) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = AgentSide> + Send + 'static,
{
    let harness = acp_harness(record);
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        let mut agent = body(agent).await;
        agent.say("s", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    (harness, agent)
}

type Answers = Arc<StdMutex<Vec<Value>>>;

fn answers() -> (Answers, Answers) {
    let held = Arc::new(StdMutex::new(Vec::new()));
    (held.clone(), held)
}

// EAP-FR-SPMT, EAP-FR-TZJK: a file inside the workspace root is read with
// `line` and `limit`, a write creates the file and its folders and gives one
// `file_change` activity with the relative path, and a path that is not
// absolute, is outside the root, or names `.git` is refused with -32602 and a
// `diagnostic` activity.
#[test]
fn the_workspace_is_served_inside_its_root_only() {
    let (answers, held) = answers();
    let (harness, agent) = serving(backend(Transport::AcpWebsocket), move |mut agent| async move {
        let read = |path: &str| json!({ "sessionId": "s", "path": path, "line": 2, "limit": 1 });
        let write = json!({ "sessionId": "s", "path": "/workspace/src/deep/new.rs", "content": "fn main() {}\n" });
        let calls = [
            agent.call("fs/read_text_file", read("/workspace/notes.txt")).await,
            agent.call("fs/write_text_file", write).await,
            agent.call("fs/read_text_file", read("notes.txt")).await,
            agent.call("fs/read_text_file", read("/etc/passwd")).await,
            agent.call("fs/read_text_file", read("/workspace/../etc/passwd")).await,
            agent.call("fs/read_text_file", read("/workspace/.git/config")).await,
            agent
                .call(
                    "fs/write_text_file",
                    json!({ "sessionId": "s", "path": "/workspace/.git/hooks/x", "content": "x" }),
                )
                .await,
        ];
        held.lock().unwrap().extend(calls);
        agent
    });
    std::fs::write(harness.workspace().join("notes.txt"), "one\ntwo\nthree\n").unwrap();
    std::fs::create_dir(harness.workspace().join(".git")).unwrap();
    std::fs::write(harness.workspace().join(".git/config"), "secret").unwrap();
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    assert!(run.result.is_ok());

    let answers = answers.lock().unwrap();
    assert_eq!(answers[0]["result"]["content"], "two\n");
    assert_eq!(answers[1]["result"], json!({}));
    let written = std::fs::read_to_string(harness.workspace().join("src/deep/new.rs")).unwrap();
    assert_eq!(written, "fn main() {}\n");
    for refused in &answers[2..] {
        assert_eq!(refused["error"]["code"], -32602, "{refused}");
    }
    assert!(!harness.workspace().join(".git/hooks/x").exists());
    let events = run.activity.events();
    let changes: Vec<_> = events.iter().filter(|e| e.kind == "file_change").collect();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].summary, "src/deep/new.rs");
    assert_eq!(events.iter().filter(|e| e.kind == "diagnostic").count(), 5);
    // EAP-FR-QWOG: no activity holds a file's content.
    let rendered = run.activity.rendered();
    assert!(!rendered.contains("fn main() {}") && !rendered.contains("secret"));
}

// The wire list of EAP: a request outside it is answered -32601.
#[test]
fn an_unknown_request_is_method_not_found() {
    let (answers, held) = answers();
    let (harness, agent) = serving(backend(Transport::AcpWebsocket), move |mut agent| async move {
        let answer = agent.call("authenticate/whatever", json!({})).await;
        held.lock().unwrap().push(answer);
        agent
    });
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    assert!(run.result.is_ok());
    assert_eq!(answers.lock().unwrap()[0]["error"]["code"], -32601);
}

fn permission_params(kinds: &[&str]) -> Value {
    let options: Vec<Value> = kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| json!({ "optionId": format!("opt-{i}"), "name": format!("Option {i}"), "kind": kind }))
        .collect();
    json!({
        "sessionId": "s",
        "toolCall": {
            "toolCallId": "t1",
            "title": "Run tests",
            "kind": "execute",
            "locations": [{ "path": "/workspace/src" }],
            "rawInput": { "command": ["pnpm", "test"] },
        },
        "options": options,
    })
}

// EAP-FR-WNTS: under `allow_in_scope` the first `allow_once` option is chosen,
// else the first `allow_always`, else the answer is `cancelled`; each request
// and answer give one activity.
#[test]
fn allow_in_scope_answers_at_once() {
    let (answers, held) = answers();
    let (harness, agent) = serving(backend(Transport::AcpWebsocket), move |mut agent| async move {
        let calls = [
            agent
                .call(
                    "session/request_permission",
                    permission_params(&["reject_once", "allow_always", "allow_once"]),
                )
                .await,
            agent
                .call(
                    "session/request_permission",
                    permission_params(&["reject_once", "allow_always"]),
                )
                .await,
            agent.call("session/request_permission", permission_params(&["reject_once"])).await,
        ];
        held.lock().unwrap().extend(calls);
        agent
    });
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    assert!(run.result.is_ok());
    let answers = answers.lock().unwrap();
    assert_eq!(
        answers[0]["result"]["outcome"],
        json!({ "outcome": "selected", "optionId": "opt-2" })
    );
    assert_eq!(
        answers[1]["result"]["outcome"],
        json!({ "outcome": "selected", "optionId": "opt-1" })
    );
    assert_eq!(answers[2]["result"]["outcome"], json!({ "outcome": "cancelled" }));
    let kinds = run.activity.kinds();
    assert_eq!(kinds.iter().filter(|k| *k == "permission_request").count(), 3);
    assert_eq!(kinds.iter().filter(|k| *k == "permission_decision").count(), 3);
}

fn ask_author() -> ProtocolBackendRecord {
    ProtocolBackendRecord {
        permission_policy: PermissionPolicy::AskAuthor,
        ..backend(Transport::AcpWebsocket)
    }
}

// EAP-FR-CBQE, EAC-FR-KDWQ: under `ask_author` the request waits on the
// desk, with the tool call's title, kind, paths and command and the options,
// and the author's choice answers `selected`.
#[test]
fn ask_author_answers_with_the_authors_choice() {
    let (answers, held) = answers();
    let (harness, agent) = serving(ask_author(), move |mut agent| async move {
        let params = permission_params(&["allow_once", "reject_once"]);
        let answer = agent.call("session/request_permission", params).await;
        held.lock().unwrap().push(answer);
        agent
    });
    let desk = Arc::new(FakeDesk { answer: Some("opt-1".into()), ..Default::default() });
    let held_desk = desk.clone();
    let run = run_turn(&harness, &agent, None, task("go"), move |request| {
        request.author.permissions = Some(held_desk);
    });
    assert!(run.result.is_ok());
    assert_eq!(
        answers.lock().unwrap()[0]["result"]["outcome"],
        json!({ "outcome": "selected", "optionId": "opt-1" })
    );
    let asked = desk.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    let call = &asked[0].tool_call;
    assert_eq!((call.title.as_str(), call.kind.as_str()), ("Run tests", "execute"));
    assert_eq!(call.paths, ["src"], "GXD-FR-PQRM: relative to the workspace root");
    assert_eq!(call.command.as_deref(), Some("pnpm test"));
    assert_eq!(asked[0].options.len(), 2);
    assert!(!asked[0].request_id.is_empty());
}

// EAP-FR-CBQE, EAP-FR-BTUF: a cancellation answers the pending request
// `cancelled` and withdraws it from the desk; the turn ends `cancelled`. The
// agent cancels only once the request waits on the desk.
#[test]
fn a_cancellation_answers_a_pending_permission_cancelled() {
    let harness = acp_harness(ask_author());
    let token = CancellationToken::new();
    let cancel = token.clone();
    let (answers, held) = answers();
    let desk = Arc::new(FakeDesk::default());
    let seen_desk = desk.clone();
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        let params = permission_params(&["allow_once"]);
        let id_req = 77;
        agent.send(json!({ "jsonrpc": "2.0", "id": id_req, "method": "session/request_permission", "params": params }));
        // The request waits on the desk; the author's cancel ends it.
        seen_desk.wait_asked(1).await;
        cancel.cancel();
        let (mut answered, mut cancelled) = (false, false);
        while !(answered && cancelled) {
            let message = agent.next().await.expect("open");
            if message["id"] == id_req && message.get("method").is_none() {
                held.lock().unwrap().push(message);
                answered = true;
            } else if message["method"] == "session/cancel" {
                agent.respond(&id, json!({ "stopReason": "cancelled" }));
                cancelled = true;
            }
        }
        agent.drain().await;
    }));
    let held_desk = desk.clone();
    let run = run_turn(&harness, &agent, None, task("go"), move |request| {
        request.cancellation = token;
        request.author.permissions = Some(held_desk);
    });
    assert_eq!(run.result.as_ref().unwrap().process_outcome, ProcessOutcome::Cancelled);
    assert_eq!(answers.lock().unwrap()[0]["result"]["outcome"], json!({ "outcome": "cancelled" }));
    let asked = desk.asked.lock().unwrap();
    assert_eq!(*desk.withdrawn.lock().unwrap(), [asked[0].request_id.clone()]);
}

fn command(id: &str) -> Value {
    json!({ "sessionId": "s", "command": "pnpm", "args": ["test"], "outputByteLimit": 4, "terminalId": id })
}

// EAP-FR-RBXQ, EAP-FR-JHGK, EAP-FR-OMXF: on a remote transport the first
// `terminal/create` starts one terminal container of the workspace image
// with the directory at the workspace root, later commands reuse it, the
// output keeps the end within the limit, each command gives one `command`
// activity, and the container is removed when the turn ends.
#[test]
fn a_remote_turn_runs_commands_in_one_terminal_container() {
    let mut record = backend(Transport::AcpWebsocket);
    record.workspace_image = Some("registry.example/workspace:1".into());
    let (answers, held) = answers();
    let (harness, agent) = serving(record, move |mut agent| async move {
        let created = agent.call("terminal/create", command("")).await;
        let id = created["result"]["terminalId"].as_str().unwrap().to_string();
        let calls = [
            created.clone(),
            agent.call("terminal/wait_for_exit", command(&id)).await,
            agent.call("terminal/output", command(&id)).await,
            agent.call("terminal/create", command("")).await,
            agent.call("terminal/kill", command(&id)).await,
            agent.call("terminal/release", command(&id)).await,
            agent.call("terminal/output", command(&id)).await,
        ];
        held.lock().unwrap().extend(calls);
        agent
    });
    let terminals = FakeTerminals::new("hello world");
    let run = run_turn(&harness, &agent, Some(terminals.clone()), task("go"), |_| {});
    assert!(run.result.is_ok());
    let answers = answers.lock().unwrap();
    assert!(answers[0]["result"]["terminalId"].is_string());
    assert_eq!(answers[1]["result"], json!({ "exitCode": 0, "signal": null }));
    assert_eq!(answers[2]["result"]["output"], "orld");
    assert_eq!(answers[2]["result"]["truncated"], true);
    assert_eq!(answers[2]["result"]["exitStatus"]["exitCode"], 0);
    assert!(answers[3]["result"]["terminalId"].is_string());
    assert_eq!(answers[4]["result"], json!({}));
    assert_eq!(answers[5]["result"], json!({}));
    assert_eq!(answers[6]["error"]["code"], -32602, "a released terminal is gone");

    let starts = terminals.starts.lock().unwrap();
    assert_eq!(starts.len(), 1, "one terminal container per turn");
    assert_eq!(starts[0].image, "registry.example/workspace:1");
    assert_eq!(starts[0].target, "/workspace");
    assert_eq!(starts[0].host_directory, harness.workspace_target());
    assert_eq!(terminals.removed.load(Ordering::SeqCst), 1);
    let commands = terminals.exec.commands.lock().unwrap();
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0].program, "pnpm");
    assert_eq!(commands[0].cwd, "/workspace");
    let kinds = run.activity.kinds();
    assert_eq!(kinds.iter().filter(|k| *k == "command").count(), 2);
    assert!(!run.activity.rendered().contains("hello world"), "EAP-FR-QWOG: no command output");
}

// EAP-FR-JHGK: an `acp_stdio` command runs in the agent's own container.
#[test]
fn a_stdio_turn_runs_commands_in_the_agents_container() {
    let harness = acp_harness(backend(Transport::AcpStdio));
    let root = harness.workspace_target();
    let exec = FakeExec::new("ok", 0);
    let agent = Arc::new(FakeAgent { runner: Some(exec.clone()), ..Default::default() });
    let (answers, held) = answers();
    *agent.script_slot() = Some(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        let created = agent.call("terminal/create", command("")).await;
        held.lock().unwrap().push(created);
        agent.say("s", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let terminals = FakeTerminals::new("");
    let run = run_turn(&harness, &agent, Some(terminals.clone()), task("go"), |_| {});
    assert!(run.result.is_ok());
    assert!(answers.lock().unwrap()[0]["result"]["terminalId"].is_string());
    let commands = exec.commands.lock().unwrap();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].cwd, root, "the workspace root is the default directory");
    assert!(terminals.starts.lock().unwrap().is_empty(), "no terminal container");
}

// EAP-FR-DOAB: with no terminal image a terminal request is not served.
#[test]
fn no_terminal_is_served_without_a_terminal_image() {
    let (answers, held) = answers();
    let (harness, agent) = serving(backend(Transport::AcpWebsocket), move |mut agent| async move {
        let answer = agent.call("terminal/create", command("")).await;
        held.lock().unwrap().push(answer);
        agent
    });
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    assert!(run.result.is_ok());
    assert_eq!(answers.lock().unwrap()[0]["error"]["code"], -32601);
}

/// A durable sink that refuses every record.
struct Refusing;

impl DurableOutputSink for Refusing {
    fn record(&self, _activity: DurableActivity) -> Result<(), DurableOutputFailure> {
        Err(DurableOutputFailure {
            code: "log_append_failed".into(),
            message: "The record could not be stored.".into(),
            container_removed: true,
        })
    }
}

// EAC-FR-YOEL, EAC-FR-ZVRP: the first durable failure stops the turn, and
// the turn's error is the failure.
#[test]
fn a_durable_failure_stops_the_turn() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        agent.say("s", "a safe message");
        let _ = agent.expect("session/cancel").await;
        agent.respond(&id, json!({ "stopReason": "cancelled" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |request| {
        request.observers.durable_output = Some(Arc::new(Refusing));
    });
    let Err(ConnectedTurnError::DurableOutputFailed(failure)) = run.result else {
        panic!("a durable failure: {:?}", run.result);
    };
    assert_eq!(failure.code, "log_append_failed");
    assert!(agent.closed.load(Ordering::SeqCst));
}

/// A durable sink that keeps every record.
#[derive(Default)]
struct Keeping(StdMutex<Vec<DurableActivity>>);

impl DurableOutputSink for Keeping {
    fn record(&self, activity: DurableActivity) -> Result<(), DurableOutputFailure> {
        self.0.lock().unwrap().push(activity);
        Ok(())
    }
}

// EAC-FR-IACL: a protocol agent turn delivers no fact and no detail of a call.
// Its records carry one value for the whole turn.
#[test]
fn a_protocol_turn_delivers_no_fact_of_a_call() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        agent.say("s", "Reading the file.");
        agent.say("s", "Done.");
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let kept = Arc::new(Keeping::default());
    let sink = kept.clone();
    let _ = run_turn(&harness, &agent, None, task("go"), move |request| {
        request.observers.durable_output = Some(sink);
    });
    let kept = kept.0.lock().unwrap();
    assert!(!kept.is_empty());
    let turn = &kept[0].turn;
    assert!(!turn.is_empty());
    for activity in kept.iter() {
        assert_eq!(&activity.turn, turn);
        assert!(activity.call.is_none() && activity.detail.is_none());
        assert!(activity.parent_call_id.is_none() && activity.text.is_none());
    }
}
