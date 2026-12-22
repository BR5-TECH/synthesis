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
    let tools = MilestoneTools::new(None, Vec::new());
    let definitions = tools.definitions();
    let names: Vec<&str> = definitions.iter().map(|d| d["name"].as_str().unwrap()).collect();
    assert_eq!(names, [UPDATE_TOOL, READ_TOOL]);
    assert_eq!(
        definitions,
        MilestoneTools::new(None, Vec::new()).definitions(),
        "the same every time"
    );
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
    let tools = MilestoneTools::new(None, Vec::new());
    let read = data(tools.answer(READ_TOOL, json!({})).unwrap());
    assert_eq!(read, json!({ "revision": 0, "plan_change": null, "milestones": [], "now": null }));
    assert!(tools.take_snapshots().is_empty());
}

// MLT-FR-OGQX, MLT-FR-XXMM, MLT-FR-QXAY, MLT-FR-NDQH: an update replaces the
// whole list, answers the new state, and queues one snapshot in contract order.
#[test]
fn an_update_replaces_the_whole_list_and_queues_a_snapshot() {
    let tools = MilestoneTools::with_clock(None, Vec::new(), fixed);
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
        "since": "2026-12-21T10:00:00Z", "items": [] }])
    );
    assert_eq!(tools.state().milestones.len(), 1, "A and B are gone");
    let snapshots = tools.take_snapshots();
    assert_eq!(snapshots.len(), 2);
    assert_eq!(
        snapshots[1],
        r#"{"event":"milestones","schema":2,"revision":2,"plan_change":null,"milestones":[{"title":"C","status":"in_progress","since":"2026-12-21T10:00:00Z","items":[]}],"now":"Doing C"}"#
    );
    assert!(snapshots[0].ends_with(r#""now":null}"#), "{}", snapshots[0]);
}

// MLT-FR-WCYX: any number of milestones in progress, none included.
#[test]
fn any_number_of_milestones_can_be_in_progress() {
    let tools = MilestoneTools::new(None, Vec::new());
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
    let tools = MilestoneTools::with_clock(None, Vec::new(), ticking);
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
    let tools = MilestoneTools::with_clock(None, Vec::new(), ticking);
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
    let tools = MilestoneTools::new(None, Vec::new());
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
    let tools = MilestoneTools::new(None, Vec::new());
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

// MLT-FR-QXAY, MLT-FR-MHVS, EAC-FR-ZNBD: quotes and backslashes are kept and
// escaped, and the largest snapshot is below the bound of a milestone summary.
#[test]
fn the_largest_snapshot_fits_its_bound() {
    let ids: Vec<String> = (1..=MAX_ADDRESSES).map(|n| format!("R10.{}", 100 + n)).collect();
    let tools = MilestoneTools::new(None, ids.clone());
    let title = "\"\\".repeat(MAX_TITLE_CHARS / 2);
    let line = "\"".repeat(MAX_NOW_CHARS);
    let item = json!({ "title": title, "status": "in_progress", "addresses": ids });
    let full: Vec<Value> = (0..MAX_MILESTONES)
        .map(|at| {
            let count = if at < MAX_CALL_ITEMS / MAX_ITEMS { MAX_ITEMS } else { 0 };
            json!({ "title": title, "status": "in_progress", "items": vec![item.clone(); count] })
        })
        .collect();
    data(update(&tools, json!({ "milestones": full[1..], "now": line })));
    data(update(&tools, json!({ "milestones": full, "now": line, "plan_change": line })));
    let snapshot = tools.take_snapshots().remove(1);
    assert!(
        snapshot.chars().count() <= crate::tools::agent_exec::descriptor::LIMIT_MILESTONE_SUMMARY,
        "{}",
        snapshot.len()
    );
    let back = state_of_snapshot(&snapshot).expect("it reads back");
    assert_eq!(back, tools.state());
    assert_eq!(back.plan_change.as_deref(), Some(line.as_str()));
}

// GXD-FR-XEFV, MLT-FR-QXAY, MLT-FR-VPVS: a snapshot reads back as its state, a
// snapshot of schema 1 has no items and revision 0, and any other text, a later
// schema included, does not read.
#[test]
fn a_snapshot_reads_back_and_nothing_else_does() {
    let state = MilestoneState {
        revision: 3,
        plan_change: Some("Why.".into()),
        milestones: vec![Milestone {
            title: "A".into(),
            status: MilestoneStatus::Done,
            since: "2026-12-21T10:00:00Z".into(),
            items: vec![Item {
                title: "a".into(),
                status: MilestoneStatus::Skipped,
                since: "2026-12-21T09:00:00Z".into(),
                addresses: vec!["R1.1".into()],
            }],
        }],
        now: Some("n".into()),
    };
    assert_eq!(
        snapshot_of(&state),
        r#"{"event":"milestones","schema":2,"revision":3,"plan_change":"Why.","milestones":[{"title":"A","status":"done","since":"2026-12-21T10:00:00Z","items":[{"title":"a","status":"skipped","since":"2026-12-21T09:00:00Z","addresses":["R1.1"]}]}],"now":"n"}"#
    );
    assert_eq!(state_of_snapshot(&snapshot_of(&state)), Some(state));
    let first = r#"{"event":"milestones","milestones":[{"title":"A","status":"done","since":"2026-12-21T10:00:00Z"}],"now":null}"#;
    let old = state_of_snapshot(first).expect("schema 1 reads");
    assert_eq!((old.revision, old.plan_change), (0, None));
    assert!(old.milestones[0].items.is_empty());
    for other in [
        "",
        "not json",
        r#"{"event":"plan","milestones":["A"]}"#,
        r#"{"event":"start","index":1}"#,
        r#"{"event":"milestones","milestones":[],"now":null,"extra":1}"#,
        r#"{"event":"milestones","milestones":[{"title":"A","status":"late","since":"x"}],"now":null}"#,
        r#"{"event":"milestones","schema":3,"revision":1,"plan_change":null,"milestones":[],"now":null}"#,
    ] {
        assert_eq!(state_of_snapshot(other), None, "{other}");
    }
}

/// A milestone with items, each a title and a status.
fn with_items(title: &str, items: &[(&str, &str)]) -> Value {
    json!({ "title": title, "status": "pending", "items": list(items) })
}

/// The revision and the reason that one more call leaves.
fn revised(tools: &MilestoneTools, milestones: Value) -> (u32, Option<String>) {
    data(update(tools, json!({ "milestones": milestones, "plan_change": "Why" })));
    let state = tools.state();
    (state.revision, state.plan_change)
}

// MLT-FR-UIQI, MLT-FR-QJWS: the first change makes revision 1 with no reason. A
// new, renamed, reordered, or moved step raises the revision and keeps the
// reason. A status alone keeps the revision and clears the reason.
#[test]
fn the_revision_counts_the_changes_of_the_outline() {
    let tools = MilestoneTools::new(None, vec!["R1.1".into()]);
    let start =
        json!([with_items("A", &[("a", "pending"), ("b", "pending")]), with_items("B", &[])]);
    assert_eq!(revised(&tools, start), (1, None));
    let why = Some("Why".to_string());
    let a = |items: &[(&str, &str)]| json!([with_items("A", items), with_items("B", &[])]);
    assert_eq!(revised(&tools, a(&[("a", "done"), ("b", "pending")])), (1, None), "a status");
    assert_eq!(revised(&tools, a(&[("b", "pending"), ("a", "done")])), (2, why.clone()), "order");
    assert_eq!(revised(&tools, a(&[("b", "done"), ("a", "done")])), (2, None), "the reason goes");
    assert_eq!(revised(&tools, a(&[("c", "done"), ("a", "done")])), (3, why.clone()), "a new name");
    // The flat list of titles stays the same, and the outline does not.
    let moved = json!([with_items("A", &[("c", "done")]), with_items("B", &[("a", "done")])]);
    assert_eq!(revised(&tools, moved), (4, why), "a move to another milestone");
    let addressed = json!([
        { "title": "A", "status": "pending",
          "items": [{ "title": "c", "status": "done", "addresses": ["R1.1"] }] },
        with_items("B", &[("a", "done")])
    ]);
    assert_eq!(revised(&tools, addressed), (4, None), "an ID alone");
}

// MLT-FR-JMXC, MLT-FR-QJWS: a `plan_change` alone is no change, and an ID alone
// is one.
#[test]
fn a_plan_change_alone_changes_nothing() {
    let tools = MilestoneTools::new(None, vec!["R1.1".into()]);
    data(update(&tools, json!({ "milestones": [with_items("A", &[("a", "pending")])] })));
    data(update(
        &tools,
        json!({ "milestones": [with_items("A", &[("b", "pending")])], "plan_change": "First" }),
    ));
    tools.take_snapshots();
    let state = tools.state();
    let same = data(update(
        &tools,
        json!({ "milestones": [with_items("A", &[("b", "pending")])], "plan_change": "Second" }),
    ));
    assert_eq!(same["changed"], false);
    assert_eq!(tools.state(), state, "the first reason stands");
    assert!(tools.take_snapshots().is_empty());
    let item = json!({ "title": "b", "status": "pending", "addresses": ["R1.1"] });
    let named = json!([{ "title": "A", "status": "pending", "items": [item] }]);
    assert_eq!(data(update(&tools, json!({ "milestones": named })))["changed"], true);
}

// MLT-FR-VUBS, MLT-FR-ZTGY: an ID outside the launch, an ID twice, and any ID
// in a launch with none are refused with a message that names the place and the
// ID. A refused call changes nothing.
#[test]
fn an_id_outside_the_launch_is_refused() {
    let call = |addresses: Value| {
        json!({ "milestones": [
            with_items("A", &[]),
            { "title": "B", "status": "pending", "items": [
                { "title": "b", "status": "pending", "addresses": addresses }
            ] }
        ] })
    };
    let tools = MilestoneTools::new(None, vec!["R2.1".into(), "C1".into()]);
    data(update(&tools, call(json!(["C1", "R2.1"]))));
    tools.take_snapshots();
    let state = tools.state();
    assert_eq!(state.milestones[1].items[0].addresses, ["C1", "R2.1"], "in the order of the call");
    for (addresses, named) in
        [(json!(["R2.9"]), "R2.9"), (json!(["C1", "C1"]), "\"C1\" twice"), (json!([1]), "strings")]
    {
        let message = refusal(update(&tools, call(addresses)));
        assert!(message.contains("`milestones[1].items[0].addresses`"), "{message}");
        assert!(message.contains(named), "{message}");
    }
    assert_eq!(tools.state(), state);
    assert!(tools.take_snapshots().is_empty());
    let none = MilestoneTools::new(None, Vec::new());
    assert!(refusal(update(&none, call(json!(["R2.1"])))).contains("R2.1"));
    data(update(&none, call(json!([]))));
}

// MLT-FR-MHVS, MLT-FR-VJPU: the limits of the items, at the bound and over it.
#[test]
fn items_have_limits() {
    let ids: Vec<String> = (1..=9).map(|n| format!("R1.{n}")).collect();
    let tools = MilestoneTools::new(None, ids.clone());
    let many = |count: usize| -> Value {
        let items: Vec<Value> =
            (0..count).map(|n| json!({ "title": format!("i{n}"), "status": "done" })).collect();
        json!({ "title": "A", "status": "done", "items": items })
    };
    let one = |item: Value| json!({ "title": "A", "status": "done", "items": [item] });
    data(update(&tools, json!({ "milestones": vec![many(12); 5] })));
    data(update(
        &tools,
        json!({ "milestones": [one(json!({ "title": "  a \n b ", "status": "done",
            "addresses": ids[..8] }))] }),
    ));
    assert_eq!(tools.state().milestones[0].items[0].title, "a b");
    let over = [
        (json!([many(13)]), "milestones[0].items"),
        (json!([many(12), many(12), many(12), many(12), many(12), many(1)]), "milestones[5].items"),
        (
            json!([one(json!({ "title": "a", "status": "done", "addresses": ids }))]),
            "milestones[0].items[0].addresses",
        ),
        (json!([one(json!({ "title": " ", "status": "done" }))]), "milestones[0].items[0].title"),
        (json!([one(json!({ "title": "a", "status": "x" }))]), "milestones[0].items[0].status"),
        (
            json!([one(json!({ "title": "a", "status": "done", "since": "x" }))]),
            "milestones[0].items[0].since",
        ),
        (json!([{ "title": "A", "status": "done", "items": "a" }]), "milestones[0].items"),
    ];
    for (milestones, field) in over {
        let message = refusal(update(&tools, json!({ "milestones": milestones })));
        assert!(message.contains(&format!("`{field}`")), "{message}");
    }
}

// MLT-FR-UCJC: an item keeps its time with the same title and status in the
// same milestone, and takes the time of the call in every other case.
#[test]
fn an_item_keeps_its_time_inside_its_milestone() {
    let tools = MilestoneTools::with_clock(None, Vec::new(), ticking);
    let since = |at: usize, item: usize| tools.state().milestones[at].items[item].since.clone();
    let start = json!([with_items("A", &[("x", "pending"), ("y", "pending")])]);
    data(update(&tools, json!({ "milestones": start })));
    let (x, y) = (since(0, 0), since(0, 1));
    let next = json!([
        with_items("A", &[("x", "pending"), ("y", "done")]),
        with_items("B", &[("x", "pending")])
    ]);
    data(update(&tools, json!({ "milestones": next })));
    assert_eq!(since(0, 0), x, "nothing changed");
    assert_ne!(since(0, 1), y, "a new status");
    assert_ne!(since(1, 0), x, "the same title in another milestone");
    data(update(&tools, json!({ "milestones": [with_items("A2", &[("x", "pending")])] })));
    assert_ne!(since(0, 0), x, "a renamed milestone");
}

// MLT-FR-VPVS, MLT-FR-UIQI, MLT-FR-VUBS, EAC-FR-MGZO: a schema 1 seed goes to
// revision 1 at its first change. A seed can hold an ID that the launch does not
// have any more, and only a new call is held to the IDs.
#[test]
fn a_seed_of_an_earlier_launch_is_continued() {
    let first = r#"{"event":"milestones","milestones":[{"title":"A","status":"pending","since":"2026-12-21T09:00:00Z"}],"now":null}"#;
    let tools = MilestoneTools::new(state_of_snapshot(first), Vec::new());
    assert_eq!(revised(&tools, list(&[("A", "done")])), (1, None));

    let gone = r#"{"event":"milestones","schema":2,"revision":4,"plan_change":null,"milestones":[{"title":"A","status":"pending","since":"2026-12-21T09:00:00Z","items":[{"title":"a","status":"pending","since":"2026-12-21T09:00:00Z","addresses":["R1.1"]}]}],"now":null}"#;
    let tools = MilestoneTools::new(state_of_snapshot(gone), vec!["R1.2".into()]);
    let read = data(tools.answer(READ_TOOL, json!({})).unwrap());
    assert_eq!(read["milestones"][0]["items"][0]["addresses"], json!(["R1.1"]));
    let named = json!({ "title": "a", "status": "done", "addresses": ["R1.1"] });
    let call = json!({ "milestones": [{ "title": "A", "status": "pending", "items": [named] }] });
    assert!(refusal(update(&tools, call)).contains("R1.1"));
    assert_eq!(revised(&tools, json!([with_items("A", &[("a", "done")])])), (4, None));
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
            items: Vec::new(),
        }],
        ..MilestoneState::default()
    };
    let tools = MilestoneTools::with_clock(Some(seed), Vec::new(), fixed);
    data(update(&tools, json!({ "milestones": list(&[("A", "in_progress"), ("B", "pending")]) })));
    let state = tools.state();
    assert_eq!(state.milestones[0].since, "2026-12-21T09:00:00Z");
    assert_eq!(state.milestones[1].since, "2026-12-21T10:00:00Z");
}

