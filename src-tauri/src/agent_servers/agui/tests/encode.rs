//! What a client has after the events of a run.

use serde_json::{json, Value};

use super::super::encode::{Encoder, Said};
use super::super::input::parse;
use super::{says, types, Shown};
use crate::agent_servers::fake_desk::panel;
use crate::agent_servers::{Outcome, ToolState};
use crate::agui_events::{Event, LiveBatch};
use crate::comments::AnswerUsage;

/// An encoder with its client.
struct Pair {
    encoder: Encoder,
    shown: Shown,
    events: Vec<Value>,
}

fn pair(live: bool) -> Pair {
    let mut input = says("t", "Ask");
    input["state"] = json!({ "live": live });
    let mut encoder = Encoder::new(&parse(input.to_string().as_bytes()).unwrap());
    encoder.name_turn("t1", "Gerald");
    Pair { encoder, shown: Shown::of(&input), events: Vec::new() }
}

impl Pair {
    fn read(&mut self, events: Vec<Event>) {
        for event in events {
            let event = serde_json::to_value(event).unwrap();
            self.shown.take(&event);
            self.events.push(event);
        }
    }

    /// One batch of the turn `t1`, from the wire form of its events.
    fn live(&mut self, number: u64, events: Value) {
        let batch: LiveBatch = serde_json::from_value(json!({
            "turnId": "t1", "discussionId": "d", "number": number, "events": events,
        }))
        .unwrap();
        let events = self.encoder.live(&batch);
        self.read(events);
    }

    fn stored(&mut self, id: &str, agent: &str, text: &str) {
        let usage = Some(AnswerUsage { input: 100, cached_input: 90, output: 7 });
        let said = Said { id, agent, model: Some("m"), text, usage };
        let events = self.encoder.comment(said);
        self.read(events);
    }

    fn finish(&mut self, outcome: Outcome) -> Value {
        let events = self.encoder.finish(&outcome);
        self.read(events);
        self.events.last().unwrap().clone()
    }
}

fn text(id: &str, text: &str) -> Value {
    json!([
        { "type": "TEXT_MESSAGE_START", "messageId": id, "role": "assistant" },
        { "type": "TEXT_MESSAGE_CONTENT", "messageId": id, "delta": text },
    ])
}

fn end(id: &str) -> Value {
    json!([{ "type": "TEXT_MESSAGE_END", "messageId": id }])
}

fn aside() -> Value {
    json!([{ "type": "MESSAGES_SNAPSHOT", "messages": [] }])
}

// AGS-FR-WKKJ, AGS-FR-GVTZ, AGS-FR-BJMH, AGS-FR-TOKJ: whatever the preview did, the
// client ends with its own message and the stored comment.
#[test]
fn the_client_ends_with_the_stored_comment() {
    type Work = fn(&mut Pair);
    let rows: [(&str, bool, Work, usize); 8] = [
        (
            "the preview is the comment",
            true,
            |p| {
                p.live(0, text("m1", "Yes."));
                p.live(1, end("m1"));
            },
            0,
        ),
        (
            "the comment comes before the end of the preview",
            true,
            |p| {
                p.live(0, text("m1", "Yes."));
            },
            0,
        ),
        (
            "text was set aside",
            true,
            |p| {
                p.live(0, text("m1", "I look."));
                p.live(1, end("m1"));
                p.live(2, aside());
                p.live(3, text("m2", "Yes."));
            },
            1,
        ),
        ("the comment differs", true, |p| p.live(0, text("m1", "Yes, but")), 1),
        (
            "a batch is missing",
            true,
            |p| {
                p.live(0, text("m1", "Ye"));
                p.live(
                    2,
                    json!([{ "type": "TEXT_MESSAGE_CONTENT", "messageId": "m1", "delta": "." }]),
                );
            },
            1,
        ),
        ("the run joined late", true, |p| p.live(4, text("m1", "Yes.")), 0),
        ("no preview", true, |_| {}, 0),
        (
            "a client with no live text",
            false,
            |p| {
                p.live(0, text("m1", "I look."));
                p.live(1, aside());
            },
            0,
        ),
    ];
    for (name, live, work, snapshots) in rows {
        let mut p = pair(live);
        work(&mut p);
        p.stored("c1", "Gerald", "Yes.\n");
        // A batch after the stored comment changes nothing that stays.
        p.live(9, text("m9", "Late"));
        let last = p.finish(Outcome::EndTurn);
        assert_eq!(p.shown.texts(), ["Ask", "Yes."], "{name}");
        assert_eq!(last["outcome"], json!({ "type": "success" }), "{name}");
        let count = types(&p.events).iter().filter(|t| **t == "MESSAGES_SNAPSHOT").count();
        assert_eq!(count, snapshots, "{name}");
    }
}

