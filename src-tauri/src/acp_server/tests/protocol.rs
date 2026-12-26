//! The protocol over a real socket, with a desk that a test drives.

use super::*;

/// A desk with one project. A test sets what a post answers, and sends the
/// events of the application itself.
struct FakeDesk {
    held: Mutex<Vec<Discussion>>,
    posts: Mutex<Vec<(Place, Option<String>, String)>>,
    cancelled: Mutex<Vec<String>>,
    turns: Mutex<Result<Vec<String>, String>>,
    listeners: Mutex<Vec<UnboundedSender<DeskEvent>>>,
}

const AT: &str = "2026-01-01T00:00:00Z";

fn comment(id: &str, author: Value, body: &str) -> Value {
    json!({ "id": id, "author": author, "body": body, "createdAt": AT })
}

fn from_author(id: &str, body: &str) -> Value {
    comment(id, json!({ "kind": "human", "login": "ada" }), body)
}

fn from_agent(id: &str, body: &str) -> Value {
    comment(id, json!({ "kind": "agent", "agentId": "gerald", "handle": "Gerald" }), body)
}

fn discussion(id: &str, comments: Vec<Value>) -> Discussion {
    serde_json::from_value(json!({
        "id": id, "target": { "kind": "project" }, "comments": comments,
        "resolved": false, "createdAt": AT, "updatedAt": AT,
    }))
    .expect("discussion")
}

fn turn(id: &str, discussion: &str, state: &str, calls: Value) -> AgentTurn {
    serde_json::from_value(json!({
        "id": id, "agentId": "gerald", "nickname": "Gerald",
        "origin": { "discussionId": discussion, "target": { "kind": "project" } },
        "state": state, "failure": (state == "failed").then_some("unreachable"),
        "retryPermitted": false, "startedAt": AT, "activeToolCalls": [], "toolCalls": calls,
    }))
    .expect("turn")
}

impl FakeDesk {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            held: Mutex::default(),
            posts: Mutex::default(),
            cancelled: Mutex::default(),
            turns: Mutex::new(Ok(vec!["t1".into()])),
            listeners: Mutex::default(),
        })
    }

    fn hold(&self, discussion: Discussion) {
        let mut held = self.held.lock().unwrap();
        held.retain(|d| d.id != discussion.id);
        held.push(discussion);
    }

    fn emit(&self, event: DeskEvent) {
        self.listeners.lock().unwrap().iter().for_each(|l| {
            let _ = l.send(event.clone());
        });
    }

    fn turn(&self, turn: AgentTurn) {
        self.emit(DeskEvent::Turn(Box::new(turn)));
    }
}

impl Desk for FakeDesk {
    fn open_project(&self, path: &str) -> Result<String, String> {
        if path == "/work/demo" {
            Ok("demo".into())
        } else {
            Err("No project is open here.".into())
        }
    }
    fn places(&self, _project: &str) -> Vec<(Place, String)> {
        vec![(Place::Project, "The project".into()), (Place::Draft("d1".into()), "Export".into())]
    }
    fn post(
        &self,
        _project: &str,
        place: &Place,
        discussion: Option<&str>,
        session: &str,
        text: &str,
    ) -> Result<Posted, String> {
        let mut posts = self.posts.lock().unwrap();
        posts.push((place.clone(), discussion.map(str::to_string), text.into()));
        let comment_id = format!("c{}", posts.len());
        let id = match place {
            Place::Project => session.to_string(),
            other => other.value(),
        };
        let mut stands: Vec<Value> =
            self.held.lock().unwrap().iter().find(|d| d.id == id).map_or(Vec::new(), |d| {
                d.comments.iter().map(|c| serde_json::to_value(c).unwrap()).collect()
            });
        stands.push(from_author(&comment_id, text));
        let discussion = super::protocol::discussion(&id, stands);
        self.hold(discussion.clone());
        Ok(Posted { discussion, comment_id, turns: self.turns.lock().unwrap().clone() })
    }
    fn cancel(&self, _project: &str, turn_id: &str) {
        self.cancelled.lock().unwrap().push(turn_id.into());
        let held = self.held.lock().unwrap().last().map(|d| d.id.clone()).unwrap_or_default();
        self.turn(turn(turn_id, &held, "cancelled", json!([])));
    }
    fn discussion(&self, _project: &str, id: &str) -> Option<Discussion> {
        self.held.lock().unwrap().iter().find(|d| d.id == id).cloned()
    }
    fn sessions(&self) -> Vec<(String, Discussion)> {
        self.held.lock().unwrap().iter().map(|d| ("/work/demo".into(), d.clone())).collect()
    }
    fn waiting(&self, _project: &str, _discussion: &Discussion) -> String {
        "1. Which format?".into()
    }
    fn subscribe(&self) -> UnboundedReceiver<DeskEvent> {
        let (sender, receiver) = unbounded_channel();
        self.listeners.lock().unwrap().push(sender);
        receiver
    }
    fn nudge(&self) {}
}

