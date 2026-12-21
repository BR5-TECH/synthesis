//! MLT-milestone-tool.md: the two tools, their state, and the snapshot.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

use super::*;

static TICK: AtomicU64 = AtomicU64::new(0);

/// A clock that moves one second at each read, so `since` shows which call
/// set it.
fn ticking() -> String {
    let at = TICK.fetch_add(1, Ordering::SeqCst);
    crate::notes::format_rfc3339_utc(1_800_000_000 + at as i64)
}

fn fixed() -> String {
    "2026-12-21T10:00:00Z".to_string()
}

fn update(tools: &MilestoneTools, arguments: Value) -> ToolAnswer {
    tools.answer(UPDATE_TOOL, arguments).expect("a tool of the set")
}

fn data(answer: ToolAnswer) -> Value {
    match answer {
        ToolAnswer::Data(value) => value,
        ToolAnswer::Refused(message) => panic!("refused: {message}"),
    }
}

fn refusal(answer: ToolAnswer) -> String {
    match answer {
        ToolAnswer::Refused(message) => message,
        ToolAnswer::Data(value) => panic!("accepted: {value}"),
    }
}

fn list(items: &[(&str, &str)]) -> Value {
    Value::Array(items.iter().map(|(t, s)| json!({ "title": t, "status": s })).collect())
}

// MLT-FR-VEYF: two tools with fixed names, descriptions, and schemas.
#[test]
fn the_tool_set_is_two_fixed_tools() {
    let tools = MilestoneTools::new(None);
    let definitions = tools.definitions();
    let names: Vec<&str> = definitions.iter().map(|d| d["name"].as_str().unwrap()).collect();
    assert_eq!(names, [UPDATE_TOOL, READ_TOOL]);
    assert_eq!(definitions, MilestoneTools::new(None).definitions(), "the same every time");
    let schema = &definitions[0]["inputSchema"];
    assert_eq!(schema["properties"]["milestones"]["maxItems"], MAX_MILESTONES);
    assert_eq!(
        schema["properties"]["milestones"]["items"]["properties"]["status"]["enum"],
        json!(["pending", "in_progress", "done", "skipped"])
    );
    assert!(definitions[0]["description"].as_str().unwrap().contains("whole milestone list"));
    assert!(tools.answer("other", json!({})).is_none(), "no other tool is served");
}

// MLT-FR-TARN, MLT-FR-FTBN: a launch with no seed starts empty, and a read
// changes nothing and records nothing.
#[test]
fn a_launch_without_a_seed_starts_empty() {
    let tools = MilestoneTools::new(None);
    let read = data(tools.answer(READ_TOOL, json!({})).unwrap());
    assert_eq!(read, json!({ "milestones": [], "now": null }));
    assert!(tools.take_snapshots().is_empty());
}

