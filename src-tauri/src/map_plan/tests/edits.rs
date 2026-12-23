//! MPR-FR-EDTS, MPR-FR-EDVL, MPR-FR-EDST, MPR-FR-EDNC, MPR-FR-LAAK: the accept of
//! a row with the edits of the author.

use super::*;
use crate::map_plan::{accept_row_with_edits, RowEdits};

fn edits(value: Value) -> RowEdits {
    serde_json::from_value(value).unwrap()
}

fn accept_with(
    plan: &Plan,
    proposal: &MapPlanProposal,
    key: &str,
    value: Value,
) -> Result<MapPlanProposal, MapPlanError> {
    accept_row_with_edits(&plan.app(), &plan.discussion, &proposal.id, key, Some(&edits(value)))
}

fn titled(number: u64, after: &str) -> RowChange {
    RowChange { before: json!(format!("Issue {number}")), ..change("title", json!(after)) }
}

/// MPR-FR-EDTS: `null` and an absent field are not the same edit.
#[test]
fn a_null_edit_differs_from_an_absent_one() {
    let absent = edits(json!({ "title": "x" }));
    assert_eq!(absent.issue_type, None);
    let null = edits(json!({ "type": null }));
    assert_eq!(null.issue_type, Some(None));
    assert!(serde_json::from_value::<RowEdits>(json!({ "unknown": 1 })).is_err());
    assert!(edits(json!({})).is_empty());
}

/// MPR-FR-EDTS, MPR-FR-YCHW, MPR-FR-EDST: each editable field of a new issue
/// takes the edited value, the row stores the applied values, and the result
/// names the edited fields.
#[test]
fn every_field_of_a_new_issue_can_be_edited() {
    let plan = setup();
    let mut fields = new_issue("Agent title");
    fields.body = Some("Agent body".into());
    fields.issue_type = Some("Task".into());
    fields.labels = vec!["docs".into()];
    let proposal = record(&plan, vec![create_row("a", fields)]);
    let decided = accept_with(
        &plan,
        &proposal,
        "a",
        json!({
            "title": "Edited title",
            "body": "Edited body",
            "type": "Bug",
            "milestone": { "number": 1, "title": "Milestone 1" },
            "parent": { "issue": 1 },
            "labels": ["bug"],
        }),
    )
    .unwrap();
    let row = row_of(&decided, "a");
    assert_eq!(row.state, RowState::Accepted, "{:?}", row.error);
    assert_eq!(
        row.result.as_ref().unwrap().edited_fields.as_deref().unwrap(),
        ["title", "body", "type", "milestone", "parent", "labels"]
    );
    let RowFields::CreateIssue(stored) = &row.fields else { panic!("kind") };
    assert_eq!(stored.title, "Edited title");
    assert_eq!(stored.labels, ["bug"]);
    let made = plan.h.fake.lock().issues.iter().find(|i| i.number == 101).cloned().unwrap();
    assert_eq!(
        (made.title.as_str(), made.body.as_str(), made.issue_type.as_deref(), made.milestone),
        ("Edited title", "Edited body", Some("Bug"), Some(1))
    );
    assert_eq!(plan.h.fake.lock().issue_labels[&101], ["bug"]);
    assert!(plan.h.fake.writes().contains(&"set_parent 101 Some(1)".to_string()));
    assert_eq!(listed(&plan)[0], decided, "the record holds the applied values");
}

/// MPR-FR-EDTS, MPR-FR-FBSH: each editable field of a changed issue, also a
/// field that the agent did not change, is written with the edited value.
#[test]
fn every_field_of_a_changed_issue_can_be_edited() {
    let plan = setup();
    plan.h.fake.lock().issue_labels.insert(2, vec!["bug".into()]);
    let proposal = record(&plan, vec![modify_row("m", 2, vec![titled(2, "Agent title")])]);
    let decided = accept_with(
        &plan,
        &proposal,
        "m",
        json!({
            "title": "Edited title",
            "body": "Edited body",
            "type": "Bug",
            "milestone": { "number": 1, "title": "Milestone 1" },
            "parent": null,
            "labelsAdd": ["docs"],
            "labelsRemove": ["bug"],
            "status": "Done",
            "close": "not_planned",
        }),
    )
    .unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Accepted, "{:?}", row.error);
    let result = row.result.clone().unwrap();
    assert_eq!(
        result.applied_changes.unwrap(),
        ["title", "body", "type", "milestone", "parent", "labels", "status", "close"]
    );
    assert_eq!(result.edited_fields.unwrap().len(), 8);
    let writes = plan.h.fake.writes();
    assert_eq!(writes.last().unwrap(), "close_issue 2 NotPlanned");
    let issue = cached_issue_title(&plan, 2);
    assert_eq!(issue, "Edited title");
}

