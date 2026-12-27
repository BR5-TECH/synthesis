//! The endpoint over a real socket, with a desk that a test drives.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde_json::{json, Value};

use super::super::start;
use super::{post, says, starts, types, Reader};
use crate::agent_conversations::{AgentTurn, DreamCall, ToolCallState};
use crate::agent_memory::model::{Dream, DreamOutcome, DreamRecord};
use crate::agent_servers::fake_desk::{discussion, from_agent, from_author, turn, FakeDesk};
use crate::agent_servers::{Desk as _, DeskEvent, Place, Running, Woken};
use crate::factory::maintainer::wake::{EVENT_LEAD, QUIET_LEAD};

fn server(desk: &Arc<FakeDesk>) -> Running {
    start("127.0.0.1:0".parse().unwrap(), desk.clone(), None).expect("server")
}

fn run<T>(work: impl std::future::Future<Output = T>) -> T {
    tauri::async_runtime::block_on(work)
}

/// The turn `id` that the comment `comment` started.
fn started_by(comment: &str, id: &str, discussion: &str, state: &str) -> AgentTurn {
    AgentTurn { trigger_comment_id: Some(comment.into()), ..turn(id, discussion, state, json!([])) }
}

/// Wait until `done` holds. The limit is for a test that fails alone.
fn wait_for(done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "it never came");
        std::thread::yield_now();
    }
}

// AGS-FR-EASV, AGS-FR-VRZA, AGS-FR-NFDQ, AGS-FR-RSBW, AGS-FR-OKXZ: a request that
// starts no run gets its status and adds no comment.
#[test]
fn a_wrong_request_is_refused_and_adds_no_comment() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    let url = |path: &str| format!("http://{}{path}", running.address);
    let token = format!("Bearer {}", running.token);
    let with_state = |state: Value| {
        let mut input = says("t", "Hi");
        input["state"] = state;
        input.to_string()
    };
    let good = says("t", "Hi").to_string();
    let large = format!("\"{}\"", "x".repeat(16 * 1024 * 1024));
    let client = reqwest013::Client::new();
    run(async {
        for (name, request, body, expected) in [
            ("no token", client.post(url("/agui")), good.clone(), 401),
            ("a wrong token", client.post(url("/agui")).bearer_auth("x"), good.clone(), 401),
            (
                "a browser",
                client
                    .post(url("/agui"))
                    .header("authorization", &token)
                    .header("origin", "http://a.example"),
                good.clone(),
                403,
            ),
            ("a path", client.post(url("/")).header("authorization", &token), good.clone(), 404),
            ("a method", client.put(url("/agui")).header("authorization", &token), good, 405),
            ("no json", client.post(url("/agui")).header("authorization", &token), "{".into(), 400),
            ("too large", client.post(url("/agui")).header("authorization", &token), large, 413),
            (
                "another project",
                client.post(url("/agui")).header("authorization", &token),
                with_state(json!({ "project": "/elsewhere" })),
                400,
            ),
            (
                "a relative project",
                client.post(url("/agui")).header("authorization", &token),
                with_state(json!({ "project": "work/demo" })),
                400,
            ),
            (
                "an unknown surface",
                client.post(url("/agui")).header("authorization", &token),
                with_state(json!({ "surface": "draft:d9" })),
                400,
            ),
        ] {
            let answer = request.body(body).send().await.expect("an answer");
            assert_eq!(answer.status().as_u16(), expected, "{name}");
            let reason: Value = serde_json::from_slice(&answer.bytes().await.unwrap()).unwrap();
            assert!(reason["error"].is_string(), "{name}");
        }
    });
    assert!(desk.posts.lock().unwrap().is_empty());
}

// AGS-FR-NLTB: the address file names the endpoint, and it goes with the server.
#[test]
fn the_address_file_names_the_endpoint() {
    let folder = tempfile::tempdir().unwrap();
    let address = "127.0.0.1:0".parse().unwrap();
    let running = start(address, FakeDesk::new(), Some(folder.path())).unwrap();
    let path = folder.path().join("agui-server.json");
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written["url"], format!("http://{}/agui", running.address));
    assert_eq!(written["token"], running.token);
    drop(running);
    assert!(!path.exists());
}