// MLT-FR-TOBK, AME-FR-NWWL: a record of a call holds the tool, whether it was
// accepted, the numbers of milestones and items, and the revision, and no text
// and no ID.
#[test]
fn a_call_logs_counts_and_no_text() {
    let id = "R1.1-canary-5f1c";
    let tools = MilestoneTools::new(None, vec![id.to_string()]);
    let title = "Title-canary-5f1c";
    let now = "Now-canary-5f1c";
    let item = json!({ "title": title, "status": "done", "addresses": [id] });
    data(update(
        &tools,
        json!({ "milestones": [{ "title": title, "status": "pending", "items": [item] },
            { "title": "B", "status": "done" }], "now": now, "plan_change": now }),
    ));
    refusal(update(&tools, json!({ "milestones": list(&[(title, "late")]) })));
    let page = crate::logging::BUFFER
        .query(&crate::logging::LogFilter::default(), None, 20_000)
        .expect("query");
    let rendered = serde_json::to_string(&page.records).expect("records serialize");
    assert!(!rendered.contains("canary-5f1c"), "no text and no ID in a record");
    let calls: Vec<_> =
        page.records.iter().filter(|r| r.message == "milestone tool call").collect();
    assert!(
        calls.iter().any(|r| r.fields.get("milestones") == Some(&json!(2))
            && r.fields.get("tool") == Some(&json!(UPDATE_TOOL))
            && r.fields.get("items") == Some(&json!(1))
            && r.fields.get("revision") == Some(&json!(1))
            && r.fields.get("accepted") == Some(&json!(true))),
        "{calls:?}"
    );
    assert!(calls.iter().any(|r| r.fields.get("accepted") == Some(&json!(false))));
}
