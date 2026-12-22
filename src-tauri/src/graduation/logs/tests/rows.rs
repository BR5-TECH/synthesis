use serde_json::{json, Value};

use super::*;

/// A scope under construction. Each record is one second after the one before.
#[derive(Default)]
struct Log {
    records: Vec<Value>,
    turn: String,
}

impl Log {
    fn new() -> Self {
        Self { records: Vec::new(), turn: "t1".into() }
    }

    fn at(sequence: usize) -> String {
        format!("2026-12-21T10:{:02}:{:02}Z", sequence / 60, sequence % 60)
    }

    fn add(&mut self, kind: &str, more: Value) -> u64 {
        let sequence = self.records.len() + 1;
        let mut record = json!({
            "record_id": format!("r{sequence}"), "sequence": sequence, "at": Self::at(sequence),
            "channel": "stdout", "kind": kind, "summary": kind, "turn": self.turn,
        });
        record.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.records.push(record);
        sequence as u64
    }

    fn call(&mut self, id: &str, event: &str, more: Value) -> u64 {
        let mut call = json!({ "id": id, "event": event });
        call.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let kind = match event {
            "started" => "tool_call",
            "ended" => "tool_result",
            _ => "diagnostic",
        };
        self.add(kind, json!({ "call": call }))
    }

    fn start(&mut self, id: &str) -> u64 {
        self.call(id, "started", json!({ "tool": "Bash", "shell": true, "target": id }))
    }

    fn end(&mut self, id: &str, outcome: &str) -> u64 {
        self.call(id, "ended", json!({ "outcome": outcome }))
    }

    fn plan(&mut self, steps: &[(&str, &str)]) -> u64 {
        let since = Self::at(self.records.len() + 1);
        self.plan_since(&steps.iter().map(|(t, s)| (*t, *s, since.as_str())).collect::<Vec<_>>())
    }

    fn plan_since(&mut self, steps: &[(&str, &str, &str)]) -> u64 {
        let milestones: Vec<Value> = steps
            .iter()
            .map(|(title, status, since)| {
                json!({ "title": title, "status": status, "since": since, "items": [] })
            })
            .collect();
        let snapshot = json!({ "event": "milestones", "schema": 2, "revision": 1,
                               "plan_change": null, "milestones": milestones, "now": null });
        self.add("milestone", json!({ "summary": snapshot.to_string() }))
    }

    fn fold(&self, live: bool) -> Folded {
        fold(self.records.iter().map(|r| Source::deserialize(r).expect("a record")), live)
    }
}

fn outcomes(folded: &Folded) -> Vec<(&str, RowOutcome)> {
    folded
        .rows
        .iter()
        .filter_map(|row| row.call.as_ref())
        .map(|call| (call.target.as_deref().unwrap_or(""), call.outcome))
        .collect()
}

/// GRS-FR-DZFW, GRS-FR-QUOL: parallel calls that end in another order are one
/// row each, in the order in which they began.
#[test]
fn parallel_calls_join_by_their_id_and_not_by_their_order() {
    let mut log = Log::new();
    let a = log.start("a");
    log.start("b");
    log.end("b", "failed");
    let end = log.end("a", "ok");
    let folded = log.fold(true);
    assert_eq!(outcomes(&folded), [("a", RowOutcome::Finished), ("b", RowOutcome::Failed)]);
    let row = &folded.rows[0];
    assert_eq!((row.sequence, row.updated_sequence), (a, end));
    let call = row.call.as_ref().expect("a call");
    assert_eq!(call.ended_at.as_deref(), Some(Log::at(end as usize).as_str()));
}

/// GRS-FR-QUOL: an ID that a later turn uses again is another call.
#[test]
fn an_id_joins_inside_its_own_turn() {
    let mut log = Log::new();
    log.start("item_1");
    log.end("item_1", "failed");
    log.turn = "t2".into();
    log.start("item_1");
    let folded = log.fold(true);
    assert_eq!(
        outcomes(&folded),
        [("item_1", RowOutcome::Failed), ("item_1", RowOutcome::Running)]
    );
}

/// GRS-FR-QUOL: an end with no start is a row of its own: a whole call where it
/// states one, and an event where it does not.
#[test]
fn an_end_with_no_start_is_a_row_of_its_own() {
    let mut log = Log::new();
    log.end("lost", "failed");
    log.call(
        "whole",
        "ended",
        json!({ "tool": "Edit", "target": "whole", "outcome": "ok", "exit_code": 0 }),
    );
    let folded = log.fold(true);
    assert_eq!(folded.rows[0].row_type, RowType::Event);
    assert_eq!(outcomes(&folded), [("whole", RowOutcome::Ok)]);
    assert_eq!(
        folded.rows[1].call.as_ref().unwrap().ended_at.as_deref(),
        Some(Log::at(2).as_str())
    );
}