// AGS-FR-AODC, AGS-FR-IWYH, AGS-FR-AUJY, AGS-FR-XMBZ, AGS-FR-WKKJ, AGS-FR-JKEC: a
// message on the permanent thread goes to the Dashboard conversation. The client gets
// the text as it comes, and none of the older comments.
#[test]
fn a_message_streams_its_answer_from_the_permanent_conversation() {
    let desk = FakeDesk::new();
    desk.hold(discussion("floor", vec![from_author("a1", "Before"), from_agent("a2", "Yes")]));
    let running = server(&desk);
    run(async {
        let mut client = Reader::open(&running, &says("gerald", "Where are we?")).await;
        let first = client.until("CUSTOM").await;
        assert_eq!(types(&first), ["RUN_STARTED", "CUSTOM"]);
        assert_eq!(first[0]["protocolVersion"], "1.0");
        assert_eq!(first[1]["name"], "synthesis.discussion");
        assert_eq!(first[1]["value"], json!({ "id": "floor" }));
        wait_for(|| !desk.posts.lock().unwrap().is_empty());
        let posted = desk.posts.lock().unwrap()[0].clone();
        assert_eq!(posted, (Place::Floor, Some("floor".into()), "Where are we?".into()));
        desk.turn(started_by("c1", "t1", "floor", "running"));
        let batch = |number: u64, events: Value| {
            let batch = json!({
                "turnId": "t1", "discussionId": "floor", "number": number, "events": events,
            });
            desk.emit(DeskEvent::Live(serde_json::from_value(batch).unwrap()));
        };
        batch(
            0,
            json!([{ "type": "TEXT_MESSAGE_START", "messageId": "m1", "role": "assistant" },
                        { "type": "TEXT_MESSAGE_CONTENT", "messageId": "m1", "delta": "Two " }]),
        );
        // The text is with the client while the turn works.
        client.until("TEXT_MESSAGE_CONTENT").await;
        assert_eq!(client.shown.texts(), ["Where are we?", "Two "]);
        batch(
            1,
            json!([{ "type": "TEXT_MESSAGE_CONTENT", "messageId": "m1", "delta": "wait." },
                        { "type": "TEXT_MESSAGE_END", "messageId": "m1" }]),
        );
        let mut stands = desk.discussion("demo", "floor").unwrap();
        let answer = "Two wait.\n\n<spoken>Two.</spoken>";
        let answer = discussion("x", vec![from_agent("c2", answer)]).comments;
        stands.comments.extend(answer);
        desk.hold(stands);
        desk.turn(started_by("c1", "t1", "floor", "delivered"));
        let rest = client.rest().await;
        assert_eq!(types(&rest).last(), Some(&"RUN_FINISHED"));
        assert_eq!(client.shown.texts(), ["Where are we?", "Two wait."]);
    });
}

// AGS-FR-FEZP, AGS-FR-RSBW: a thread that a client made keeps one discussion for each
// surface, and the id of a discussion is a thread too.
#[test]
fn a_thread_keeps_its_discussions() {
    let desk = FakeDesk::new();
    *desk.turns.lock().unwrap() = Ok(Vec::new());
    desk.hold(discussion("old", vec![from_author("a1", "Before")]));
    let running = server(&desk);
    let on = |thread: &str, surface: Option<&str>, text: &str| {
        let mut input = says(thread, text);
        input["state"] = json!({ "project": "/work/demo", "surface": surface });
        input
    };
    run(async {
        for input in [
            on("mine", None, "one"),
            on("mine", Some("draft:d1"), "two"),
            on("mine", None, "three"),
            on("mine", Some("draft:d1"), "four"),
            on("old", Some("draft:d1"), "five"),
        ] {
            let events = Reader::open(&running, &input).await.rest().await;
            assert_eq!(types(&events), ["RUN_STARTED", "CUSTOM", "RUN_FINISHED"], "{input}");
        }
    });
    let posts = desk.posts.lock().unwrap();
    let own = posts[2].1.clone();
    assert!(own.as_ref().is_some_and(|id| id != "mine"), "the project gives the id");
    let draft = Place::Draft("d1".into());
    let expected = [
        (Place::Project, None, "one"),
        (draft.clone(), None, "two"),
        (Place::Project, own, "three"),
        (draft, Some("draft:d1".into()), "four"),
        (Place::Project, Some("old".into()), "five"),
    ]
    .map(|(place, id, text)| (place, id, text.to_string()));
    assert_eq!(*posts, expected);
}

