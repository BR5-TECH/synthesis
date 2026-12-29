//! MPR-FR-MNTY to MPR-FR-MYVF, MPR-FR-VMXC, MPR-FR-CTLG: the plan proposals of
//! a `file` source. An accepted row is one write of the Flow file.

use super::*;
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::flow_validation::model::{FlowDocument, Kind, Priority};
use crate::map_plan::{CreateMilestoneFields, ModifyMilestoneFields, PlanSource};

const FLOW: &str = ".synthesis/plan.flow";

/// A milestone `m1` with a feature `f1` and a task `t1` under it.
const BODY: &str = r#"{
  "version": 3,
  "items": [
    { "id": "m1", "kind": "milestone", "name": "First", "release": "R1" },
    { "id": "f1", "kind": "feature", "name": "Login", "parentId": "m1" },
    { "id": "t1", "kind": "task", "name": "Form", "description": "Old", "parentId": "f1" }
  ],
  "edges": []
}"#;

/// The GitHub plan of [`setup`], with the delivery source set to a Flow file.
fn flow_plan() -> Plan {
    let plan = setup();
    plan.h.write(FLOW, BODY);
    plan.h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
    plan
}

fn record_flow(plan: &Plan, rows: Vec<MapPlanRow>) -> MapPlanProposal {
    record_map_plan_proposal_from(
        &plan.app(),
        &plan.discussion,
        PlanSource::File,
        rows,
        Default::default(),
        comment(),
    )
    .unwrap()
}

fn doc(plan: &Plan) -> FlowDocument {
    serde_json::from_str(&plan.h.read(FLOW)).unwrap()
}

/// The item with this name.
fn made<'a>(doc: &'a FlowDocument, name: &str) -> &'a crate::flow_validation::model::Item {
    doc.items.iter().find(|i| i.name == name).unwrap_or_else(|| panic!("no item {name}"))
}

fn flow_change(field: &str, before: Value, after: Value) -> RowChange {
    RowChange { before, ..change(field, after) }
}

fn modify_item(key: &str, id: &str, changes: Vec<RowChange>) -> MapPlanRow {
    row(
        key,
        RowFields::ModifyIssue(ModifyIssueFields {
            number: id.into(),
            title: "Form".into(),
            base_updated_at: String::new(),
            changes,
        }),
    )
}

/// MPR-FR-MNTY, MPR-FR-PKMR, MPR-FR-SNSC: a milestone row and an issue row of a
/// Flow proposal add one item each. The milestone takes the title, the
/// description, the due date, and the release. The issue takes its kind from
/// the Type, the milestone row as its parent, and the plan fields. Each new id
/// follows the id rule, and the row's result names it. GitHub is not called.
#[test]
fn accepted_create_rows_add_items_to_the_flow() {
    let plan = flow_plan();
    let mut issue = new_issue("Crash on save");
    issue.issue_type = Some("Bug".into());
    issue.body = Some("It crashes.".into());
    issue.milestone_row = Some("m".into());
    issue.release = Some("R2".into());
    issue.priority = Some(Priority::High);
    issue.hld = Some(vec!["PAY-1".into()]);
    let proposal = record_flow(
        &plan,
        vec![
            row(
                "m",
                RowFields::CreateMilestone(CreateMilestoneFields {
                    title: "Second".into(),
                    description: Some("Ship it".into()),
                    due: Some("2027-02-03".into()),
                    release: Some("R2".into()),
                }),
            ),
            create_row("i", issue),
        ],
    );
    assert_eq!(proposal.source, PlanSource::File);
    assert_eq!(serde_json::to_value(&proposal).unwrap()["source"], json!("file"));
    accept(&plan, &proposal, "m").unwrap();
    let done = accept(&plan, &proposal, "i").unwrap();
    let result = |key: &str| row_of(&done, key).result.clone().unwrap();
    let doc = doc(&plan);
    let m2 = made(&doc, "Second");
    assert_eq!(result("m").milestone_number, Some(m2.id.as_str().into()));
    // FGV-FR-ZOTK: two people who work at the same time get no id twice.
    let random = |id: &str, prefix: &str| {
        let rest = id.strip_prefix(prefix).unwrap_or_else(|| panic!("{id}"));
        assert!(
            rest.len() == 6 && rest.chars().all(|c| "abcdefghijkmnpqrstuvwxyz23456789".contains(c)),
            "{id}"
        );
    };
    random(&m2.id, "m-");
    assert_eq!(m2.kind, Kind::Milestone);
    assert_eq!(m2.name, "Second");
    assert_eq!(m2.description.as_deref(), Some("Ship it"));
    assert_eq!(m2.due.as_deref(), Some("2027-02-03"));
    assert_eq!(m2.release.as_deref(), Some("R2"));
    let x1 = made(&doc, "Crash on save");
    assert_eq!(result("i").issue_number, Some(x1.id.as_str().into()));
    random(&x1.id, "x-");
    assert_eq!(x1.kind, Kind::Defect);
    assert_eq!(x1.name, "Crash on save");
    assert_eq!(x1.description.as_deref(), Some("It crashes."));
    assert_eq!(x1.parent_id.as_deref(), Some(m2.id.as_str()));
    assert_eq!(x1.release.as_deref(), Some("R2"));
    assert_eq!(x1.priority, Some(Priority::High));
    assert_eq!(x1.hld.as_deref(), Some(&["PAY-1".to_string()][..]));
    assert!(plan.h.fake.calls().is_empty(), "{:?}", plan.h.fake.calls());
}