// AGS-FR-WKKJ: the comment of one agent leaves the preview of another one.
#[test]
fn a_comment_touches_the_preview_of_its_agent_alone() {
    let mut p = pair(true);
    p.live(0, text("m1", "I think"));
    p.stored("c1", "arch", "No.");
    assert_eq!(p.shown.texts(), ["Ask", "I think", "No."]);
    assert_eq!(p.shown.0[1]["name"], "Gerald");
    p.stored("c2", "Gerald", "I agree.");
    assert_eq!(p.shown.texts(), ["Ask", "No.", "I agree."]);
}

// AGS-FR-KYVA, AGS-FR-BJMH: a call has its arguments and one result, and a snapshot
// keeps both.
#[test]
fn a_tool_call_is_told_one_time_and_stays() {
    let mut p = pair(true);
    for state in [ToolState::Running, ToolState::Running, ToolState::Done, ToolState::Done] {
        let events = p.encoder.tool("k1", "recall", Some("export"), state);
        p.read(events);
    }
    let events = p.encoder.tool("k2", "list_tasks", None, ToolState::Running);
    p.read(events);
    p.live(0, text("m1", "Hm"));
    p.live(1, end("m1"));
    p.live(2, aside());
    p.finish(Outcome::Cancelled);
    let calls = ["TOOL_CALL_START", "TOOL_CALL_ARGS", "TOOL_CALL_END"];
    let of_tools: Vec<&str> =
        types(&p.events).into_iter().filter(|t| t.starts_with("TOOL")).collect();
    let expected = [&calls[..], &["TOOL_CALL_RESULT"], &calls[..], &["TOOL_CALL_RESULT"]].concat();
    assert_eq!(of_tools, expected);
    assert_eq!(p.events[1]["delta"], r#"{"input":"export"}"#);
    let results: Vec<&Value> = p
        .events
        .iter()
        .filter(|e| e["type"] == "TOOL_CALL_RESULT")
        .map(|e| &e["content"])
        .collect();
    assert_eq!(results, ["done", "failed"]);
    let ids: Vec<&Value> = p.shown.0.iter().map(|m| &m["id"]).collect();
    assert_eq!(ids, ["u1", "k1", "k1-r", "k2"], "the snapshot of the text");
}

// AGS-FR-ZXCG: text that is set aside after a panel leaves the panel.
#[test]
fn a_snapshot_keeps_the_panels() {
    let mut p = pair(true);
    p.stored("c1", "arch", "Look.");
    let event = p.encoder.panel(&panel("s1"));
    p.read(vec![event]);
    p.live(0, text("m1", "Hm"));
    p.live(1, end("m1"));
    p.live(2, aside());
    let kept: Vec<_> = p.shown.0.iter().map(|m| (&m["id"], &m["role"])).collect();
    assert_eq!(
        kept[1..],
        [(&json!("c1"), &json!("assistant")), (&json!("s1"), &json!("activity"))]
    );
}

// AGS-FR-OKNG, AGS-FR-THFK, AGS-FR-VFYD, AGS-FR-IWYH, AGS-FR-VKKQ.
#[test]
fn the_last_event_says_how_the_run_ended() {
    let mut p = pair(true);
    p.stored("c1", "Gerald", "Yes.");
    let last = p.finish(Outcome::EndTurn);
    assert_eq!((&last["threadId"], &last["runId"]), (&json!("t"), &json!("r1")));
    let usage = json!([{
        "model": "m", "inputTokens": 100, "cachedInputTokens": 90, "outputTokens": 7,
    }]);
    assert_eq!(last["usage"], usage);

    let mut p = pair(true);
    p.encoder.waits("t1:waiting", "Which day?");
    let last = p.finish(Outcome::EndTurn);
    assert_eq!(last["outcome"]["type"], "interrupt");
    assert_eq!(last["outcome"]["interrupts"][0]["message"], "Which day?");

    let mut p = pair(true);
    p.live(0, text("m1", "Half"));
    assert_eq!(p.finish(Outcome::Cancelled)["outcome"], json!({ "type": "cancelled" }));
    assert_eq!(p.shown.texts(), ["Ask"]);
    let last = pair(true).finish(Outcome::Failed("unreachable".into()));
    assert_eq!((&last["type"], &last["code"]), (&json!("RUN_ERROR"), &json!("unreachable")));
}
