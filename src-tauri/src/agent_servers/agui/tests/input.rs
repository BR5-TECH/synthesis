//! What a request asks for.

use serde_json::{json, Value};

use super::super::input::{parse, Start};
use super::{says, starts};

fn with(mut input: Value, more: Value) -> Value {
    for (name, value) in more.as_object().unwrap() {
        input[name] = value.clone();
    }
    input
}

// AGS-FR-XMBZ, AGS-FR-DZHF, AGS-FR-JKEC, AGS-FR-FNGI, AGS-FR-VRZA, AGS-FR-OKXZ: no
// request can accept, approve, or start a run of the Factory.
#[test]
fn a_request_starts_one_kind_of_run_or_is_refused() {
    let message = |text: &str| Some(Start::Message(text.into()));
    let resume = |entries: Value| with(says("t", "old"), json!({ "resume": entries }));
    let resolved =
        |payload: Value| json!({ "interruptId": "i", "status": "resolved", "payload": payload });
    let messages = |messages: Value| with(says("t", ""), json!({ "messages": messages }));
    let long = "x".repeat(2_001);
    let longest = "x".repeat(2_000);
    for (name, input, expected) in [
        ("a message", says("t", "Hello"), message("Hello")),
        (
            "the last message alone",
            messages(json!([
                { "id": "1", "role": "user", "content": "First" },
                { "id": "2", "role": "assistant", "content": "Yes" },
                { "id": "3", "role": "user", "content": [
                    { "type": "text", "text": "a" }, { "type": "text", "text": "b" },
                ] },
            ])),
            message("a\n\nb"),
        ),
        ("no message", messages(json!([])), None),
        ("an empty message", says("t", "  "), None),
        ("no user", messages(json!([{ "id": "1", "role": "assistant", "content": "x" }])), None),
        (
            "an image",
            messages(json!([{ "id": "1", "role": "user", "content": [{ "type": "image" }] }])),
            None,
        ),
        ("messages of a wrong type", messages(json!("x")), None),
        ("an answer", resume(json!([resolved(json!("Friday"))])), message("Friday")),
        ("a form", resume(json!([resolved(json!({ "day": 5 }))])), message("{\"day\":5}")),
        (
            "two answers",
            resume(json!([resolved(json!("a")), resolved(json!("b"))])),
            message("a\n\nb"),
        ),
        ("no entry is no resume", resume(json!([])), message("old")),
        (
            "an abandoned question",
            resume(json!([{ "interruptId": "i", "status": "cancelled" }])),
            None,
        ),
        ("a new field", with(says("t", "Hi"), json!({ "later": 1 })), message("Hi")),
        (
            "a newer client",
            with(says("t", "Hi"), json!({ "protocolVersion": "1.9" })),
            message("Hi"),
        ),
        ("another version", with(says("t", "Hi"), json!({ "protocolVersion": "2.0" })), None),
        ("no thread", says(" ", "Hi"), None),
        ("a state of a wrong type", with(says("t", "Hi"), json!({ "state": { "live": 1 } })), None),
        ("history", starts(json!({ "start": "history" })), Some(Start::History)),
        (
            "a start ignores the messages",
            with(
                starts(json!({ "start": "history" })),
                json!({ "messages": [{ "id": "1", "role": "assistant", "content": "x" }] }),
            ),
            Some(Start::History),
        ),
        ("watch", starts(json!({ "start": "watch" })), Some(Start::Watch)),
        ("dream", starts(json!({ "start": "dream" })), Some(Start::Dream)),
        (
            "an event",
            starts(json!({ "start": "event", "text": " It hangs. " })),
            Some(Start::Event("It hangs.".into())),
        ),
        ("an event with no text", starts(json!({ "start": "event" })), None),
        (
            "the longest event",
            starts(json!({ "start": "event", "text": longest })),
            Some(Start::Event(longest.clone())),
        ),
        ("a long event", starts(json!({ "start": "event", "text": long })), None),
        ("an unknown start", starts(json!({ "start": "merge" })), None),
        (
            "a start on another thread",
            with(starts(json!({ "start": "dream" })), json!({ "threadId": "t" })),
            None,
        ),
        (
            "a start and a resume",
            with(starts(json!({ "start": "dream" })), json!({ "resume": [resolved(json!("x"))] })),
            None,
        ),
        (
            "properties of another program",
            with(says("t", "Hi"), json!({ "forwardedProps": { "x": 1 } })),
            message("Hi"),
        ),
    ] {
        let parsed = parse(input.to_string().as_bytes());
        assert_eq!(parsed.map(|i| i.start).ok(), expected, "{name}");
    }
    assert!(parse(b"{ no json").is_err());
}

// AGS-FR-NFDQ, AGS-FR-TOKJ, AGS-FR-UIEP.
#[test]
fn the_state_selects_the_ground() {
    let plain = parse(says("t", "Hi").to_string().as_bytes()).unwrap();
    assert_eq!((plain.project, plain.surface, plain.live), (None, None, true));
    assert!(!plain.ignored);
    let state = json!({ "project": "/p", "surface": "map", "live": false, "count": 3 });
    let chosen = with(says("t", "Hi"), json!({ "state": state, "tools": [{ "name": "x" }] }));
    let chosen = parse(chosen.to_string().as_bytes()).unwrap();
    assert_eq!((chosen.project.as_deref(), chosen.surface.as_deref()), (Some("/p"), Some("map")));
    assert!(!chosen.live && chosen.ignored);
}