/// MPR-FR-PKMR: the parent item wins over the milestone item.
#[test]
fn a_new_item_sits_under_its_parent_item() {
    let plan = flow_plan();
    let mut issue = new_issue("Field");
    issue.issue_type = Some("Task".into());
    issue.parent = Some(ParentRef::Issue("f1".into()));
    issue.milestone = Some(MilestoneRef { number: "m1".into(), title: "First".into() });
    let proposal = record_flow(&plan, vec![create_row("a", issue)]);
    accept(&plan, &proposal, "a").unwrap();
    let doc = doc(&plan);
    let t2 = made(&doc, "Field");
    assert_eq!((t2.kind, t2.parent_id.as_deref()), (Kind::Task, Some("f1")));
}

/// MPR-FR-PNOV: a `create_issue` row with no Type takes the untyped choice of
/// the Type mapping as its kind, and `task` where that is unset.
#[test]
fn a_row_with_no_type_takes_the_untyped_choice_or_task() {
    let plan = flow_plan();
    let proposal = record_flow(
        &plan,
        vec![create_row("a", new_issue("Plain")), create_row("b", new_issue("Untyped"))],
    );
    accept(&plan, &proposal, "a").unwrap();
    plan.h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        untyped: Some(crate::delivery::settings::MappedKind::Defect),
        ..DeliverySettings::default()
    });
    accept(&plan, &proposal, "b").unwrap();
    let doc = doc(&plan);
    let kind = |name: &str| doc.items.iter().find(|i| i.name == name).unwrap().kind;
    assert_eq!(kind("Plain"), Kind::Task, "unset: a task");
    assert_eq!(kind("Untyped"), Kind::Defect, "the untyped choice");
}

/// MPR-FR-NXRM, MPR-FR-MYEN: a change sets each changed field on the item, and
/// the result names the item and the fields.
#[test]
fn an_accepted_change_sets_the_fields_of_the_item() {
    let plan = flow_plan();
    let proposal = record_flow(
        &plan,
        vec![modify_item(
            "a",
            "t1",
            vec![
                flow_change("title", json!("Form"), json!("Login form")),
                flow_change("body", json!("Old"), json!("New")),
                flow_change("priority", Value::Null, json!("low")),
                flow_change("hld", json!([]), json!(["AUTH-2"])),
                flow_change("parent", json!({ "issue": "f1" }), Value::Null),
            ],
        )],
    );
    let done = accept(&plan, &proposal, "a").unwrap();
    let result = row_of(&done, "a").result.clone().unwrap();
    assert_eq!(result.issue_number, Some("t1".into()));
    assert_eq!(
        result.applied_changes.unwrap(),
        ["title", "body", "priority", "hld", "parent"].map(String::from)
    );
    let doc = doc(&plan);
    let t1 = doc.items.iter().find(|i| i.id == "t1").unwrap();
    assert_eq!(t1.name, "Login form");
    assert_eq!(t1.description.as_deref(), Some("New"));
    assert_eq!(t1.priority, Some(Priority::Low));
    assert_eq!(t1.hld.as_deref(), Some(&["AUTH-2".to_string()][..]));
    assert_eq!(t1.parent_id.as_deref(), Some("m1"), "a removed parent leaves the milestone");
}