fn server(desk: &Arc<FakeDesk>) -> super::super::listener::Running {
    start("127.0.0.1:0".parse().unwrap(), desk.clone(), None).expect("server")
}

fn run<T>(work: impl std::future::Future<Output = T>) -> T {
    tauri::async_runtime::block_on(work)
}

async fn session(client: &mut Client) -> String {
    let made = client.call("session/new", json!({ "cwd": "/work/demo", "mcpServers": [] })).await;
    made.expect("session")["sessionId"].as_str().expect("id").to_string()
}

fn code(refused: Result<Value, Value>) -> i64 {
    refused.expect_err("a refusal")["code"].as_i64().expect("code")
}

// APS-FR-QFCM, APS-FR-SHMP, APS-FR-SLCJ: an upgrade needs the token and the
// path, and a browser gets none.
#[test]
fn an_upgrade_needs_the_token_and_no_origin() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    let bearer = || ("authorization", format!("Bearer {}", running.token));
    run(async {
        for (name, path, headers, expected) in [
            ("no token", "/acp", vec![], 401),
            ("wrong token", "/acp", vec![("authorization", "Bearer x".to_string())], 401),
            ("origin", "/acp", vec![bearer(), ("origin", "http://a.example".to_string())], 403),
            ("path", "/other", vec![bearer()], 404),
        ] {
            let refused = Client::upgrade(&running, path, &headers).await.err();
            assert_eq!(refused.map(|s| s.as_u16()), Some(expected), "{name}");
        }
        let (_, id) = Client::upgrade(&running, "/acp", &[bearer()]).await.expect("upgrade");
        assert!(id.is_some_and(|id| !id.is_empty()));
    });
}

// APS-FR-ALWO: the address file is for the user alone, and it goes with the
// server.
#[test]
fn the_address_file_goes_with_the_server() {
    let folder = tempfile::tempdir().unwrap();
    let desk = FakeDesk::new();
    let running = start("127.0.0.1:0".parse().unwrap(), desk, Some(folder.path())).unwrap();
    let path = folder.path().join("acp-server.json");
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written["token"], running.token);
    assert_eq!(written["url"], format!("ws://{}/acp", running.address));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    drop(running);
    assert!(!path.exists());
}

