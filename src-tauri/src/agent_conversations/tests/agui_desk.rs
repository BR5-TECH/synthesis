//! The desk of the AG-UI server on the application, with a scripted model
//! (`AGS-agui-server.md`). The protocol is tested in `crate::agent_servers::agui::tests`.

use serde_json::{json, Value};

use super::dreaming::{world, World};
use super::*;
use crate::agent_servers::agui::start;
use crate::agent_servers::agui::tests::{says, starts, types, Reader};
use crate::agent_servers::AppDesk;
use crate::tools::memory_tools::REMEMBER;

/// One run on a server of its own, as a client sees it after a restart. Answers the
/// events and the texts of the conversation.
fn ask(w: &World, input: &Value) -> (Vec<Value>, Vec<String>) {
    // A test holds one project with no scope, so its id is empty.
    let open = Box::new(|_: &str| Ok(String::new()));
    let desk = Arc::new(AppDesk::new(w.h.app.handle().clone(), Some(open)));
    let running = start("127.0.0.1:0".parse().unwrap(), desk, None).expect("server");
    let mut input = input.clone();
    input["state"] = json!({ "project": w.h.root().path() });
    tauri::async_runtime::block_on(async {
        let mut client = Reader::open(&running, &input).await;
        (client.rest().await, client.shown.texts())
    })
}

fn last(events: &[Value]) -> &Value {
    events.last().expect("an event")
}

fn detail<'e>(events: &'e [Value], name: &str) -> &'e Value {
    let of_name = |e: &&Value| e["name"] == format!("synthesis.{name}");
    &events.iter().find(of_name).unwrap_or_else(|| panic!("no {name} in {events:?}"))["value"]
}