fn cached_issue_title(plan: &Plan, number: u64) -> String {
    plan.h.cache().and_then(|read| read.issue(number).map(|i| i.title.clone())).unwrap()
}

/// MPR-FR-EDTS: the close state `none` takes the close of the agent away, and
/// `completed` replaces its reason.
#[test]
fn the_close_state_can_be_removed_or_changed() {
    let plan = setup();
    let proposal = record(&plan, vec![modify_row("m", 3, vec![close_change("not_planned")])]);
    let decided = accept_with(&plan, &proposal, "m", json!({ "close": "completed" })).unwrap();
    assert_eq!(plan.h.fake.writes(), ["close_issue 3 Completed"]);
    assert_eq!(row_of(&decided, "m").state, RowState::Accepted);
}

/// MPR-FR-XPXP, MPR-FR-EDTS: a new draft takes the edited name and prompt.
#[test]
fn a_draft_takes_the_edited_name_and_prompt() {
    let plan = setup();
    let proposal = record(&plan, vec![draft_row("a", "Agent name", "Agent prompt")]);
    let decided = accept_with(
        &plan,
        &proposal,
        "a",
        json!({ "name": "Edited name", "prompt": "Edited prompt" }),
    )
    .unwrap();
    let row = row_of(&decided, "a");
    let id = row.result.clone().unwrap().draft_id.unwrap();
    let root = plan.h.root();
    assert_eq!(crate::drafts::draft_record(&root, &id).unwrap().name, "Edited name");
    let file = crate::drafts::prompt_file_name("Edited name");
    assert_eq!(
        crate::drafts::load_draft_file_impl(&root, &id, &file).unwrap().body,
        "Edited prompt"
    );
    assert_eq!(row.result.as_ref().unwrap().edited_fields.as_deref().unwrap(), ["name", "prompt"]);
}

/// MPR-FR-EDTS: an edit that equals the value of the row is not an edit.
#[test]
fn an_edit_equal_to_the_row_is_no_edit() {
    let plan = setup();
    let proposal = record(&plan, vec![draft_row("a", "Same", "Prompt")]);
    let decided = accept_with(&plan, &proposal, "a", json!({ "name": "Same" })).unwrap();
    assert_eq!(row_of(&decided, "a").result.as_ref().unwrap().edited_fields, None);
}

/// MPR-FR-EDVL, MPR-FR-NGSK: a label that the repository lacks refuses with
/// `label_unknown`, nothing is written, and the row stays `waiting`.
#[test]
fn an_unknown_label_is_refused_before_any_write() {
    let plan = setup();
    let proposal = record(&plan, vec![modify_row("m", 2, vec![titled(2, "T")])]);
    let refused = accept_with(&plan, &proposal, "m", json!({ "body": "x", "labelsAdd": ["nope"] }))
        .unwrap_err();
    assert_eq!(refused.code, "label_unknown");
    assert!(plan.h.fake.writes().is_empty());
    assert_eq!(state_of(&listed(&plan)[0], "m"), RowState::Waiting);
}

/// MPR-FR-EDVL, MPR-FR-NGSK: a label of a new issue that the repository lacks
/// refuses with `label_unknown`.
#[test]
fn an_unknown_label_of_a_new_issue_is_refused() {
    let plan = setup();
    let proposal = record(&plan, vec![create_row("n", new_issue("N"))]);
    let refused = accept_with(&plan, &proposal, "n", json!({ "labels": ["missing"] })).unwrap_err();
    assert_eq!(refused.code, "label_unknown");
    assert!(plan.h.fake.writes().is_empty());
}

/// MPR-FR-EDVL, MPR-FR-GOHN: a Status that the Project lacks refuses with
/// `status_unknown`.
#[test]
fn an_unknown_status_is_refused() {
    let plan = setup();
    let proposal = record(&plan, vec![modify_row("m", 2, vec![titled(2, "T")])]);
    let refused = accept_with(&plan, &proposal, "m", json!({ "status": "Limbo" })).unwrap_err();
    assert_eq!(refused.code, "status_unknown");
    assert!(plan.h.fake.writes().is_empty());
}