// APS-FR-XUSG, APS-FR-XYZX, APS-FR-UXES, APS-FR-DAHR: the version is
// negotiated first, and each wrong message has its code.
#[test]
fn the_version_is_negotiated_first() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    run(async {
        let bearer = [("authorization", format!("Bearer {}", running.token))];
        let (socket, _) = Client::upgrade(&running, "/acp", &bearer).await.unwrap();
        let mut client = Client { socket, next: 0 };
        assert_eq!(code(client.call("session/list", json!({})).await), -32600);
        assert_eq!(code(client.call("initialize", json!({})).await), -32602);
        let refused = client.call("initialize", json!({ "protocolVersion": 0 })).await.unwrap_err();
        assert_eq!(refused["code"], -32022);
        assert_eq!(refused["data"], json!({ "requested": 0, "supported": [1, 2] }));
        for (requested, selected, info) in [(1, 1, "agentInfo"), (2, 2, "info"), (9, 2, "info")] {
            let params = json!({ "protocolVersion": requested });
            let answer = client.call("initialize", params).await.unwrap();
            assert_eq!(answer["protocolVersion"], selected);
            assert_eq!(answer[info]["name"], "synthesis");
        }
        for (raw, expected) in [("[]", -32600), ("{", -32700), ("{\"id\":null}", -32600)] {
            client.raw(raw).await;
            let answer = client.read().await;
            assert_eq!((&answer["error"]["code"], &answer["id"]), (&json!(expected), &Value::Null));
        }
        assert_eq!(code(client.call("session/set_mode", json!({})).await), -32601);
        assert_eq!(code(client.call("session/load", json!({})).await), -32601);
        assert_eq!(code(client.call("session/prompt", prompt("gone", "x")).await), -32002);
        let elsewhere = json!({ "cwd": "/elsewhere" });
        assert_eq!(code(client.call("session/new", elsewhere).await), -32602);
    });
}

// APS-FR-MFJU, APS-FR-GZQB, APS-FR-QVWX, APS-FR-JVSG: on version 1 the answer of
// a prompt ends the turn. A call is told one time for each state, and an answer
// goes without its spoken part.
#[test]
fn a_prompt_of_version_1_ends_with_its_turn() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    run(async {
        let mut client = Client::connect(&running, 1).await;
        let id = session(&mut client).await;
        let asked = client.send("session/prompt", prompt(&id, "Where are we?")).await;
        assert_eq!(client.read().await["params"]["update"]["sessionUpdate"], "user_message_chunk");
        let call = |state| {
            json!([{ "id": "k1", "tool": "recall", "activationSeq": 1, "state": state,
                     "keyInput": "export" }])
        };
        desk.turn(turn("t1", &id, "running", call("running")));
        desk.turn(turn("t1", &id, "running", call("running")));
        desk.turn(turn("t1", &id, "running", call("done")));
        let answered = "Two changes wait.\n\n<spoken>Two changes wait.</spoken>";
        let comments = vec![from_author("c1", "Where are we?"), from_agent("c2", answered)];
        desk.hold(discussion(&id, comments));
        desk.turn(turn("t1", &id, "delivered", call("done")));
        // A turn of another discussion says nothing here.
        desk.turn(turn("t9", "other", "running", json!([])));
        let (result, updates) = client.answer(asked).await;
        assert_eq!(result.unwrap(), json!({ "stopReason": "end_turn" }));
        let kinds: Vec<_> = updates.iter().map(|u| u["sessionUpdate"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["tool_call", "tool_call_update", "agent_message_chunk"]);
        assert_eq!(updates[0]["title"], "recall: export");
        assert_eq!(
            (&updates[0]["kind"], &updates[1]["status"]),
            (&json!("search"), &json!("completed"))
        );
        assert_eq!(updates[2]["content"], json!({ "type": "text", "text": "Two changes wait." }));
    });
}

// APS-FR-ULTF: on version 2 the answer names the message, and the state tells
// the end.
#[test]
fn a_prompt_of_version_2_ends_with_an_idle_state() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    run(async {
        let mut client = Client::connect(&running, 2).await;
        let id = session(&mut client).await;
        let sent = client.call("session/prompt", prompt(&id, "Go on")).await.unwrap();
        assert_eq!(sent, json!({ "messageId": "c1" }));
        desk.turn(turn("t1", &id, "awaiting_reply", json!([])));
        let updates = client.updates_until(|u| u["state"] == "idle").await;
        assert_eq!(updates[0]["sessionUpdate"], "user_message");
        assert_eq!(updates[0]["messageId"], "c1");
        assert_eq!(updates[1], json!({ "sessionUpdate": "state_update", "state": "running" }));
        // What waits for the author comes as a message.
        assert_eq!(updates[2]["content"][0]["text"], "1. Which format?");
        assert_eq!(updates[3]["stopReason"], "end_turn");
    });
}

