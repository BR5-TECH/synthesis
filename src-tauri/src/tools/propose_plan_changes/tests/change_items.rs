//! PPT-FR-JCPZ: the plan item of a `new_change` row.

use super::*;

// PPT-FR-QCTM, PPT-FR-JCPZ: a `new_change` row names the feature or the open
// task that it is a change request of, by number or by item id. Another item, an
// item that is not in the plan is refused.
#[test]
fn a_new_change_names_the_item_that_it_belongs_to() {
    let f = Fixture::new();
    let named = |parent: Value| {
        let mut row = draft("a");
        row["parent_issue"] = parent;
        row
    };
    for (parent, id) in
        [(json!(2), Some("issue-2")), (json!("issue-3"), Some("issue-3")), (json!(null), None)]
    {
        f.rows(json!([named(parent.clone())])).unwrap();
        let proposal = f.proposals().pop().unwrap();
        let RowFields::NewDraft(fields) = &proposal.rows[0].fields else { panic!("a draft row") };
        assert_eq!(fields.item.as_ref().map(|i| i.id.as_str()), id, "{parent}");
        assert!(fields.item.as_ref().is_none_or(|i| !i.name.is_empty()), "{parent}");
        f.decide_all();
    }
    for (parent, code) in [(json!(1), "no_change_request_here"), (json!(999), "not_a_plan_issue")] {
        assert_eq!(refused(f.rows(json!([named(parent.clone())]))).code, code, "{parent}");
    }
    // A task that has a change request takes no second one.
    let root = f.plan.h.root();
    let linked = crate::drafts::create_draft_impl(&root, Some("Linked"), None).unwrap().draft.id;
    crate::factory::orchestrator::ops_publish::attach_change_request(
        &f.plan.app(),
        &crate::logging::BUFFER,
        &crate::factory::orchestrator::effects::LiveEffects,
        "issue-3",
        &linked,
    )
    .unwrap();
    assert_eq!(refused(f.rows(json!([named(json!(3))]))).code, "no_change_request_here");
}

// PPT-FR-WFCQ, PPT-FR-XVUJ, MPR-FR-SDHR: a package is the row of a new feature
// with the changes that name it, or the row of a new defect with its one change.
// A change that names a later row, a row that makes neither, or a plan item
// beside the row is refused, and so is a second change or an order of a defect.
#[test]
fn a_new_change_names_the_row_of_new_work() {
    let f = Fixture::new();
    let feature = || {
        let mut row = create("f", "New feature");
        row["type"] = json!("Feature");
        row
    };
    let change = |key: &str, more: Value| {
        let mut row = draft(key);
        row["parent_row"] = json!("f");
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        row
    };
    let of_type = |name: &str| {
        let mut row = create("f", "Other work");
        row["type"] = json!(name);
        row
    };
    let defect = || of_type("Bug");
    let second = json!([defect(), change("a", json!({})), change("b", json!({}))]);
    for (name, rows, code) in [
        ("a later row", json!([change("a", json!({})), feature()]), "bad_parent_row"),
        ("a task", json!([of_type("Task"), change("a", json!({}))]), "bad_parent_row"),
        ("a second change", second, "one_change_for_a_defect"),
        (
            "an order",
            json!([defect(), change("a", json!({ "after": [3] }))]),
            "one_change_for_a_defect",
        ),
        ("both", json!([feature(), change("a", json!({ "parent_issue": 2 }))]), "bad_rows"),
    ] {
        assert_eq!(refused(f.rows(rows)).code, code, "{name}");
    }
    f.rows(json!([feature(), change("a", json!({})), change("b", json!({ "after": ["a"] }))]))
        .unwrap();
    let proposal = f.proposals().pop().unwrap();
    for row in &proposal.rows[1..] {
        let RowFields::NewDraft(fields) = &row.fields else { panic!("a draft row") };
        assert_eq!((fields.parent_row.as_deref(), &fields.item), (Some("f"), &None));
        assert_eq!(row.blocked_by.as_ref().map(|b| b.row_key.as_str()), Some("f"));
    }
    // The change of a defect that the author rejected leaves its place.
    let f = Fixture::new();
    f.rows(json!([defect(), change("a", json!({}))])).unwrap();
    let thread = f.proposals().pop().unwrap();
    let add = || json!([{ "action": "add", "key": "b", "row": change("b", json!({})) }]);
    assert_eq!(refused(f.updates(add())).code, "one_change_for_a_defect");
    crate::map_plan::reject_row(&f.plan.app(), &thread.discussion_id, &thread.id, "a").unwrap();
    f.updates(add()).unwrap();
}

