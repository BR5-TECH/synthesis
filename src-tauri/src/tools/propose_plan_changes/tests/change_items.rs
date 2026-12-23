//! PPT-FR-JCPZ: the plan item of a `new_change` row.

use super::*;

// PPT-FR-QCTM, PPT-FR-JCPZ: a `new_change` row names the feature or the open
// task that it is a change request of, by number or by item id. Another item, an
// item that is not in the plan, and a `parent_row` are refused.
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
    let mut row = draft("b");
    row["parent_row"] = json!("a");
    assert_eq!(refused(f.rows(json!([create("a", "New"), row]))).code, "bad_rows");
}

/// An unpublished change request of the feature `issue-2`.
fn open_change(f: &Fixture, name: &str) -> String {
    let root = f.plan.h.root();
    let made = crate::drafts::create_draft_impl(&root, Some(name), None).unwrap();
    let id = made.draft.id;
    crate::drafts::save_draft_file_impl(&root, &id, &made.file, "Old.\n").unwrap();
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
// alone. A task under another item passes.
#[test]
fn a_task_of_a_feature_needs_a_change_request() {
    let f = Fixture::new();
    let task = |key: &str, more: Value| {
        let mut row = create(key, "Task");
        row["type"] = json!("Task");
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        row
    };
    let mut feature = create("f", "New feature");
    feature["type"] = json!("Feature");
    let code = "task_needs_change_request";
    let under_plan = f.rows(json!([task("a", json!({ "parent_issue": 2 }))]));
    assert_eq!(refused(under_plan).code, code);
    let under_row = f.rows(json!([feature, task("a", json!({ "parent_row": "f" }))]));
    assert_eq!(refused(under_row).code, code);
    f.rows(json!([
        task("a", json!({ "parent_issue": 2, "ticket_only": true })),
        task("b", json!({ "parent_issue": 1 })),
        task("c", json!({})),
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
    let mut new = draft("n");
    new["parent_issue"] = json!(2);
    new["after"] = json!(["m", b.clone(), 3]);
    f.rows(json!([
        { "key": "m", "op": "modify_change", "change": a, "name": "A", "body": "New.\n" },
        { "key": "d", "op": "drop_change", "change": b },
        new,
    ]))
    .unwrap();
    let proposal = f.proposals().pop().unwrap();
    let RowFields::ModifyDraft(m) = &proposal.rows[0].fields else { panic!("a changed row") };
    assert_eq!((m.draft_id.as_str(), m.item.id.as_str()), (a.as_str(), "issue-2"));
    let changed: Vec<(&str, &Value, &Value)> =
        m.changes.iter().map(|c| (c.field.as_str(), &c.before, &c.after)).collect();
    assert_eq!(changed, [("body", &json!("Old.\n"), &json!("New.\n"))], "the name is the same");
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