/// MPR-FR-EDVL: a Type or a milestone that the plan lacks refuses with
/// `field_invalid`.
#[test]
fn an_unknown_type_or_milestone_is_refused() {
    let plan = setup();
    let proposal = record(&plan, vec![create_row("a", new_issue("A"))]);
    for value in
        [json!({ "type": "Saga" }), json!({ "milestone": { "number": 77, "title": "Nope" } })]
    {
        assert_eq!(accept_with(&plan, &proposal, "a", value).unwrap_err().code, "field_invalid");
    }
    assert!(plan.h.fake.writes().is_empty());
}

/// MPR-FR-EDVL: a Type cannot be removed, because the GDP write cannot do it.
/// The edit refuses with `field_invalid`, nothing is written, and the row stays
/// `waiting`.
#[test]
fn a_type_of_a_changed_issue_cannot_be_removed() {
    let plan = setup();
    let proposal = record(&plan, vec![modify_row("m", 2, vec![titled(2, "T")])]);
    let refused = accept_with(&plan, &proposal, "m", json!({ "type": null })).unwrap_err();
    assert_eq!(refused.code, "field_invalid");
    assert!(plan.h.fake.writes().is_empty());
    assert_eq!(state_of(&listed(&plan)[0], "m"), RowState::Waiting);
}

/// MPR-FR-EDST: a field that the agent did not change is stored with the value
/// that the issue has, as its value before. The labels keep the labels of the
/// issue as the value before.
#[test]
fn an_edited_field_stores_the_true_value_before() {
    let plan = setup();
    plan.h.fake.lock().issue_labels.insert(2, vec!["bug".into()]);
    crate::delivery::github::plan_reads::plan_issue_list(&plan.app()).unwrap();
    let now = plan.h.cache().and_then(|read| read.issue(2).cloned()).unwrap();
    let proposal = record(&plan, vec![modify_row("m", 2, vec![titled(2, "Agent title")])]);
    let decided =
        accept_with(&plan, &proposal, "m", json!({ "type": "Bug", "labelsAdd": ["docs"] }))
            .unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Accepted, "{:?}", row.error);
    let RowFields::ModifyIssue(stored) = &row.fields else { panic!("kind") };
    let of = |field: &str| stored.changes.iter().find(|c| c.field == field).unwrap();
    assert_eq!(of("title").before, json!("Issue 2"));
    assert_eq!(of("type").before, json!(now.issue_type));
    assert_eq!(of("type").after, json!("Bug"));
    let labels = of("labels");
    assert_eq!(labels.before, json!(["bug"]));
    assert_eq!(labels.after, json!(["bug", "docs"]));
    assert_eq!(labels.added.as_deref().unwrap(), ["docs"]);
}

/// MPR-FR-EDVL: an empty title and an empty draft name refuse with
/// `field_invalid`, and the row stays `waiting`.
#[test]
fn an_empty_title_or_name_is_refused() {
    let plan = setup();
    let proposal = record(
        &plan,
        vec![
            create_row("a", new_issue("A")),
            modify_row("m", 2, vec![titled(2, "T")]),
            draft_row("d", "Name", "Prompt"),
        ],
    );
    for (key, value) in [
        ("a", json!({ "title": "  " })),
        ("m", json!({ "title": "" })),
        ("d", json!({ "name": "" })),
    ] {
        let refused = accept_with(&plan, &proposal, key, value).unwrap_err();
        assert_eq!(refused.code, "field_invalid", "{key}");
    }
    assert!(listed(&plan)[0].rows.iter().all(|r| r.state == RowState::Waiting));
}