// AGS-FR-THFK, AGS-FR-DZHF, AGS-FR-VKKQ: a question ends the run, and `resume` answers
// it with a comment. A post that is refused is an error of the run.
#[test]
fn a_question_is_answered_by_the_next_run() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    run(async {
        let mut client = Reader::open(&running, &says("gerald", "Plan it")).await;
        client.until("CUSTOM").await;
        wait_for(|| !desk.posts.lock().unwrap().is_empty());
        desk.turn(started_by("c1", "t1", "floor", "awaiting_reply"));
        let last = client.rest().await.pop().unwrap();
        assert_eq!(last["outcome"]["type"], "interrupt");
        let interrupt = &last["outcome"]["interrupts"][0];
        assert_eq!(interrupt["message"], "1. Which format?");
        *desk.turns.lock().unwrap() = Err("slot_agent_unavailable".into());
        let mut answer = says("gerald", "Plan it");
        answer["resume"] = json!([{
            "interruptId": interrupt["id"], "status": "resolved", "payload": "CSV",
        }]);
        let last = Reader::open(&running, &answer).await.rest().await.pop().unwrap();
        assert_eq!(last["type"], "RUN_ERROR");
        assert_eq!(last["code"], "slot_agent_unavailable");
    });
    assert_eq!(desk.posts.lock().unwrap()[1].2, "CSV");
}

// AGS-FR-SYSJ, AGS-FR-YIZT: a message joins the turn that runs. The end of a connection
// cancels the turns of its own message alone.
#[test]
fn a_client_that_goes_cancels_its_own_turn_alone() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    run(async {
        let mut first = Reader::open(&running, &says("gerald", "Start")).await;
        first.until("CUSTOM").await;
        wait_for(|| desk.posts.lock().unwrap().len() == 1);
        desk.turn(started_by("c1", "t1", "floor", "running"));
        // The second message steers the turn of the first one.
        let mut second = Reader::open(&running, &says("gerald", "Faster")).await;
        second.until("CUSTOM").await;
        wait_for(|| desk.posts.lock().unwrap().len() == 2);
        let calls =
            json!([{ "id": "k1", "tool": "recall", "activationSeq": 1, "state": "running" }]);
        let works = AgentTurn {
            trigger_comment_id: Some("c1".into()),
            ..turn("t1", "floor", "running", calls)
        };
        desk.turn(works.clone());
        second.until("TOOL_CALL_END").await;
        drop(second);
        let mut third = Reader::open(&running, &starts(json!({ "start": "watch" }))).await;
        third.until("CUSTOM").await;
        desk.turn(works);
        third.until("TOOL_CALL_END").await;
        drop(third);
        first.until("TOOL_CALL_END").await;
        drop(first);
    });
    wait_for(|| !desk.cancelled.lock().unwrap().is_empty());
    assert_eq!(*desk.cancelled.lock().unwrap(), ["t1"]);
}

// AGS-FR-GTBB: the history is one snapshot of the newest comments, with no opening line.
#[test]
fn the_history_is_a_snapshot() {
    let desk = FakeDesk::new();
    let mut comments: Vec<Value> =
        (0..60).map(|n| from_author(&format!("a{n}"), &format!("Text {n}"))).collect();
    comments.push(from_agent("b1", "Done. <spoken>Done.</spoken>"));
    desk.hold(discussion("floor", comments));
    let running = server(&desk);
    run(async {
        let mut client = Reader::open(&running, &starts(json!({ "start": "history" }))).await;
        let events = client.rest().await;
        assert_eq!(types(&events), ["RUN_STARTED", "CUSTOM", "MESSAGES_SNAPSHOT", "RUN_FINISHED"]);
        let texts = client.shown.texts();
        assert_eq!((texts.len(), texts[0].as_str(), texts[49].as_str()), (50, "Text 11", "Done."));
        assert_eq!(events[2]["messages"][49]["name"], "Gerald");
    });
    assert!(desk.posts.lock().unwrap().is_empty());
}