/// MPR-FR-NXRM: a milestone change sets the name, the due date, and the
/// release of the milestone item.
#[test]
fn an_accepted_milestone_change_sets_the_milestone_item() {
    let plan = flow_plan();
    let proposal = record_flow(
        &plan,
        vec![row(
            "a",
            RowFields::ModifyMilestone(ModifyMilestoneFields {
                number: "m1".into(),
                title: "First".into(),
                base_updated_at: String::new(),
                open_issues: 2,
                closed_issues: 0,
                changes: vec![
                    flow_change("title", json!("First"), json!("Alpha")),
                    flow_change("due", Value::Null, json!("2027-01-01")),
                    flow_change("release", json!("R1"), json!("R9")),
                ],
            }),
        )],
    );
    let done = accept(&plan, &proposal, "a").unwrap();
    assert_eq!(row_of(&done, "a").result.as_ref().unwrap().milestone_number, Some("m1".into()));
    let m1 = doc(&plan).items.into_iter().find(|i| i.id == "m1").unwrap();
    assert_eq!(
        (m1.name.as_str(), m1.due.as_deref(), m1.release.as_deref()),
        ("Alpha", Some("2027-01-01"), Some("R9"))
    );
}

/// MPR-FR-MYEN: a value before that differs from the Flow fails the row with
/// `changed_on_tracker`, and an item that is gone with
/// `tracker_item_not_found`. Neither is retryable, and the file stays the same.
#[test]
fn a_stale_or_missing_item_fails_the_row() {
    let plan = flow_plan();
    let proposal = record_flow(
        &plan,
        vec![
            modify_item("a", "t1", vec![flow_change("title", json!("Other"), json!("New"))]),
            modify_item("b", "t9", vec![flow_change("title", json!("Form"), json!("New"))]),
        ],
    );
    let before = plan.h.read(FLOW);
    let failed = accept(&plan, &proposal, "a").unwrap();
    let error = row_of(&failed, "a").error.clone().unwrap();
    assert_eq!((error.code.as_str(), error.retryable), ("changed_on_tracker", false));
    let failed = accept(&plan, &proposal, "b").unwrap();
    let error = row_of(&failed, "b").error.clone().unwrap();
    assert_eq!((error.code.as_str(), error.retryable), ("tracker_item_not_found", false));
    assert_eq!(plan.h.read(FLOW), before);
}

/// MPR-FR-BUTS: a result that fails validation fails the row with
/// `flow_invalid` and its report, not retryable. The file stays the same, and
/// the row records no progress.
#[test]
fn a_change_that_makes_the_flow_invalid_writes_nothing() {
    let plan = flow_plan();
    // A task carries no release (FGV-FR-ZUMC).
    let proposal = record_flow(
        &plan,
        vec![modify_item("a", "t1", vec![flow_change("release", Value::Null, json!("R1"))])],
    );
    let before = plan.h.read(FLOW);
    let failed = accept(&plan, &proposal, "a").unwrap();
    let failed_row = row_of(&failed, "a");
    let error = failed_row.error.clone().unwrap();
    assert_eq!((error.code.as_str(), error.retryable), ("flow_invalid", false));
    assert!(error.message.starts_with("The Flow would not be valid"), "{}", error.message);
    assert!(error.message.contains("t1"), "the report names the item: {}", error.message);
    assert!(failed_row.progress.is_none());
    assert_eq!(plan.h.read(FLOW), before);
}

/// MPR-FR-VMXC, MPR-FR-MNTY: a Flow proposal is refused with `source_changed`
/// where the source is GitHub now, and with `no_delivery_source` where the
/// source is `none`. The row stays `waiting`.
#[test]
fn a_flow_row_is_refused_where_the_source_changed() {
    let plan = flow_plan();
    let proposal = record_flow(&plan, vec![create_row("a", new_issue("One"))]);
    plan.h.save_delivery_settings(&DeliverySettings::default());
    assert_eq!(accept(&plan, &proposal, "a").unwrap_err().code, "source_changed");
    plan.h.select_project(None);
    assert_eq!(accept(&plan, &proposal, "a").unwrap_err().code, "no_delivery_source");
    assert_eq!(state_of(&listed(&plan)[0], "a"), RowState::Waiting);
}