/// An unpublished change request of the feature `issue-2`.
fn open_change(f: &Fixture, name: &str) -> String {
    open_change_with(f, name, "Old.\n")
}

fn open_change_with(f: &Fixture, name: &str, prompt: &str) -> String {
    let root = f.plan.h.root();
    let made = crate::drafts::create_draft_impl(&root, Some(name), None).unwrap();
    let id = made.draft.id;
    crate::drafts::save_draft_file_impl(&root, &id, &made.file, prompt).unwrap();
    crate::factory::orchestrator::ops_publish::attach_change_request(
        &f.plan.app(),
        &crate::logging::BUFFER,
        &crate::factory::orchestrator::effects::LiveEffects,
        "issue-2",
        &id,
    )
    .unwrap();
    id
}

// PPT-FR-IOEE: a new task under a feature is refused, for a feature of the plan
// and for a feature row of the same call. The author can ask for a ticket
// alone. A task under another item passes. A row whose Type says no kind
// is a ticket too.
#[test]
fn a_task_of_a_feature_needs_a_change_request() {
    let f = Fixture::new();
    let plan_item = |key: &str, more: Value| {
        let mut row = create(key, "Task");
        row["type"] = json!("Task");
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        row
    };
    let mut feature = create("f", "New feature");
    feature["type"] = json!("Feature");
    let code = "task_needs_change_request";
    let under_plan = f.rows(json!([plan_item("a", json!({ "parent_issue": 2 }))]));
    assert_eq!(refused(under_plan).code, code);
    let under_row = f.rows(json!([feature, plan_item("a", json!({ "parent_row": "f" }))]));
    assert_eq!(refused(under_row).code, code);
    let untyped = json!({ "key": "a", "op": "create_issue", "title": "T", "parent_issue": 2 });
    assert_eq!(refused(f.rows(json!([untyped]))).code, code);
    f.rows(json!([
        plan_item("a", json!({ "parent_issue": 2, "ticket_only": true })),
        plan_item("b", json!({ "parent_issue": 1 })),
        plan_item("c", json!({})),
    ]))
    .unwrap();
}

// PPT-FR-PMQL, PPT-FR-PGIA, PPT-FR-UTGK, PPT-FR-WSPA: the rows that rework the
// set record what they change, with the values before, and the order names rows,
// change requests, and tasks.
#[test]
fn the_change_requests_of_a_feature_can_be_reworked() {
    let f = Fixture::new();
    let (a, b) = (open_change(&f, "A"), open_change(&f, "B"));
    crate::factory::orchestrator::ops_publish::set_change_request_order(
        &f.plan.app(),
        &crate::logging::BUFFER,
        &crate::factory::orchestrator::effects::LiveEffects,
        &a,
        vec![b.clone(), "issue-3".to_string()],
    )
    .unwrap();
    let mut new = draft("n");
    new["parent_issue"] = json!(2);
    new["after"] = json!(["m", b.clone(), 3]);
    f.rows(json!([
        { "key": "m", "op": "modify_change", "change": a, "name": "A", "body": "New.\n", "after": [] },
        { "key": "d", "op": "drop_change", "change": b },
        new,
    ]))
    .unwrap();
    let proposal = f.proposals().pop().unwrap();
    let m = serde_json::to_value(&proposal.rows[0]).unwrap();
    assert_eq!((&m["kind"], &m["fields"]["draftId"]), (&json!("modify_draft"), &json!(a)));
    assert_eq!(m["fields"]["item"]["id"], json!("issue-2"));
    // The name is the same, so it is no change. An empty list removes the order.
    let plan_item =
        &f.plan.h.fake.lock().issues.iter().find(|i| i.number == 3).unwrap().title.clone();
    let order = json!([{ "draft": b, "name": "B" }, { "item": "issue-3", "name": plan_item }]);
    let expected = json!([
        { "field": "body", "before": "Old.\n", "after": "New.\n" },
        { "field": "after", "before": order, "after": [] },
    ]);
    assert_eq!(m["fields"]["changes"], expected);
    let RowFields::DropDraft(d) = &proposal.rows[1].fields else { panic!("a dropped row") };
    assert_eq!((d.draft_id.as_str(), d.name.as_str()), (b.as_str(), "B"));
    let wire = serde_json::to_value(&proposal.rows[2]).unwrap();
    assert_eq!(wire["fields"]["after"][0], json!({ "row": "m" }));
    assert_eq!(wire["fields"]["after"][1], json!({ "draft": b, "name": "B" }));
    assert_eq!(wire["fields"]["after"][2]["item"], json!("issue-3"));
    assert_eq!(wire["fields"]["item"]["kind"], json!("feature"));
}