// AGS-FR-AUJY, AGS-FR-WKKJ, AGS-FR-KYVA, AGS-FR-VFYD: a message reaches the one
// conversation of the project. The client sees the answer that is stored, and a client
// after a restart continues it.
#[test]
fn each_client_continues_the_one_conversation() {
    let w = world(vec![
        Ok(ScriptedReply::calls("recall", json!({ "query": "options" })).with_text("I look.")),
        Ok(ScriptedReply::answer("Two wait.").routed_by("x", 500)),
        Ok(ScriptedReply::answer("The first one.")),
    ]);
    let (events, texts) = ask(&w, &says("gerald", "Where are we?"));
    assert_eq!(detail(&events, "discussion")["id"], json!(w.thread.id));
    assert_eq!(texts, ["Where are we?", "Two wait."]);
    let kinds = types(&events);
    for kind in ["TEXT_MESSAGE_CONTENT", "TOOL_CALL_RESULT"] {
        assert!(kinds.contains(&kind), "{kind}: {kinds:?}");
    }
    assert!(events.iter().any(|e| e["delta"] == r#"{"input":"options"}"#));
    assert_eq!(last(&events)["outcome"], json!({ "type": "success" }));
    assert_eq!(last(&events)["usage"][0]["inputTokens"], 500);
    let (_, texts) = ask(&w, &says("gerald", "Which one first?"));
    assert_eq!(texts, ["Which one first?", "The first one."], "no older comment comes");
    let request = render_sections(&w.h.seam.requests().last().unwrap().0.input);
    let exchange = serde_json::to_string(w.h.seam.exchanges().last().unwrap()).unwrap();
    assert!(format!("{request}{exchange}").contains("Two wait."), "the agent has the history");
    let (_, texts) = ask(&w, &starts(json!({ "start": "history" })));
    assert_eq!(texts[texts.len() - 2..], ["Which one first?", "The first one."]);
}

// AGS-FR-THFK: the one question of `ask_user_comment` is a comment, and the run still
// waits for its answer.
#[test]
fn a_question_that_is_a_comment_ends_the_run_with_an_interrupt() {
    let ask_one = json!({ "question": said("CSV or JSON?") });
    let w = world(vec![Ok(ScriptedReply::calls("ask_user_comment", ask_one))]);
    let (events, texts) = ask(&w, &says("gerald", "Ask me."));
    let outcome = &last(&events)["outcome"];
    assert_eq!(outcome["type"], "interrupt", "{events:?}");
    let message = outcome["interrupts"][0]["message"].as_str().unwrap();
    assert!(message.starts_with("CSV or JSON?"), "{message}");
    assert_eq!(texts.last().unwrap(), message, "the client has it as a message too");
}

// AGS-FR-VINC, AGS-FR-ZXCG, AGS-FR-THFK, AUI-FR-RCFW: a report of the agent reaches
// the client from the store of the project, now and in the history, and nothing
// waits after it.
#[test]
fn a_report_reaches_the_client() {
    let report = json!({
        "message": said("Coverage is good."),
        "components": [
            { "id": "root", "component": "Document", "title": "Coverage", "source": "Good." }
        ],
    });
    let w = world(vec![Ok(ScriptedReply::calls("show_surface", report))]);
    let (events, texts) = ask(&w, &says("gerald", "Write a report."));
    assert_eq!(last(&events)["outcome"], json!({ "type": "success" }), "{events:?}");
    assert!(texts.last().unwrap().starts_with("Coverage is good."), "{texts:?}");
    let kinds = types(&events);
    let panel = kinds.iter().position(|kind| *kind == "ACTIVITY_SNAPSHOT").expect("the panel");
    assert!(kinds[..panel].contains(&"TEXT_MESSAGE_END"), "after its comment: {kinds:?}");
    let first = &events[panel]["content"]["a2ui_operations"][0]["createSurface"];
    assert_eq!(first["components"][0]["source"], "Good.");
    let (events, _) = ask(&w, &starts(json!({ "start": "history" })));
    let snapshot = events.iter().find(|e| e["type"] == "MESSAGES_SNAPSHOT").unwrap();
    assert_eq!(snapshot["messages"].as_array().unwrap().last().unwrap()["role"], "activity");
}

// AGS-FR-NDVT, AGS-FR-RQZE, MNT-FR-XHNT, MNT-FR-QUKN: a test event gets the triage. The
// turn that it starts can not touch a run.
#[test]
fn a_test_event_is_triaged_and_acts_on_nothing() {
    let event = starts(json!({ "start": "event", "text": "The run g1 makes no progress." }));
    let w = world(vec![
        Ok(ScriptedReply::unspoken(r#"{"act":false,"reason":"It goes on."}"#)),
        Ok(ScriptedReply::unspoken(r#"{"act":true,"reason":"It hangs."}"#)),
        Ok(ScriptedReply::calls(
            "message_run",
            json!({ "run_id": "g1", "text": "Go on.", "mode": "after_step" }),
        )),
        Ok(ScriptedReply::answer("I can do nothing here.")),
    ]);
    let (events, _) = ask(&w, &event);
    assert_eq!(detail(&events, "quiet")["reason"], "It goes on.");
    assert_eq!(last(&events)["type"], "RUN_FINISHED");
    assert_eq!(w.h.seam.call_count(), 1, "no turn");
    let (events, texts) = ask(&w, &event);
    assert_eq!(texts.last().unwrap(), "I can do nothing here.", "{events:?}");
    let exchange = serde_json::to_string(w.h.seam.exchanges().last().unwrap()).unwrap();
    assert!(exchange.contains("neither the author nor an event of the Factory started it"));
}

// DRM-FR-SUQD, DRM-FR-JPQZ, DRM-FR-LRRR, AGS-FR-ZXLT, AGS-FR-DIJI: a dream that was asked
// for waits for nothing, keeps its rules, and has its limits.
#[test]
fn a_dream_that_is_asked_for_starts_at_once() {
    let dream = starts(json!({ "start": "dream" }));
    let w = world(vec![]);
    // The marks of what was read count in seconds.
    let ago = |hours: i64| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
        crate::notes::format_rfc3339_utc(now.as_secs() as i64 - hours * 60 * 60)
    };
    let trial = r#"{"title":"Trial","state":"open"}"#;
    w.asks_at("And how many days for a trial?", &ago(2));
    w.answers_at("c2", "How many do you want?", trial, &ago(2));
    let turns = w.h.turns();
    turns.dreams.begin(turns.dreams.moves()).expect("another dream");
    let code = |events: &[Value]| last(events)["code"].as_str().unwrap_or_default().to_string();
    assert_eq!(code(&ask(&w, &dream).0), "busy");
    turns.dreams.over();
    let good = w.practice("one option, not three");
    w.h.seam.push(Ok(ScriptedReply::calls(REMEMBER, good)
        // The words of an agent are no evidence.
        .and_calls(REMEMBER, w.practice("Noted. Here is one."))
        .and_calls("end_dream", json!({ "next_in_hours": 100 }))));
    let (events, _) = ask(&w, &dream);
    assert_eq!(w.saved(), ["One option"]);
    let changes = &detail(&events, "dream")["changes"];
    assert_eq!(
        (&changes[0]["title"], changes.as_array().unwrap().len()),
        (&json!("One option"), 1)
    );
    let results: Vec<&Value> =
        events.iter().filter(|e| e["type"] == "TOOL_CALL_RESULT").map(|e| &e["content"]).collect();
    assert_eq!(results[..2], ["done", "failed"]);
    let material = render_sections(&w.h.seam.requests()[0].0.input);
    assert!(material.contains("a trial?"), "an open topic is material at once: {material}");

    // The next one is due in 100 hours, and it still starts where something is new.
    assert_eq!(code(&ask(&w, &dream).0), "nothing_new");
    w.asks_at("Ten.", &ago(1));
    w.answers_at("c3", "Ten days.", trial, &ago(1));
    w.h.seam.push(Ok(ScriptedReply::answer("Nothing to save.").routed_by("x", 299_000)));
    let (events, _) = ask(&w, &dream);
    assert_eq!(last(&events)["type"], "RUN_FINISHED", "{events:?}");
    w.asks_at("Or twelve.", &ago(0));
    w.answers_at("c4", "Twelve days.", trial, &ago(0));
    assert_eq!(code(&ask(&w, &dream).0), "day_limit");
    let mut settings = w.h.store().load_memory_settings().expect("settings");
    settings.review = false;
    w.h.store().save_memory_settings(settings).expect("settings");
    assert_eq!(code(&ask(&w, &dream).0), "memory_off");
}

// AGS-FR-NFDQ, AGS-FR-WKKJ: with no path, the one open project is used, and a scope of a
// project that is not open does not count. The preview of a turn reaches a server.
#[test]
fn the_desk_knows_the_one_open_project_and_the_live_text() {
    use crate::agent_servers::{Desk as _, DeskEvent};
    use crate::project_scope::ProjectScopes;
    let app = tauri::test::mock_app();
    app.manage(ProjectScopes::default());
    let desk = AppDesk::new(app.handle().clone(), None);
    let folder = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(folder.path()).unwrap();
    let scopes = app.state::<ProjectScopes>();
    assert!(desk.only_project().is_err(), "none");
    scopes.get::<ProjectState>("closed");
    assert!(desk.only_project().is_err(), "a scope with no project");
    let open = |id: &str| {
        let access = scopes.get::<crate::fs::FsAccessState>(id);
        access.install_for_worktree(&root).unwrap();
        scopes.get::<ProjectState>(id).set_root_with_access(root.clone(), access.get());
    };
    open("a");
    assert_eq!(desk.only_project().as_deref(), Ok("a"));
    open("b");
    assert!(desk.only_project().is_err(), "two");

    let mut events = desk.subscribe();
    let batch = json!({ "turnId": "t1", "discussionId": "d", "number": 0, "events": [
        { "type": "TEXT_MESSAGE_CONTENT", "messageId": "m", "delta": "Hi" },
    ] });
    tauri::Emitter::emit(app.handle(), super::super::LIVE_TEXT, batch).unwrap();
    assert!(matches!(events.try_recv(), Ok(DeskEvent::Live(batch)) if batch.events.len() == 1));
}