/// GRS-FR-EUHL: the first answer of a call in the background ends nothing, and
/// its settled record does. A settled record of another call changes nothing.
#[test]
fn a_background_call_ends_when_it_settles() {
    let mut log = Log::new();
    log.start("agent");
    log.call("agent", "backgrounded", json!({}));
    log.end("agent", "ok");
    assert_eq!(outcomes(&log.fold(true)), [("agent", RowOutcome::Running)]);
    log.start("plain");
    log.end("plain", "failed");
    log.call("plain", "settled", json!({ "outcome": "ok" }));
    let settled = log.call("agent", "settled", json!({ "outcome": "stopped" }));
    let folded = log.fold(true);
    assert_eq!(outcomes(&folded), [("agent", RowOutcome::Stopped), ("plain", RowOutcome::Failed)]);
    assert_eq!(folded.rows[0].updated_sequence, settled);
    let protocol = folded.rows.iter().filter(|r| r.row_type == RowType::Protocol).count();
    assert_eq!(protocol, 3, "each notice of the CLI stays a protocol event");
}

/// GRS-FR-EUHL: a call that moves to the background after its answer runs again,
/// and the answer that says so is no row of its own.
#[test]
fn an_answer_that_moves_a_call_to_the_background_is_part_of_it() {
    let mut log = Log::new();
    log.start("a");
    log.add("tool_result", json!({ "call": { "id": "a", "event": "backgrounded" } }));
    let folded = log.fold(true);
    assert_eq!(folded.rows.len(), 1);
    assert_eq!(outcomes(&folded), [("a", RowOutcome::Running)]);
}

/// GRS-FR-CVXF: a call without a result runs only while its turn goes on.
#[test]
fn a_call_without_a_result_ends_with_its_turn() {
    let mut log = Log::new();
    log.start("a");
    assert_eq!(outcomes(&log.fold(true)), [("a", RowOutcome::Running)]);
    assert_eq!(outcomes(&log.fold(false)), [("a", RowOutcome::NoResult)], "the run rests");

    // The end that the CLI reports is not the end of the execution.
    log.add("finished", json!({}));
    assert_eq!(outcomes(&log.fold(true)), [("a", RowOutcome::Running)]);
    let end = log.add("finished", json!({ "channel": "executor" }));
    let ended = log.fold(true);
    assert_eq!(outcomes(&ended), [("a", RowOutcome::NoResult)]);
    assert_eq!(ended.rows[0].updated_sequence, end, "a follower reads the row again");

    let mut log = Log::new();
    log.start("a");
    log.turn = "t2".into();
    log.add("message", json!({}));
    assert_eq!(outcomes(&log.fold(true)), [("a", RowOutcome::NoResult)], "another turn began");
}

/// GRS-FR-VIUD: what counts as a protocol event.
#[test]
fn the_protocol_events_are_told_apart() {
    let mut log = Log::new();
    for kind in ["diagnostic", "usage", "started", "message", "error", "retry", "finished"] {
        log.add(kind, json!({}));
    }
    log.add("message", json!({ "summary": " " }));
    log.call("m", "started", json!({ "tool": "MCP", "protocol": true }));
    let types: Vec<_> = log.fold(true).rows.iter().map(|row| row.row_type).collect();
    use RowType::*;
    assert_eq!(
        types,
        [Protocol, Protocol, Protocol, Message, Event, Event, Event, Protocol, Protocol]
    );
}

/// GRS-FR-BZBG: a subagent's rows belong to its call, which counts them and
/// changes with each. A call of a subagent can have a subagent too.
#[test]
fn the_rows_of_a_subagent_belong_to_its_call() {
    let mut log = Log::new();
    log.plan(&[("One", "in_progress")]);
    log.start("agent");
    log.plan(&[("One", "done"), ("Two", "in_progress")]);
    let parent = json!({ "parent_call_id": "agent" });
    log.add("message", parent.clone());
    log.add("diagnostic", parent.clone());
    let mut nested = json!({ "call": { "id": "inner", "event": "started", "tool": "Agent" } });
    nested.as_object_mut().unwrap().extend(parent.as_object().unwrap().clone());
    log.add("tool_call", nested);
    let last = log.add("message", json!({ "parent_call_id": "inner" }));
    log.add("message", json!({ "parent_call_id": "unknown" }));
    let folded = log.fold(true);
    let agent = &folded.rows[0];
    assert_eq!(agent.call.as_ref().unwrap().child_count, 2, "a protocol event is not counted");
    assert_eq!(agent.updated_sequence, last, "a change deep below reaches the top");
    assert_eq!(folded.rows[1].parent, Some(0));
    assert_eq!(folded.steps[folded.rows[1].step.unwrap()].title, "One", "the step of its call");
    let orphan = folded.rows.last().unwrap();
    assert_eq!((orphan.parent, orphan.step), (None, Some(1)));
}