/// MPR-FR-MYVF: the catalog of a Flow source holds the milestone items with
/// their delivery state, the Types that map to a kind, no Status option, no
/// label, and the other items with their ids and names.
#[test]
fn the_catalog_of_a_flow_lists_its_items() {
    let plan = flow_plan();
    let catalog = super::super::catalog::catalog_blocking(&plan.app()).unwrap().unwrap();
    let json = serde_json::to_value(&catalog).unwrap();
    assert_eq!(
        json["milestones"],
        json!([{ "number": "m1", "title": "First", "state": "not_started" }])
    );
    assert_eq!(json["types"], json!(["Epic", "Feature", "Task", "Bug"]));
    assert_eq!(json["statuses"], json!([]));
    assert_eq!(json["labels"], json!([]));
    assert_eq!(
        json["issues"],
        json!([
            { "number": "f1", "title": "Login", "parent": null },
            { "number": "t1", "title": "Form", "parent": "f1" },
        ])
    );
}

/// MPR-FR-CTLG: a catalog is refused with `no_delivery_source` where the
/// source is `none`, and a GitHub source reads GitHub.
#[test]
fn the_catalog_refuses_a_missing_source() {
    let plan = setup();
    assert!(super::super::catalog::catalog_blocking(&plan.app()).unwrap().is_none());
    plan.h.select_project(None);
    let refused = super::super::catalog::catalog_blocking(&plan.app()).unwrap_err();
    assert_eq!(refused.code, "no_delivery_source");
}

/// MPR-FR-GZSQ, MPR-FR-PKMR, MPR-FR-BUTS: a new item of each kind keeps its whole
/// body as its description, so an accept writes the plan and no other file. A
/// result that is not valid writes nothing.
#[test]
fn an_accept_keeps_the_whole_body_in_the_plan() {
    const STORIES: &str = "\nThe user signs in.\n\n## Stories\n\nGiven a user";
    let plan = flow_plan();
    let typed = |title: &str, issue_type: &str, body: Option<&str>| CreateIssueFields {
        issue_type: Some(issue_type.into()),
        body: body.map(str::to_string),
        ..new_issue(title)
    };
    let mut refused = typed("Bad", "Feature", None);
    // A feature carries no release (FGV-FR-ZUMC).
    refused.release = Some("R1".into());
    let rows = vec![
        create_row("a", typed("Sign in", "Feature", Some(STORIES))),
        create_row("b", typed("Field", "Task", Some("First.\n\nSecond."))),
        create_row("c", typed("Empty", "Feature", None)),
        create_row("d", refused),
    ];
    let proposal = record_flow(&plan, rows);
    for key in ["a", "b", "c"] {
        let done = accept(&plan, &proposal, key).unwrap();
        assert_eq!(row_of(&done, key).state, RowState::Accepted, "{key}");
    }
    let now = doc(&plan);
    for (name, description) in
        [("Sign in", Some(STORIES)), ("Field", Some("First.\n\nSecond.")), ("Empty", None)]
    {
        let item = made(&now, name);
        assert_eq!((item.description.as_deref(), &item.artifact_ids), (description, &None));
    }
    assert!(!plan.h.root().path().join("plan").exists());

    let failed = accept(&plan, &proposal, "d").unwrap();
    assert_eq!(row_of(&failed, "d").error.as_ref().unwrap().code, "flow_invalid");
    assert_eq!(doc(&plan), now);
}

/// FOR-FR-YVYL: the first paragraph is the lines up to the first blank line,
/// after the blank lines at the start.
#[test]
fn the_first_paragraph_ends_at_the_first_blank_line() {
    use crate::map_plan::flow_rows::first_paragraph;
    assert_eq!(first_paragraph("One.\nTwo.\n\nThree."), "One.\nTwo.");
    assert_eq!(first_paragraph("\n  \r\nOne.\r\n \r\nTwo."), "One.");
    assert_eq!(first_paragraph("Only."), "Only.");
    assert_eq!(first_paragraph("\n\n"), "");
}