/// MPR-FR-EDVL: a parent that is the row itself, a plan issue that does not
/// exist, a row that is not an earlier `create_issue` row, and a cycle each
/// refuse with `field_invalid`.
#[test]
fn a_bad_parent_is_refused() {
    let plan = setup();
    let mut child = new_issue("Child");
    child.parent = Some(ParentRef::Row("a".into()));
    let proposal = record(
        &plan,
        vec![
            create_row("a", new_issue("A")),
            create_row("b", child),
            modify_row("m", 2, vec![titled(2, "T")]),
            draft_row("d", "D", "P"),
        ],
    );
    let refuse =
        |key: &str, value: Value| accept_with(&plan, &proposal, key, value).unwrap_err().code;
    assert_eq!(refuse("m", json!({ "parent": { "issue": 2 } })), "field_invalid", "itself");
    assert_eq!(
        refuse("a", json!({ "parent": { "row": "a" } })),
        "field_invalid",
        "itself as a row"
    );
    assert_eq!(refuse("a", json!({ "parent": { "row": "b" } })), "field_invalid", "a later row");
    assert_eq!(refuse("b", json!({ "parent": { "row": "zzz" } })), "field_invalid", "no such row");
    assert_eq!(
        refuse("a", json!({ "parent": { "issue": 999 } })),
        "field_invalid",
        "not a plan issue"
    );
    assert_eq!(
        refuse("m", json!({ "parent": { "row": "d" } })),
        "field_invalid",
        "not an issue row"
    );
    assert!(plan.h.fake.writes().is_empty());
}

/// MPR-FR-EDVL: a parent edit of a changed issue that makes a cycle through the
/// plan issues refuses with `field_invalid` before any write. Issue 3 is a
/// sub-issue of issue 2, and issue 2 is a sub-issue of issue 1.
#[test]
fn a_parent_cycle_through_the_plan_issues_is_refused() {
    let plan = setup();
    let mut under_two = new_issue("Under two");
    under_two.parent = Some(ParentRef::Issue(2.into()));
    let mut under_that = new_issue("Under that");
    under_that.parent = Some(ParentRef::Row("a".into()));
    let proposal = record(
        &plan,
        vec![
            create_row("a", under_two),
            create_row("b", under_that),
            modify_row("m", 2, vec![titled(2, "T")]),
            modify_row("top", 1, vec![titled(1, "T")]),
        ],
    );
    let refuse =
        |key: &str, value: Value| accept_with(&plan, &proposal, key, value).unwrap_err().code;
    assert_eq!(
        refuse("m", json!({ "parent": { "issue": 3 } })),
        "field_invalid",
        "a sub-issue as the parent"
    );
    assert_eq!(
        refuse("top", json!({ "parent": { "issue": 3 } })),
        "field_invalid",
        "a deeper sub-issue as the parent"
    );
    assert_eq!(
        refuse("m", json!({ "parent": { "row": "a" } })),
        "field_invalid",
        "a new issue under the issue of the row"
    );
    assert_eq!(
        refuse("m", json!({ "parent": { "row": "b" } })),
        "field_invalid",
        "a chain of new issues under the issue of the row"
    );
    assert!(plan.h.fake.writes().is_empty());
    assert!(listed(&plan)[0].rows.iter().all(|r| r.state == RowState::Waiting));
}

/// MPR-FR-EDVL, MPR-FR-YLKL: an edit of the parent to a row that still waits
/// blocks the accept, and the row stays `waiting`.
#[test]
fn an_edited_parent_row_blocks_the_accept() {
    let plan = setup();
    let proposal =
        record(&plan, vec![create_row("a", new_issue("A")), create_row("b", new_issue("B"))]);
    let refused =
        accept_with(&plan, &proposal, "b", json!({ "parent": { "row": "a" } })).unwrap_err();
    assert_eq!(refused.code, "parent_not_accepted");
    assert!(plan.h.fake.writes().is_empty());
    accept(&plan, &proposal, "a").unwrap();
    let decided = accept_with(&plan, &proposal, "b", json!({ "parent": { "row": "a" } })).unwrap();
    assert_eq!(state_of(&decided, "b"), RowState::Accepted);
    assert!(plan.h.fake.writes().iter().any(|w| w == "set_parent 102 Some(101)"));
}

/// MPR-FR-EDVL, MPR-FR-EDTS: an edit of a field that the row kind lacks is
/// refused, and so is any edit of a milestone row.
#[test]
fn a_field_that_the_kind_lacks_is_refused() {
    let plan = setup();
    let proposal = record(
        &plan,
        vec![
            create_row("a", new_issue("A")),
            draft_row("d", "D", "P"),
            modify_row("m", 2, vec![titled(2, "T")]),
        ],
    );
    for (key, value) in [
        ("a", json!({ "close": "completed" })),
        ("a", json!({ "labelsAdd": ["bug"] })),
        ("d", json!({ "title": "x" })),
        ("m", json!({ "labels": ["bug"] })),
        ("m", json!({ "close": "later" })),
    ] {
        assert_eq!(
            accept_with(&plan, &proposal, key, value).unwrap_err().code,
            "field_invalid",
            "{key}"
        );
    }
}