// PPT-FR-PGIA, PPT-FR-UTGK, PPT-FR-GEYG, PPT-FR-WSPA: what a change row cannot
// say.
#[test]
fn a_bad_rework_is_refused() {
    let f = Fixture::new();
    let a = open_change(&f, "A");
    let modify = |key: &str, more: Value| {
        let mut row = json!({ "key": key, "op": "modify_change", "change": a });
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        row
    };
    let drop = json!({ "key": "d", "op": "drop_change", "change": a });
    let mut stray = drop.clone();
    stray["name"] = json!("X");
    let mut of_issue = create("i", "Issue");
    of_issue["after"] = json!(["a"]);
    for (name, rows, code) in [
        (
            "another draft",
            json!([modify("m", json!({ "change": "d-x", "name": "X" }))]),
            "not_an_open_change_request",
        ),
        (
            "a drop of another draft",
            json!([{ "key": "d", "op": "drop_change", "change": "d-x" }]),
            "not_an_open_change_request",
        ),
        ("nothing", json!([modify("m", json!({}))]), "no_change"),
        ("the same values", json!([modify("m", json!({ "name": "A", "after": [] }))]), "no_change"),
        ("a blank prompt", json!([modify("m", json!({ "body": " " }))]), "blank_body"),
        ("itself", json!([modify("m", json!({ "after": ["m"] }))]), "bad_order"),
        ("its own draft", json!([modify("m", json!({ "after": [a] }))]), "bad_order"),
        ("a feature", json!([modify("m", json!({ "after": [2] }))]), "bad_order"),
        ("twice", json!([modify("m", json!({ "name": "X" })), drop]), "bad_rows"),
        ("a stray field", json!([stray]), "bad_rows"),
        ("an order of an issue", json!([of_issue]), "bad_rows"),
    ] {
        assert_eq!(refused(f.rows(rows)).code, code, "{name}");
    }
}

// PPT-FR-CAGU, PPT-FR-ELJI: a broken diagram of a prompt is refused in one
// line, for a new change, a changed one, and an update. A diagram that the
// change request holds already is not.
#[test]
fn a_prompt_with_a_broken_diagram_is_refused() {
    let f = Fixture::new();
    let fence = |line: &str| format!("```mermaid\nsequenceDiagram\n  {line}\n```\n");
    let (own, broken) = (fence("A->>: hi ->>"), fence("B->>: no ->>"));
    let a = open_change_with(&f, "A", &own);
    let modify =
        |body: String| json!({ "key": "m", "op": "modify_change", "change": a, "body": body });
    let mut new = draft("n");
    new["body"] = json!(broken);

    for (name, rows, place) in [
        (
            "a new change",
            json!([draft("x"), new]),
            "Row 2: a diagram in `body` does not draw. - Diagram 1 of 1 ",
        ),
        (
            "a changed one",
            json!([modify(format!("{own}\n{broken}"))]),
            "Row 1: a diagram in `body` does not draw. - Diagram 2 of 2 ",
        ),
    ] {
        let refusal = refused(f.rows(rows));
        assert_eq!((refusal.code, refusal.retryable), ("broken_diagram", true), "{name}");
        assert!(refusal.message.starts_with(place), "{name}: {}", refusal.message);
        assert_eq!(refusal.message.lines().count(), 1, "{name}");
    }
    let both = refused(f.rows(json!([new, { "key": "b", "op": "new_change", "name": "n" }])));
    assert_eq!((both.code, rows::refused_count(&both)), ("rows_refused", 2));
    assert!(f.proposals().is_empty());

    // The body of an issue row is not checked.
    let mut issue = create("i", "Issue");
    issue["body"] = json!(broken);
    f.rows(json!([issue, draft("n"), modify(format!("More.\n\n{own}"))])).unwrap();
    let change = json!([{ "action": "change", "key": "n", "row": new }]);
    let refusal = refused(f.updates(change));
    assert_eq!(refusal.code, "broken_diagram");
    assert!(refusal.message.starts_with("Update 1 of 1: "), "{}", refusal.message);
}