/// GRS-FR-UAXV: the step that owns a row: the one in progress that started
/// last, and the last one that was where none is.
#[test]
fn a_row_belongs_to_the_step_that_started_last() {
    let mut log = Log::new();
    log.add("message", json!({}));
    log.plan(&[("One", "pending")]);
    log.add("message", json!({}));
    let (early, late) = (Log::at(5), Log::at(9));
    log.plan_since(&[("One", "in_progress", &late), ("Two", "in_progress", &early)]);
    log.add("message", json!({}));
    log.plan(&[("One", "done"), ("Two", "done")]);
    log.add("message", json!({}));
    let folded = log.fold(true);
    let steps: Vec<_> = folded.rows.iter().map(|row| row.step).collect();
    assert_eq!(steps, [None, None, Some(0), Some(0)]);
}

/// GRS-FR-NBJD: the time of a step is the sum of its times in progress, and it
/// stops where the turn stops.
#[test]
fn the_time_of_a_step_is_the_time_it_was_in_progress() {
    let mut log = Log::new();
    log.plan_since(&[("One", "in_progress", &Log::at(10))]);
    log.plan_since(&[("One", "done", &Log::at(40))]);
    log.plan_since(&[("One", "in_progress", &Log::at(60))]);
    log.records.push(json!({ "sequence": 4, "at": Log::at(70), "kind": "message", "summary": "x", "turn": "t1" }));
    let live = &log.fold(true).steps[0];
    assert_eq!(
        (live.duration_ms, live.active_since.as_deref()),
        (30_000, Some(Log::at(60).as_str()))
    );
    let ended = &log.fold(false).steps[0];
    assert_eq!((ended.duration_ms, ended.active_since.as_deref()), (40_000, None));
}

/// GRS-FR-NBJD: a step that the plan no longer holds is dropped, and it comes
/// back as the same step.
#[test]
fn a_step_that_leaves_the_plan_is_dropped() {
    let mut log = Log::new();
    log.plan(&[("One", "in_progress"), ("Two", "pending")]);
    log.plan(&[("Two", "in_progress")]);
    let folded = log.fold(true);
    assert!(folded.steps[0].dropped && folded.steps[0].duration_ms == 1000);
    assert_eq!(folded.plan, [1]);
    log.plan(&[("One", "in_progress"), ("Two", "done")]);
    let folded = log.fold(true);
    assert!(!folded.steps[0].dropped);
    assert_eq!(folded.steps.len(), 2);
}

/// GRS-FR-TWLF: a log of an older build gives one row for each record, and no
/// call is guessed from the order of the records.
#[test]
fn an_older_log_reads_as_plain_rows() {
    let records = [("message", "Reading"), ("tool_call", "Bash(ls)"), ("tool_result", "← ok")];
    let records = records.iter().enumerate().map(|(at, (kind, summary))| {
        let line =
            json!({ "sequence": at + 1, "at": Log::at(at), "kind": kind, "summary": summary });
        Source::deserialize(&line).expect("a record")
    });
    let folded = fold(records, false);
    let read: Vec<_> = folded.rows.iter().map(|r| (r.row_type, r.text.as_str())).collect();
    assert_eq!(
        read,
        [(RowType::Message, "Reading"), (RowType::Event, "Bash(ls)"), (RowType::Event, "← ok")]
    );
}