// APS-FR-JVSG: a failed turn and a refused dispatch both tell their code.
#[test]
fn a_failure_tells_its_code() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    run(async {
        let mut client = Client::connect(&running, 1).await;
        let id = session(&mut client).await;
        let asked = client.send("session/prompt", prompt(&id, "a")).await;
        // The server has the prompt before the turn ends.
        assert_eq!(client.read().await["params"]["update"]["sessionUpdate"], "user_message_chunk");
        desk.turn(turn("t1", &id, "failed", json!([])));
        let refused = client.answer(asked).await.0.unwrap_err();
        assert_eq!(
            (&refused["code"], &refused["data"]["failure"]),
            (&json!(-32603), &json!("unreachable"))
        );
        *desk.turns.lock().unwrap() = Err("agent_unavailable".into());
        let refused = client.call("session/prompt", prompt(&id, "b")).await.unwrap_err();
        assert_eq!(refused["data"]["failure"], "agent_unavailable");
        let mut second = Client::connect(&running, 2).await;
        let id = session(&mut second).await;
        second.send("session/prompt", prompt(&id, "c")).await;
        let updates = second.updates_until(|u| u["state"] == "idle").await;
        let last = updates.last().unwrap();
        assert_eq!(last["stopReason"], "error");
        assert_eq!(last["_meta"]["failure"], "agent_unavailable");
    });
}

