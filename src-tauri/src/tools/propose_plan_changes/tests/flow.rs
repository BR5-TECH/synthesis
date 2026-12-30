//! PPT-FR-CKTB, PPT-FR-DNJA, PPT-FR-UYZS, PPT-FR-DDSX, PPT-FR-WBYJ: the tool
//! where the delivery source is a Flow file.

use super::*;
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::map_plan::PlanSource;

const FLOW: &str = ".synthesis/plan.flow";

const BODY: &str = r#"{
  "version": 3,
  "items": [
    { "id": "m1", "kind": "milestone", "name": "First" },
    { "id": "f1", "kind": "feature", "name": "Login", "parentId": "m1" },
    { "id": "t1", "kind": "task", "name": "Form", "description": "Old", "parentId": "f1", "priority": "high" }
  ],
  "edges": []
}"#;

fn flow_fixture() -> Fixture {
    let f = Fixture::new();
    f.plan.h.write(FLOW, BODY);
    f.plan.h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
    f.plan.h.fake.lock().calls.clear();
    f
}

/// PPT-FR-DNJA, PPT-FR-UYZS, MPR-FR-MNTY: a Flow proposal names items by id and
/// a milestone by its exact name, and records the source `file`. A change
/// records the value before of each changed field from the Flow. The tool
/// writes nothing and calls no GitHub (PPT-FR-WBYJ).
#[test]
fn a_flow_proposal_names_flow_items() {
    let f = flow_fixture();
    f.rows(json!([
        {
            "key": "a", "op": "create_issue", "title": "Field", "type": "Task",
            "milestone": "First", "parent_issue": "f1", "ticket_only": true,
            "priority": "low", "hld": []
        },
        { "key": "b", "op": "modify_issue", "number": "t1", "title": "Login form", "priority": "normal" },
    ]))
    .unwrap();
    let proposal = &f.proposals()[0];
    assert_eq!(proposal.source, PlanSource::File);
    let created = create_fields(&proposal.rows[0]);
    assert_eq!(created.milestone.as_ref().map(|m| m.number.clone()), Some("m1".into()));
    assert_eq!(created.parent, Some(crate::map_plan::ParentRef::Issue("f1".into())));
    assert_eq!(created.priority, Some(crate::flow_validation::model::Priority::Low));
    let changed = modify_fields(&proposal.rows[1]);
    assert_eq!(changed.number.as_id(), Some("t1"));
    let by = |field: &str| changed.changes.iter().find(|c| c.field == field).unwrap();
    assert_eq!(
        (by("title").before.clone(), by("title").after.clone()),
        (json!("Form"), json!("Login form"))
    );
    assert_eq!(by("priority").before, json!("high"));
    assert!(f.plan.h.fake.calls().is_empty(), "{:?}", f.plan.h.fake.calls());
    assert_eq!(f.plan.h.read(FLOW), BODY, "the tool writes no Flow");
}

/// PPT-FR-DNJA: labels, Status, a close, and a milestone state are the **not in
/// a Flow plan** refusal. An id that names no plan issue is **not a plan
/// issue**, and a Type that maps to no kind is **unknown type**.
#[test]
fn a_flow_proposal_refuses_what_a_flow_does_not_have() {
    let f = flow_fixture();
    for row in [
        json!({ "key": "a", "op": "create_issue", "title": "X", "labels": ["docs"] }),
        json!({ "key": "a", "op": "modify_issue", "number": "t1", "status": "Done" }),
        json!({ "key": "a", "op": "modify_issue", "number": "t1", "close_reason": "completed" }),
        json!({ "key": "a", "op": "modify_milestone", "number": "m1", "state": "closed" }),
    ] {
        let refusal = refused(f.rows(json!([row])));
        assert_eq!(refusal.code, "not_in_flow_plan");
        assert_eq!(
            refusal.message,
            "Row 1: a Flow plan has no labels, no Status, no close, and no milestone state. Leave these fields out."
        );
    }
    let refusal = refused(
        f.rows(json!([{ "key": "a", "op": "modify_issue", "number": "m1", "title": "Y" }])),
    );
    assert_eq!(refusal.code, "not_a_plan_issue");
    let refusal = refused(
        f.rows(json!([{ "key": "a", "op": "create_issue", "title": "Y", "type": "Story" }])),
    );
    assert_eq!(refusal.code, "unknown_type");
    assert!(f.proposals().is_empty());
}

/// PPT-FR-CKTB: a priority that is not `high`, `normal`, or `low` is **bad
/// priority**, an HLD id that the HLD does not hold is **unknown HLD feature**,
/// and a release on a row that is not a milestone or a defect is **release not
/// allowed**.
#[test]
fn the_plan_fields_are_checked() {
    let f = flow_fixture();
    let refusal = refused(
        f.rows(json!([{ "key": "a", "op": "create_issue", "title": "X", "priority": "urgent" }])),
    );
    assert_eq!(
        (refusal.code, refusal.message.as_str()),
        ("bad_priority", "`priority` is `high`, `normal`, or `low`.")
    );
    let refusal = refused(
        f.rows(json!([{ "key": "a", "op": "create_issue", "title": "X", "hld": ["NOPE-7"] }])),
    );
    assert_eq!(refusal.code, "unknown_hld_feature");
    assert_eq!(
        refusal.message,
        "Row 1: the HLD has no feature with the id NOPE-7. Use the ids of the HLD, or the next free id of a capability for a feature that you add to the HLD in this turn."
    );
    let refusal = refused(f.rows(json!([{ "key": "a", "op": "create_issue", "title": "X", "type": "Task", "release": "R1" }])));
    assert_eq!(refusal.code, "release_not_allowed");
    assert_eq!(refusal.message, "Row 1: only a milestone or a defect has a release.");
    let refusal = refused(f.rows(
        json!([{ "key": "a", "op": "new_task", "name": "N", "body": "B", "release": "R1" }]),
    ));
    assert_eq!(refusal.code, "release_not_allowed");
    // A defect and a milestone take a release.
    f.rows(json!([
        { "key": "a", "op": "create_issue", "title": "X", "type": "Bug", "release": "R1" },
        { "key": "b", "op": "create_milestone", "title": "Second", "release": "R1" },
    ]))
    .unwrap();
}