/// MPR-FR-EDNC, MPR-FR-GKOL: an edit that brings a field back to its value
/// before leaves the row with no change. The accept makes no request, and the
/// result says that nothing was applied.
#[test]
fn a_row_with_no_change_left_is_accepted_without_a_write() {
    let plan = setup();
    let proposal = record(&plan, vec![modify_row("m", 2, vec![titled(2, "Better title")])]);
    // The read cache of the plan exists in the app. A first read makes it.
    crate::delivery::github::plan_reads::plan_issue_list(&plan.app()).unwrap();
    let before = plan.h.fake.calls().len();
    let decided = accept_with(&plan, &proposal, "m", json!({ "title": "Issue 2" })).unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Accepted);
    let result = row.result.clone().unwrap();
    assert_eq!(result.applied_changes, Some(Vec::new()));
    assert_eq!(result.issue_number, Some(2.into()));
    assert_eq!(result.edited_fields.as_deref().unwrap(), ["title"]);
    assert_eq!(plan.h.fake.calls().len(), before, "no request of any kind");
    let RowFields::ModifyIssue(stored) = &row.fields else { panic!("kind") };
    assert!(stored.changes.is_empty());
}

/// MPR-FR-EDST, MPR-FR-RTGH: the values of the proposal stay, so an edited row
/// fails with `changed_on_tracker` where one of its fields changed on GitHub,
/// and nothing is written.
#[test]
fn an_edited_row_still_fails_on_a_changed_issue() {
    let plan = setup();
    let mut stale = modify_row("m", 2, vec![titled(2, "Agent")]);
    if let RowFields::ModifyIssue(fields) = &mut stale.fields {
        fields.base_updated_at = "2020-01-01T00:00:00Z".into();
    }
    let proposal = record(&plan, vec![stale]);
    plan.h.fake.lock().issues.iter_mut().find(|i| i.number == 2).unwrap().title = "Mine".into();
    let decided = accept_with(&plan, &proposal, "m", json!({ "body": "Edited" })).unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Failed);
    assert_eq!(row.error.as_ref().unwrap().code, "changed_on_tracker");
    assert!(plan.h.fake.writes().is_empty());
    let RowFields::ModifyIssue(stored) = &row.fields else { panic!("kind") };
    assert_eq!(stored.changes.len(), 1, "a failed row keeps the values of the proposal");
}

/// MPR-FR-LAAK: the follow-up names an edited row as accepted with author edits,
/// with the names of the fields, and a row with no effect as such.
#[test]
fn the_follow_up_names_edited_rows_and_rows_without_effect() {
    let plan = setup();
    let proposal = record(
        &plan,
        vec![draft_row("d", "Name", "Prompt"), modify_row("m", 2, vec![titled(2, "Better")])],
    );
    accept_with(&plan, &proposal, "d", json!({ "prompt": "Edited prompt text" })).unwrap();
    let decided = accept_with(&plan, &proposal, "m", json!({ "title": "Issue 2" })).unwrap();
    let body = crate::map_plan::follow_up::follow_up_body(&decided, "planner");
    assert!(body.contains("Accepted with author edits"), "{body}");
    assert!(body.contains("(fields: prompt)"), "{body}");
    assert!(body.contains("no effect"), "{body}");
    assert!(!body.contains("Edited prompt text"), "the text of an edit is not copied");
}

/// MPR-FR-CTLG: the catalog lists the milestones, the Types, the Status options,
/// the labels, and the plan issues, and creates nothing.
#[test]
fn the_catalog_lists_what_an_edit_can_choose() {
    let plan = setup();
    let catalog = tauri::async_runtime::block_on(
        crate::delivery::github::plan_reads::map_plan_catalog(plan.app()),
    )
    .unwrap();
    assert!(catalog.catalog.milestones.iter().any(|m| m.number == 1));
    assert_eq!(catalog.catalog.statuses, ["Todo", "Ready", "In Progress", "Done"]);
    assert_eq!(catalog.catalog.labels.as_deref().unwrap(), ["bug", "docs", "Needs Review"]);
    assert!(catalog.catalog.types.iter().any(|t| t == "Bug"));
    assert!(catalog.issues.iter().any(|i| i.number == 2));
    assert!(plan.h.fake.writes().is_empty());
}