// APS-FR-MJFX, APS-FR-MFBM, APS-FR-KSTL: a second prompt joins the running
// turn, a cancel ends both, and the end of the socket cancels too.
#[test]
fn a_cancel_ends_each_prompt_of_the_turn() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    run(async {
        let mut client = Client::connect(&running, 1).await;
        let id = session(&mut client).await;
        let first = client.send("session/prompt", prompt(&id, "a")).await;
        let second = client.send("session/prompt", prompt(&id, "b")).await;
        client.notify("session/cancel", json!({ "sessionId": id })).await;
        for asked in [first, second] {
            assert_eq!(client.answer(asked).await.0.unwrap(), json!({ "stopReason": "cancelled" }));
        }
        *desk.turns.lock().unwrap() = Ok(vec!["t2".into()]);
        client.send("session/prompt", prompt(&id, "c")).await;
        client.read().await;
        client.socket.close(None).await.unwrap();
        while client.socket.next().await.is_some_and(|m| m.is_ok()) {}
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while desk.cancelled.lock().unwrap().len() < 2 && std::time::Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert_eq!(*desk.cancelled.lock().unwrap(), ["t1", "t2"]);
}

// APS-FR-URSX: a session keeps one discussion for each surface, and its own id.
#[test]
fn a_session_moves_between_surfaces() {
    let desk = FakeDesk::new();
    *desk.turns.lock().unwrap() = Err("agent_unavailable".into());
    let running = server(&desk);
    run(async {
        let mut client = Client::connect(&running, 1).await;
        let id = session(&mut client).await;
        let choose =
            |value: &str| json!({ "sessionId": id, "configId": "surface", "value": value });
        for (surface, text) in [("draft:d1", "one"), ("project", "two"), ("draft:d1", "three")] {
            let set = client.call("session/set_config_option", choose(surface)).await.unwrap();
            assert_eq!(set["configOptions"][0]["currentValue"], surface);
            client.call("session/prompt", prompt(&id, text)).await.unwrap_err();
        }
        assert_eq!(
            code(client.call("session/set_config_option", choose("draft:d9")).await),
            -32602
        );
        let draft = Place::Draft("d1".into());
        assert_eq!(
            *desk.posts.lock().unwrap(),
            [
                (draft.clone(), None, "one".to_string()),
                (Place::Project, None, "two".into()),
                (draft, Some("draft:d1".into()), "three".into()),
            ]
        );
    });
}

// APS-FR-GXAI: a session of an earlier process is listed, and a load gives its
// comments again. A resume gives none.
#[test]
fn an_earlier_session_is_loaded() {
    let desk = FakeDesk::new();
    desk.hold(discussion("s1", vec![from_author("c1", "Hello"), from_agent("c2", "Hi")]));
    let running = server(&desk);
    run(async {
        let mut client = Client::connect(&running, 1).await;
        let listed = client.call("session/list", json!({})).await.unwrap();
        assert_eq!(listed["sessions"][0]["sessionId"], "s1");
        assert_eq!(listed["sessions"][0]["title"], "Hello");
        let params = json!({ "sessionId": "s1", "cwd": "/work/demo", "mcpServers": [] });
        let asked = client.send("session/load", params.clone()).await;
        let (loaded, updates) = client.answer(asked).await;
        assert!(loaded.is_ok());
        let kinds: Vec<_> = updates.iter().map(|u| u["sessionUpdate"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["user_message_chunk", "agent_message_chunk"]);
        let mut second = Client::connect(&running, 2).await;
        let asked = second.send("session/resume", params).await;
        let (_, updates) = second.answer(asked).await;
        assert_eq!(updates, [json!({ "sessionUpdate": "state_update", "state": "idle" })]);
        let from_start = json!({
            "sessionId": "s1", "cwd": "/work/demo", "replayFrom": { "type": "start" },
        });
        let asked = second.send("session/resume", from_start).await;
        let (_, updates) = second.answer(asked).await;
        let kinds: Vec<_> = updates.iter().map(|u| u["sessionUpdate"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["user_message", "agent_message", "replay_complete", "state_update"]);
    });
}

// APS-FR-YYHD: a prompt is text and links, and each other block is refused with
// no comment.
#[test]
fn a_prompt_takes_text_and_links() {
    let desk = FakeDesk::new();
    *desk.turns.lock().unwrap() = Err("agent_unavailable".into());
    let running = server(&desk);
    run(async {
        let mut client = Client::connect(&running, 1).await;
        let id = session(&mut client).await;
        let text = json!({ "type": "text", "text": "Read this" });
        let link = json!({ "type": "resource_link", "name": "a", "uri": "file:///a.md" });
        for (blocks, expected) in [
            (json!([text, link]), -32603),
            (json!([text, { "type": "image", "data": "", "mimeType": "image/png" }]), -32602),
            (json!([]), -32602),
        ] {
            let params = json!({ "sessionId": id, "prompt": blocks });
            assert_eq!(code(client.call("session/prompt", params).await), expected);
        }
    });
    let posts = desk.posts.lock().unwrap();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].2, "Read this\n\nfile:///a.md");
}

// APS-FR-MFJU, APS-FR-ZVJY: a session that closes ends its prompt, and the ninth
// connection waits for no place.
#[test]
fn a_closed_session_ends_its_prompt_and_the_ninth_connection_is_not_served() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    run(async {
        let mut clients = Vec::new();
        for _ in 0..8 {
            clients.push(Client::connect(&running, 1).await);
        }
        let ninth = format!("ws://{}/acp", running.address);
        assert!(tokio_tungstenite::connect_async(ninth).await.is_err());
        let client = &mut clients[0];
        let id = session(client).await;
        let asked = client.send("session/prompt", prompt(&id, "a")).await;
        assert_eq!(client.read().await["params"]["update"]["sessionUpdate"], "user_message_chunk");
        client.send("session/close", json!({ "sessionId": id })).await;
        assert_eq!(client.answer(asked).await.0.unwrap(), json!({ "stopReason": "cancelled" }));
    });
}