// PPT-FR-NSTR: in a discussion of a feature, a `new_change` row with no
// `parent_issue` records the feature of the discussion.
#[test]
fn a_new_change_in_a_discussion_of_a_feature_belongs_to_it() {
    use crate::comments::{DiscussionTarget, FactorySurface};
    let f = Fixture::new();
    for surface in [FactorySurface::Feature, FactorySurface::ChangeRequest] {
        let target = DiscussionTarget::Factory { surface, subject: Some("issue-2".into()) };
        let thread = crate::comments::open_discussion_unchecked(
            &f.plan.store(),
            &target,
            None,
            "@planner plan it".into(),
            Vec::new(),
            &Participant::synthesis(),
            "2026-01-01T00:00:00Z",
        )
        .unwrap();
        let origin = crate::agent_conversations::ConversationOrigin::of(&thread);
        let id = origin.discussion_id().to_string();
        run(&f.tool_for(origin), json!({ "rationale": RATIONALE, "rows": [draft("a")] })).unwrap();
        let proposals = crate::map_plan::proposals_in(&f.plan.store(), &id);
        let RowFields::NewDraft(fields) = &proposals[0].rows[0].fields else { panic!("a draft") };
        let item = fields.item.clone().unwrap();
        assert_eq!((item.id.as_str(), item.kind.as_deref()), ("issue-2", Some("feature")));
    }
}

// PPT-FR-GEYG, PPT-FR-IOEE, PPT-FR-WSPA, PPT-FR-KOTV: an update is checked against
// the rows that the open proposal keeps.
#[test]
fn an_update_reads_the_change_rows_that_the_proposal_keeps() {
    let f = Fixture::new();
    let a = open_change(&f, "A");
    let mut feature = create("f", "New feature");
    feature["type"] = json!("Feature");
    let mut second = draft("n2");
    second["after"] = json!(["n1"]);
    let modify = json!({ "key": "m", "op": "modify_change", "change": a, "name": "A2" });
    f.rows(json!([feature, draft("n1"), second, modify])).unwrap();
    let mut plan_item = create("t", "Task");
    plan_item["type"] = json!("Task");
    plan_item["parent_row"] = json!("f");
    let after = |key: &str| {
        let mut row = draft("x");
        row["after"] = json!([key]);
        row
    };
    let drop = json!({ "op": "drop_change", "change": a });
    let action =
        |action: &str, key: &str, row: Value| json!({ "action": action, "key": key, "row": row });
    let withdraw = json!({ "action": "withdraw", "key": "n1" });
    for (name, updates, code) in [
        ("a change that a kept row names", json!([action("add", "d", drop)]), "bad_rows"),
        (
            "a task under a kept feature row",
            json!([action("add", "t", plan_item)]),
            "task_needs_change_request",
        ),
        (
            "an order on a withdrawn row",
            json!([withdraw, action("add", "x", after("n1"))]),
            "bad_order",
        ),
    ] {
        assert_eq!(refused(f.updates(updates)).code, code, "{name}");
    }
    f.updates(json!([action("add", "x", after("m"))])).unwrap();
    let wire = serde_json::to_value(f.row("x")).unwrap();
    assert_eq!(wire["fields"]["after"], json!([{ "row": "m" }]));
}