/// The comment of an event with nothing to do.
fn quiet() -> Value {
    let body = format!("{EVENT_LEAD}\n\n- It hangs.\n\n{QUIET_LEAD}It goes on.");
    let author = json!({ "kind": "agent", "agentId": "synthesis", "handle": "Synthesis" });
    json!({
        "id": "e1", "author": author, "body": body, "createdAt": "2026-01-01T00:00:00Z",
    })
}

// AGS-FR-QDVT, AGS-FR-RQZE: a watch ends with the turn that nobody asked for, or with
// an event that has nothing to do.
#[test]
fn a_watch_ends_with_the_next_work() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    run(async {
        let watch = starts(json!({ "start": "watch" }));
        let mut client = Reader::open(&running, &watch).await;
        client.until("CUSTOM").await;
        desk.turn(turn("t7", "other", "delivered", json!([])));
        desk.turn(started_by("e0", "t8", "floor", "running"));
        desk.hold(discussion("floor", vec![from_agent("b1", "I restarted it.")]));
        desk.turn(started_by("e0", "t8", "floor", "delivered"));
        client.until("RUN_FINISHED").await;
        assert_eq!(client.shown.texts(), ["I restarted it."]);

        let mut client = Reader::open(&running, &watch).await;
        client.until("CUSTOM").await;
        let stands = discussion("floor", vec![from_agent("b1", "I restarted it."), quiet()]);
        desk.emit(DeskEvent::Discussion(Box::new(stands)));
        let events = client.rest().await;
        let told = events.iter().find(|e| e["type"] == "CUSTOM").expect("the reason");
        assert_eq!(told["name"], "synthesis.quiet");
        assert_eq!(told["value"], json!({ "reason": "It goes on." }));
    });
}

// AGS-FR-NDVT, AGS-FR-RQZE, AGS-FR-DIJI: an event ends with its own turn, with nothing
// to do, or with its refusal. A turn that ended before says nothing about it.
#[test]
fn an_event_ends_with_what_it_started() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    let ask = |desk: &Arc<FakeDesk>, answer: fn(&FakeDesk) -> Result<Woken, String>| {
        *desk.on_event.lock().unwrap() = Box::new(move |desk, text| {
            assert_eq!(text, "It hangs.");
            answer(desk)
        });
        let input = starts(json!({ "start": "event", "text": "It hangs." }));
        run(async { Reader::open(&running, &input).await.rest().await })
    };
    let events = ask(&desk, |desk| {
        desk.turn(turn("t0", "floor", "failed", json!([])));
        desk.turn(turn("t1", "floor", "running", json!([])));
        desk.hold(discussion("floor", vec![from_agent("b1", "I look at it.")]));
        desk.turn(turn("t1", "floor", "delivered", json!([])));
        Ok(Woken::Turn("t1".into()))
    });
    assert!(events.iter().any(|e| e["delta"] == "I look at it."));
    assert_eq!(events.last().unwrap()["outcome"]["type"], "success");
    // The comment stands, and its event did not come.
    let events = ask(&desk, |desk| {
        desk.hold(discussion("floor", vec![from_agent("b1", "I look at it."), quiet()]));
        Ok(Woken::Nobody)
    });
    let names: Vec<&Value> =
        events.iter().filter(|e| e["type"] == "CUSTOM").map(|e| &e["name"]).collect();
    assert_eq!(names, ["synthesis.discussion", "synthesis.quiet"]);
    let events = ask(&desk, |_| Err("busy".into()));
    assert_eq!(events.last().unwrap()["code"], "busy");
}