/// PPT-FR-CKTB, PPT-FR-JUWZ: an HLD id that the HLD of the project holds is
/// accepted, and the row keeps it. A new issue can cite the feature that the turn
/// adds: a free number of the capability, or the first one of a new capability.
#[test]
fn a_known_hld_feature_is_accepted() {
    let f = flow_fixture();
    f.plan.h.write(
        "docs/HLD.md",
        "# Product\n\n## Capabilities\n\n### Access\n\n- **AUTH-1 Sign in.** The author signs in.\n",
    );
    f.rows(
        json!([{ "key": "a", "op": "create_issue", "title": "X", "hld": ["AUTH-1", " AUTH-1 "] }]),
    )
    .unwrap();
    assert_eq!(create_fields(&f.only_row()).hld, Some(vec!["AUTH-1".to_string()]));
    let cite = |op: &str, id: &str| {
        let row = match op {
            "create_issue" => json!({ "key": "a", "op": op, "title": "X", "hld": [id] }),
            _ => json!({ "key": "a", "op": op, "issue_id": "f1", "hld": [id] }),
        };
        let f = flow_fixture();
        f.plan.h.write(
            "docs/HLD.md",
            "### Access\n\n- **AUTH-3 Sign in.** The author signs in.\n- **F-PAY-2 Pay.** x\n",
        );
        f.rows(json!([row])).map(|_| ()).map_err(|e| format!("{e:?}"))
    };
    for id in ["AUTH-4", "PAY-1", "F-PAY-3"] {
        assert!(cite("create_issue", id).is_ok(), "{id}");
    }
    for id in ["AUTH-2", "PAY-2", "auth-4", "AUTH"] {
        assert!(cite("create_issue", id).unwrap_err().contains("unknown_hld_feature"), "{id}");
    }
}

/// MPR-FR-ZCAM, PPT-FR-DDSX: a Flow that does not pass validation is the **plan
/// unavailable** refusal.
#[test]
fn an_invalid_flow_is_the_plan_unavailable() {
    let f = flow_fixture();
    f.plan.h.write(FLOW, r#"{ "version": 3, "items": [{ "id": "t1" }] }"#);
    let refusal = refused(f.rows(json!([create("a", "X")])));
    assert_eq!(refusal.code, "plan_unavailable");
    assert_eq!(refusal.message, unavailable("The plan file does not pass validation."));
}

/// PPT-FR-DNJA, PPT-FR-UYZS, MPR-FR-MNTY: an update of a Flow proposal checks
/// its rows against the Flow. Where the source changed after the proposal, an
/// update is refused.
#[test]
fn an_update_of_a_flow_proposal_reads_the_flow() {
    let f = flow_fixture();
    f.rows(json!([{ "key": "a", "op": "modify_issue", "number": "t1", "title": "One" }])).unwrap();
    f.call(json!({
        "rationale": RATIONALE,
        "updates": [{ "action": "change", "key": "a", "row": { "op": "modify_issue", "number": "t1", "title": "Two" } }],
    }))
    .unwrap();
    let changed = modify_fields(&f.only_row()).changes[0].clone();
    assert_eq!((changed.before, changed.after), (json!("Form"), json!("Two")));
    let refusal = refused(f.call(json!({
        "rationale": RATIONALE,
        "updates": [{ "action": "change", "key": "a", "row": { "op": "modify_issue", "number": "t1", "status": "Done" } }],
    })));
    assert_eq!(refusal.code, "not_in_flow_plan");
    f.plan.h.save_delivery_settings(&DeliverySettings::default());
    let refusal = refused(f.call(json!({
        "rationale": RATIONALE,
        "updates": [{ "action": "withdraw", "key": "a" }],
    })));
    assert_eq!(refusal.code, "source_changed");
}

/// PPT-FR-JCPZ: a `new_task` row of a Flow plan names its item by id.
#[test]
fn a_new_task_of_a_flow_names_an_item_by_its_id() {
    let f = flow_fixture();
    let named = |parent: &str| {
        let mut row = task("a");
        row["parent_issue"] = json!(parent);
        f.rows(json!([row]))
    };
    assert_eq!(refused(named("zz")).code, "not_a_plan_issue");
    assert_eq!(refused(named("m1")).code, "no_text_here");
    named("t1").unwrap();
    let RowFields::NewTask(fields) = &f.proposals()[0].rows[0].fields else { panic!("a task") };
    assert_eq!(
        fields.item.as_ref().map(|i| (i.id.as_str(), i.name.as_str())),
        Some(("t1", "Form"))
    );
}