/// GRS-FR-XLMB: what a row says about its detail.
#[test]
fn a_row_says_whether_its_detail_was_kept() {
    let mut log = Log::new();
    let kept = json!({ "offset": 0, "length": 9 });
    let lost = json!({ "not_kept": true });
    let with = |id: &str, event: &str, detail: Option<&Value>| {
        let mut record = json!({ "call": { "id": id, "event": event, "tool": "Bash" } });
        if event == "ended" {
            record["call"]["tool"] = Value::Null;
        }
        if let Some(detail) = detail {
            record["detail"] = detail.clone();
        }
        record
    };
    log.add("tool_call", with("a", "started", Some(&kept)));
    log.add("tool_result", with("a", "ended", Some(&lost)));
    log.add("tool_call", with("b", "started", Some(&lost)));
    log.add("tool_call", with("c", "started", None));
    let folded = log.fold(true);
    let states: Vec<_> =
        folded.rows.iter().map(|row| row.call.as_ref().unwrap().detail_state()).collect();
    assert_eq!(states, ["kept", "not_kept", "none"]);
}

/// GRS-FR-NBJD: a step is active only while a turn runs, so the time between
/// two turns belongs to no step. The next turn states the old start of the step.
#[test]
fn the_time_between_two_turns_belongs_to_no_step() {
    let mut log = Log::new();
    let since = Log::at(1);
    log.plan_since(&[("One", "in_progress", &since)]);
    log.records[0]["at"] = json!(Log::at(1));
    log.add("finished", json!({ "channel": "executor", "at": Log::at(11) }));
    let rest = &log.fold(false).steps[0];
    assert_eq!((rest.duration_ms, rest.active_since.is_none()), (10_000, true));

    log.turn = "t2".into();
    log.add("started", json!({ "at": Log::at(600) }));
    log.plan_since(&[("One", "in_progress", &since)]);
    log.records.last_mut().unwrap()["at"] = json!(Log::at(605));
    let on = log.fold(true);
    assert_eq!(on.steps[0].duration_ms, 10_000);
    assert_eq!(on.steps[0].active_since.as_deref(), Some(Log::at(600).as_str()));
    log.plan_since(&[("One", "done", &Log::at(620))]);
    assert_eq!(log.fold(true).steps[0].duration_ms, 30_000);
}

/// GRS-FR-NBJD: the end of a turn that was never recorded is its last record.
#[test]
fn a_turn_that_stopped_without_an_end_stops_its_steps_at_its_last_record() {
    let mut log = Log::new();
    log.plan_since(&[("One", "in_progress", &Log::at(1))]);
    log.add("message", json!({ "at": Log::at(5) }));
    log.turn = "t2".into();
    log.add("message", json!({ "at": Log::at(900) }));
    let step = &log.fold(true).steps[0];
    assert_eq!(
        (step.duration_ms, step.active_since.as_deref()),
        (4_000, Some(Log::at(900).as_str()))
    );
}

/// GRS-FR-UAXV: two entries of a plan with one title are one step, which is in
/// progress where one of them is.
#[test]
fn entries_with_one_title_are_one_step() {
    let mut log = Log::new();
    log.plan(&[("Test", "in_progress"), ("Test", "pending"), ("Ship", "pending")]);
    log.add("message", json!({}));
    let folded = log.fold(true);
    assert_eq!(folded.plan, [0, 1]);
    assert_eq!(folded.steps[0].status, MilestoneStatus::InProgress);
    assert_eq!(folded.rows[0].step, Some(0));
}

/// GRS-FR-BZBG, GRS-FR-VIUD: a call of the protocol inside a subagent is not
/// counted, because no list shows it.
#[test]
fn a_protocol_call_of_a_subagent_is_not_counted() {
    let mut log = Log::new();
    log.start("agent");
    let call = json!({ "id": "s", "event": "started", "tool": "ToolSearch", "protocol": true });
    log.add("tool_call", json!({ "parent_call_id": "agent", "call": call }));
    let folded = log.fold(true);
    assert_eq!(folded.rows[1].row_type, RowType::Protocol);
    assert_eq!(folded.rows[0].call.as_ref().unwrap().child_count, 0);
}

/// GRS-FR-CVXF, GRS-FR-ENAT: a call of a subagent that is closed with its turn
/// changes the call it stands under, which is what a follower reads.
#[test]
fn a_closed_call_of_a_subagent_changes_its_parent() {
    let mut log = Log::new();
    log.start("agent");
    let call = json!({ "id": "inner", "event": "started", "tool": "Bash" });
    log.add("tool_call", json!({ "parent_call_id": "agent", "call": call }));
    log.end("agent", "ok");
    let end = log.add("finished", json!({ "channel": "executor" }));
    let folded = log.fold(true);
    assert_eq!(folded.rows[1].call.as_ref().unwrap().outcome, RowOutcome::NoResult);
    assert_eq!((folded.rows[0].updated_sequence, folded.rows[1].updated_sequence), (end, end));
}