fn dream(outcome: DreamOutcome) -> Dream {
    let record = DreamRecord {
        id: "d1".into(),
        started_at: "2026-01-01T00:00:00Z".into(),
        ended_at: "2026-01-01T00:01:00Z".into(),
        outcome,
        calls: 2,
        input_tokens: 10,
    };
    Dream { record, changes: Vec::new() }
}

// AGS-FR-ZXLT, AGS-FR-DIJI: a dream tells its calls and then its changes.
#[test]
fn a_dream_tells_its_calls_and_its_changes() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    for (answer, kind, detail) in [
        (Ok(DreamOutcome::Done), "RUN_FINISHED", json!({ "type": "success" })),
        (Ok(DreamOutcome::Stopped), "RUN_FINISHED", json!({ "type": "cancelled" })),
        (Ok(DreamOutcome::Failed), "RUN_ERROR", json!("dream_failed")),
        (Err("nothing_new"), "RUN_ERROR", json!("nothing_new")),
    ] {
        *desk.on_dream.lock().unwrap() = Box::new(move |_, observer| {
            for state in [ToolCallState::Running, ToolCallState::Done] {
                let (id, tool) = ("k1".into(), "remember".into());
                observer(DreamCall { id, tool, key_input: Some("One option".into()), state });
            }
            answer.map(dream).map_err(str::to_string)
        });
        let input = starts(json!({ "start": "dream" }));
        let events = run(async { Reader::open(&running, &input).await.rest().await });
        let last = events.last().unwrap();
        assert_eq!(last["type"], kind);
        assert_eq!(if kind == "RUN_ERROR" { &last["code"] } else { &last["outcome"] }, &detail);
        assert!(events.iter().any(|e| e["delta"] == r#"{"input":"One option"}"#));
        assert!(events.iter().any(|e| e["type"] == "TOOL_CALL_RESULT"));
        let told = events.iter().find(|e| e["name"] == "synthesis.dream");
        assert_eq!(
            told.map(|e| e["value"]["outcome"].clone()),
            answer.ok().map(|o| json!(o.as_str()))
        );
    }
}

// AGS-FR-YIZT: the end of the connection stops the dream that it started.
#[test]
fn a_client_that_goes_stops_its_dream() {
    let desk = FakeDesk::new();
    *desk.on_dream.lock().unwrap() = Box::new(|desk, observer| {
        let (id, tool) = ("k1".into(), "recall".into());
        observer(DreamCall { id, tool, key_input: None, state: ToolCallState::Running });
        wait_for(|| desk.dream_stops.load(Ordering::SeqCst) > 0);
        Ok(dream(DreamOutcome::Stopped))
    });
    let running = server(&desk);
    run(async {
        let mut client = Reader::open(&running, &starts(json!({ "start": "dream" }))).await;
        client.until("TOOL_CALL_END").await;
    });
    wait_for(|| desk.dream_stops.load(Ordering::SeqCst) == 1);
}

// AGS-FR-JVPO: the ninth client waits for no place, and a run that ended gives its place
// back.
#[test]
fn the_endpoint_holds_eight_clients() {
    let desk = FakeDesk::new();
    let running = server(&desk);
    run(async {
        let watch = starts(json!({ "start": "watch" }));
        let mut clients = Vec::new();
        for _ in 0..8 {
            clients.push(Reader::open(&running, &watch).await);
        }
        let request = reqwest013::Client::new().post(format!("http://{}/agui", running.address));
        assert!(request.body("{}").send().await.is_err());
        for client in &mut clients {
            client.until("CUSTOM").await;
        }
        desk.turn(turn("t1", "floor", "delivered", json!([])));
        for client in &mut clients {
            client.rest().await;
        }
    });
    let history = starts(json!({ "start": "history" }));
    let answers = || {
        run(async {
            let url = format!("http://{}/agui", running.address);
            let token = format!("Bearer {}", running.token);
            let request = reqwest013::Client::new().post(url).header("authorization", token);
            request.body(history.to_string()).send().await.is_ok_and(|a| a.status() == 200)
        })
    };
    wait_for(answers);
    run(async { post(&running, &history).await });
}