// MLT-FR-OGQX, MLT-FR-XXMM, MLT-FR-QXAY, MLT-FR-NDQH: an update replaces the
// whole list, answers the new state, and queues one snapshot in contract order.
#[test]
fn an_update_replaces_the_whole_list_and_queues_a_snapshot() {
    let tools = MilestoneTools::with_clock(None, fixed);
    let first =
        data(update(&tools, json!({ "milestones": list(&[("A", "done"), ("B", "pending")]) })));
    assert_eq!(first["changed"], true);
    let second = data(update(
        &tools,
        json!({ "milestones": list(&[("C", "in_progress")]), "now": "Doing C" }),
    ));
    assert_eq!(
        second["milestones"],
        json!([{ "title": "C", "status": "in_progress",
        "since": "2026-12-21T10:00:00Z" }])
    );
    assert_eq!(tools.state().milestones.len(), 1, "A and B are gone");
    let snapshots = tools.take_snapshots();
    assert_eq!(snapshots.len(), 2);
    assert_eq!(
        snapshots[1],
        r#"{"event":"milestones","milestones":[{"title":"C","status":"in_progress","since":"2026-12-21T10:00:00Z"}],"now":"Doing C"}"#
    );
    assert!(snapshots[0].ends_with(r#""now":null}"#), "{}", snapshots[0]);
}

// MLT-FR-WCYX: any number of milestones in progress, none included.
#[test]
fn any_number_of_milestones_can_be_in_progress() {
    let tools = MilestoneTools::new(None);
    data(update(
        &tools,
        json!({ "milestones": list(&[("A", "in_progress"), ("B", "in_progress")]) }),
    ));
    data(update(&tools, json!({ "milestones": list(&[("A", "skipped"), ("B", "done")]) })));
    assert_eq!(tools.state().milestones[0].status, MilestoneStatus::Skipped);
}

// MLT-FR-WKVE: a milestone keeps its `since` while its title and status stay,
// and takes the time of the call when either changes.
#[test]
fn since_is_kept_while_title_and_status_stay() {
    let tools = MilestoneTools::with_clock(None, ticking);
    data(update(&tools, json!({ "milestones": list(&[("A", "in_progress"), ("B", "pending")]) })));
    let before = tools.state();
    data(update(
        &tools,
        json!({ "milestones": list(&[("A", "in_progress"), ("B", "in_progress")]), "now": "x" }),
    ));
    let after = tools.state();
    assert_eq!(after.milestones[0].since, before.milestones[0].since, "A did not change");
    assert_ne!(after.milestones[1].since, before.milestones[1].since, "B changed status");
    data(update(&tools, json!({ "milestones": list(&[("A renamed", "in_progress")]) })));
    assert_ne!(tools.state().milestones[0].since, after.milestones[0].since, "a new title");
}

// MLT-FR-JMXC: an update equal to the state, after normalization, changes
// nothing and records nothing.
#[test]
fn an_unchanged_update_records_nothing() {
    let tools = MilestoneTools::with_clock(None, ticking);
    data(update(
        &tools,
        json!({ "milestones": list(&[("Read  the spec", "pending")]), "now": "a" }),
    ));
    tools.take_snapshots();
    let state = tools.state();
    let same = data(update(
        &tools,
        json!({ "milestones": list(&[(" Read the spec ", "pending")]), "now": " a " }),
    ));
    assert_eq!(same["changed"], false);
    assert!(tools.take_snapshots().is_empty());
    assert_eq!(tools.state(), state);
    let other =
        data(update(&tools, json!({ "milestones": list(&[("Read the spec", "pending")]) })));
    assert_eq!(other["changed"], true, "a `now` that goes is a change");
}

// MLT-FR-VJPU: titles and `now` are trimmed and their white space collapsed; a
// blank `now` is no `now`.
#[test]
fn text_is_normalized() {
    let tools = MilestoneTools::new(None);
    data(update(
        &tools,
        json!({ "milestones": list(&[("  Map\tthe \n code  ", "pending")]), "now": "   " }),
    ));
    let state = tools.state();
    assert_eq!(state.milestones[0].title, "Map the code");
    assert_eq!(state.now, None);
    data(update(&tools, json!({ "milestones": list(&[("A", "done")]), "now": null })));
    assert_eq!(tools.state().now, None);
}

// MLT-FR-ZTGY, MLT-FR-WCYX, MLT-FR-VJPU: a call outside the rules is refused,
// names the field, and changes nothing.
#[test]
fn a_call_outside_the_rules_is_refused_and_changes_nothing() {
    let tools = MilestoneTools::new(None);
    data(update(&tools, json!({ "milestones": list(&[("Keep", "pending")]) })));
    tools.take_snapshots();
    let long = "x".repeat(MAX_TITLE_CHARS + 1);
    let thirty_one: Vec<(String, &str)> =
        (0..=MAX_MILESTONES).map(|i| (format!("M{i}"), "pending")).collect();
    let thirty_one =
        Value::Array(thirty_one.iter().map(|(t, s)| json!({ "title": t, "status": s })).collect());
    for (arguments, field) in [
        (json!("text"), "arguments"),
        (json!({}), "milestones"),
        (json!({ "milestones": "A" }), "milestones"),
        (json!({ "milestones": [] }), "milestones"),
        (json!({ "milestones": thirty_one }), "milestones"),
        (json!({ "milestones": list(&[("A", "pending")]), "extra": 1 }), "extra"),
        (json!({ "milestones": ["A"] }), "milestones[0]"),
        (json!({ "milestones": [{ "title": "A" }] }), "milestones[0].status"),
        (json!({ "milestones": [{ "status": "done" }] }), "milestones[0].title"),
        (json!({ "milestones": [{ "title": 1, "status": "done" }] }), "milestones[0].title"),
        (json!({ "milestones": list(&[("A", "started")]) }), "milestones[0].status"),
        (json!({ "milestones": [{ "title": "A", "status": "done", "x": 1 }] }), "milestones[0].x"),
        (json!({ "milestones": list(&[("  ", "done")]) }), "milestones[0].title"),
        (json!({ "milestones": list(&[(long.as_str(), "done")]) }), "milestones[0].title"),
        (json!({ "milestones": list(&[("A\u{7}", "done")]) }), "milestones[0].title"),
        (json!({ "milestones": list(&[("A", "done")]), "now": 5 }), "now"),
        (
            json!({ "milestones": list(&[("A", "done")]), "now": "y".repeat(MAX_NOW_CHARS + 1) }),
            "now",
        ),
    ] {
        let message = refusal(update(&tools, arguments.clone()));
        assert!(message.contains(&format!("`{field}`")), "{arguments}: {message}");
    }
    assert_eq!(tools.state().milestones[0].title, "Keep");
    assert!(tools.take_snapshots().is_empty(), "a refused call records nothing");
    // The bounds themselves are allowed.
    let at_bound = Value::Array(
        (0..MAX_MILESTONES)
            .map(|i| json!({ "title": format!("{i:03}{}", "x".repeat(MAX_TITLE_CHARS - 3)), "status": "pending" }))
            .collect(),
    );
    data(update(&tools, json!({ "milestones": at_bound, "now": "y".repeat(MAX_NOW_CHARS) })));
    let state = tools.state();
    assert_eq!(state.milestones.len(), MAX_MILESTONES);
    assert!(state.milestones.iter().all(|m| m.title.chars().count() == MAX_TITLE_CHARS));
    assert_eq!(state.now.map(|n| n.chars().count()), Some(MAX_NOW_CHARS));
}

// MLT-FR-QXAY, EAC-FR-ZNBD: quotes and backslashes are kept and escaped, and the
// largest snapshot is below the bound of a milestone summary.
#[test]
fn the_largest_snapshot_fits_its_bound() {
    let tools = MilestoneTools::new(None);
    let title = "\"\\".repeat(MAX_TITLE_CHARS / 2);
    let items: Vec<Value> =
        (0..MAX_MILESTONES).map(|_| json!({ "title": title, "status": "in_progress" })).collect();
    data(update(&tools, json!({ "milestones": items, "now": "\"".repeat(MAX_NOW_CHARS) })));
    let snapshot = tools.take_snapshots().remove(0);
    assert!(
        snapshot.chars().count() <= crate::tools::agent_exec::descriptor::LIMIT_MILESTONE_SUMMARY,
        "{}",
        snapshot.len()
    );
    let back = state_of_snapshot(&snapshot).expect("it reads back");
    assert_eq!(back.milestones[0].title, title);
}

// GXD-FR-XEFV, MLT-FR-QXAY: a snapshot reads back as its state, and any other
// text does not.
#[test]
fn a_snapshot_reads_back_and_nothing_else_does() {
    let state = MilestoneState {
        milestones: vec![Milestone {
            title: "A".into(),
            status: MilestoneStatus::Done,
            since: "2026-12-21T10:00:00Z".into(),
        }],
        now: Some("n".into()),
    };
    assert_eq!(state_of_snapshot(&snapshot_of(&state)), Some(state));
    for other in [
        "",
        "not json",
        r#"{"event":"plan","milestones":["A"]}"#,
        r#"{"event":"start","index":1}"#,
        r#"{"event":"milestones","milestones":[],"now":null,"extra":1}"#,
        r#"{"event":"milestones","milestones":[{"title":"A","status":"late","since":"x"}],"now":null}"#,
    ] {
        assert_eq!(state_of_snapshot(other), None, "{other}");
    }
}

// MLT-FR-TARN, EAC-FR-MGZO: a seed is the starting state, and an update keeps
// the `since` of a seeded milestone that did not change.
#[test]
fn a_seed_is_the_starting_state() {
    let seed = MilestoneState {
        milestones: vec![Milestone {
            title: "A".into(),
            status: MilestoneStatus::InProgress,
            since: "2026-12-21T09:00:00Z".into(),
        }],
        now: None,
    };
    let tools = MilestoneTools::with_clock(Some(seed), fixed);
    data(update(&tools, json!({ "milestones": list(&[("A", "in_progress"), ("B", "pending")]) })));
    let state = tools.state();
    assert_eq!(state.milestones[0].since, "2026-12-21T09:00:00Z");
    assert_eq!(state.milestones[1].since, "2026-12-21T10:00:00Z");
}

// MLT-FR-TOBK, AME-FR-NWWL: a record of a call holds the tool, whether it was
// accepted, and the number of milestones, and no title and no `now` line.
#[test]
fn a_call_logs_counts_and_no_text() {
    let tools = MilestoneTools::new(None);
    let title = "Title-canary-5f1c";
    let now = "Now-canary-5f1c";
    data(update(
        &tools,
        json!({ "milestones": list(&[(title, "pending"), ("B", "done")]), "now": now }),
    ));
    refusal(update(&tools, json!({ "milestones": list(&[(title, "late")]) })));
    let page = crate::logging::BUFFER
        .query(&crate::logging::LogFilter::default(), None, 20_000)
        .expect("query");
    let rendered = serde_json::to_string(&page.records).expect("records serialize");
    assert!(!rendered.contains("canary-5f1c"), "no title or now line in a record");
    let calls: Vec<_> =
        page.records.iter().filter(|r| r.message == "milestone tool call").collect();
    assert!(
        calls.iter().any(|r| r.fields.get("milestones") == Some(&json!(2))
            && r.fields.get("accepted") == Some(&json!(true))),
        "{calls:?}"
    );
    assert!(calls.iter().any(|r| r.fields.get("accepted") == Some(&json!(false))));
}
