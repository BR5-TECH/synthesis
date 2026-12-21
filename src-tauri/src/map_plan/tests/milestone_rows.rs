//! MPR-FR-CMLR, MPR-FR-MMLS, MPR-FR-MSTL, MPR-FR-MCLS, MPR-FR-MDEP,
//! MPR-FR-MDAP, MPR-FR-MWDR, GDP-FR-SMOP, GDP-FR-DTMT: the rows that write a
//! milestone to GitHub, and the rows that wait for such a row.

use super::*;
use crate::delivery::github::tests::fake::milestone;
use crate::map_plan::{BlockOn, CreateMilestoneFields, ModifyMilestoneFields};

fn new_milestone_row(key: &str, title: &str) -> MapPlanRow {
    row(
        key,
        RowFields::CreateMilestone(CreateMilestoneFields {
            title: title.into(),
            description: Some("Ship it".into()),
            due: Some("2027-02-03".into()),
            release: None,
        }),
    )
}

/// The `updated_at` that the fake gives milestone `number` at the start.
fn milestone_base(number: u64) -> String {
    format!("2026-01-02T00:00:{number:02}Z")
}

fn state_change(before: &str, after: &str) -> RowChange {
    RowChange { before: json!(before), ..change("state", json!(after)) }
}

fn milestone_row(key: &str, number: u64, changes: Vec<RowChange>) -> MapPlanRow {
    row(
        key,
        RowFields::ModifyMilestone(ModifyMilestoneFields {
            number: number.into(),
            title: format!("Milestone {number}"),
            base_updated_at: milestone_base(number),
            open_issues: 1,
            closed_issues: 0,
            changes,
        }),
    )
}

fn issue_in_new_milestone(title: &str, milestone_row: &str) -> CreateIssueFields {
    CreateIssueFields { milestone_row: Some(milestone_row.into()), ..new_issue(title) }
}

fn fake_milestone(plan: &Plan, number: u64) -> crate::delivery::github::adapter::TrackerMilestone {
    plan.h.fake.lock().milestones.iter().find(|m| m.number == number).cloned().unwrap()
}

/// MPR-FR-CMLR, GDP-FR-UDOL: accepting a `create_milestone` row creates the
/// milestone with its title, description, and due date, holds its number and
/// URL, and updates the read cache.
#[test]
fn accepting_a_new_milestone_creates_it() {
    let plan = setup();
    let proposal = record(&plan, vec![new_milestone_row("m", "Beta")]);
    let decided = accept(&plan, &proposal, "m").unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Accepted);
    let result = row.result.clone().unwrap();
    assert_eq!(result.milestone_number, Some(2.into()));
    assert!(result.milestone_url.unwrap().ends_with("/milestone/2"));
    assert_eq!(result.issue_number, None);
    assert_eq!(plan.h.fake.writes(), ["create_milestone"]);
    let made = fake_milestone(&plan, 2);
    assert_eq!(
        (made.title.as_str(), made.description.as_str(), made.due.as_deref()),
        ("Beta", "Ship it", Some("2027-02-03"))
    );
    assert!(plan.h.cache().unwrap().milestone(2).is_some(), "the cache holds it");
}

/// MPR-FR-CMLR, GDP-FR-DTMT: a title that another milestone has, open or
/// closed, fails the row with `milestone_title_taken`, and nothing is written.
#[test]
fn a_duplicate_title_fails_the_row_and_writes_nothing() {
    let plan = setup();
    let mut closed = milestone(2, None, "closed");
    closed.title = "Old plan".into();
    plan.h.fake.lock().milestones.push(closed);
    let proposal = record(
        &plan,
        vec![new_milestone_row("same", " milestone 1 "), new_milestone_row("closed", "OLD PLAN")],
    );
    for key in ["same", "closed"] {
        let decided = accept(&plan, &proposal, key).unwrap();
        let row = row_of(&decided, key);
        assert_eq!(row.state, RowState::Failed, "{key}");
        assert_eq!(row.error.as_ref().unwrap().code, "milestone_title_taken");
    }
    assert!(plan.h.fake.writes().is_empty());
}

/// MPR-FR-MMLS, MPR-FR-MSTL: accepting a `modify_milestone` row writes the
/// title, the description, and the due date in one update, and holds the fields
/// that it wrote.
#[test]
fn accepting_a_milestone_change_writes_its_fields() {
    let plan = setup();
    let changes = vec![
        change("title", json!("Renamed")),
        change("description", json!("New words")),
        change("due", json!("2027-05-06")),
    ];
    let proposal = record(&plan, vec![milestone_row("m", 1, changes)]);
    let decided = accept(&plan, &proposal, "m").unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Accepted, "{:?}", row.error);
    let result = row.result.clone().unwrap();
    assert_eq!(result.milestone_number, Some(1.into()));
    assert_eq!(
        result.applied_changes,
        Some(vec!["title".into(), "description".into(), "due".into()])
    );
    assert_eq!(plan.h.fake.writes(), ["update_milestone 1"]);
    let changed = fake_milestone(&plan, 1);
    assert_eq!(
        (changed.title.as_str(), changed.description.as_str(), changed.due.as_deref()),
        ("Renamed", "New words", Some("2027-05-06"))
    );
    // `null` removes the due date.
    let again = record(
        &plan,
        vec![MapPlanRow {
            fields: RowFields::ModifyMilestone(ModifyMilestoneFields {
                base_updated_at: fake_milestone(&plan, 1).updated_at,
                ..match &milestone_row("x", 1, vec![change("due", Value::Null)]).fields {
                    RowFields::ModifyMilestone(f) => f.clone(),
                    _ => unreachable!(),
                }
            }),
            ..milestone_row("n", 1, Vec::new())
        }],
    );
    let removed = accept(&plan, &again, "n").unwrap();
    assert_eq!(row_of(&removed, "n").state, RowState::Accepted);
    assert_eq!(fake_milestone(&plan, 1).due, None);
}

/// MPR-FR-MSTL, GDP-FR-GBDF: a milestone that changed on GitHub after the
/// proposal fails the row with `changed_on_tracker`, and nothing is written.
#[test]
fn a_stale_milestone_fails_with_changed_on_tracker() {
    let plan = setup();
    let proposal = record(
        &plan,
        vec![
            milestone_row("m", 1, vec![change("title", json!("Renamed"))]),
            draft_row("d", "n", "b"),
        ],
    );
    plan.h.fake.lock().milestones[0].updated_at = "2026-02-02T00:00:00Z".into();
    let decided = accept(&plan, &proposal, "m").unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Failed);
    assert_eq!(row.error.as_ref().unwrap().code, "changed_on_tracker");
    assert!(plan.h.fake.writes().is_empty());
    assert_eq!(fake_milestone(&plan, 1).title, "Milestone 1");
    assert_eq!(state_of(&decided, "d"), RowState::Waiting, "no other row changes");
}

/// MPR-FR-MCLS, GDP-FR-SMOP: a close of a milestone that holds an open plan
/// issue fails the row with `milestone_has_open_issues`, names the issue, and
/// writes nothing. The issue stays open and in the milestone.
#[test]
fn a_close_with_an_open_plan_issue_fails_and_writes_nothing() {
    let plan = setup();
    let proposal = record(&plan, vec![milestone_row("m", 1, vec![state_change("open", "closed")])]);
    let decided = accept(&plan, &proposal, "m").unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Failed);
    let error = row.error.clone().unwrap();
    assert_eq!(error.code, "milestone_has_open_issues");
    assert!(error.message.contains("#3"), "{}", error.message);
    assert!(plan.h.fake.writes().is_empty(), "{:?}", plan.h.fake.writes());
    assert_eq!(fake_milestone(&plan, 1).state, "open");
    let issues = plan.h.fake.lock().issues.clone();
    let task = issues.iter().find(|i| i.number == 3).unwrap();
    assert_eq!((task.state.as_str(), task.milestone), ("open", Some(1)));
}

/// MPR-FR-MCLS, GDP-FR-SMOP: once the row that closes the issue is accepted,
/// the close of the milestone is applied. The close does not close or move any
/// other issue.
#[test]
fn a_close_after_the_issue_close_of_the_same_proposal_is_applied() {
    let plan = setup();
    let proposal = record(
        &plan,
        vec![
            modify_row("issue", 3, vec![close_change("completed")]),
            milestone_row("m", 1, vec![state_change("open", "closed")]),
        ],
    );
    let closed = accept(&plan, &proposal, "issue").unwrap();
    assert_eq!(state_of(&closed, "issue"), RowState::Accepted);
    let decided = accept(&plan, &proposal, "m").unwrap();
    assert_eq!(state_of(&decided, "m"), RowState::Accepted, "{:?}", row_of(&decided, "m").error);
    assert_eq!(plan.h.fake.writes(), ["close_issue 3 Completed", "close_milestone 1"]);
    assert_eq!(fake_milestone(&plan, 1).state, "closed");
    let task = plan.h.fake.lock().issues.iter().find(|i| i.number == 3).cloned().unwrap();
    assert_eq!(task.milestone, Some(1), "the issue stays in the milestone");
}

/// MPR-FR-MMLS, GDP-FR-SMOP: a state of `open` reopens a closed milestone,
/// also one that no plan issue names, and the milestone is in the plan again at
/// the next read.
#[test]
fn a_reopen_reopens_a_closed_milestone() {
    let plan = setup();
    let mut closed = milestone(2, None, "closed");
    closed.title = "Closed one".into();
    plan.h.fake.lock().milestones.push(closed);
    let proposal = record(&plan, vec![milestone_row("m", 2, vec![state_change("closed", "open")])]);
    let decided = accept(&plan, &proposal, "m").unwrap();
    assert_eq!(state_of(&decided, "m"), RowState::Accepted, "{:?}", row_of(&decided, "m").error);
    assert_eq!(plan.h.fake.writes(), ["reopen_milestone 2"]);
    assert_eq!(fake_milestone(&plan, 2).state, "open");
    let plan_now = crate::delivery::github::load_plan_impl(&plan.app(), true).unwrap();
    assert!(plan_now.document.items.iter().any(|i| i.id == "milestone-2"));
}

/// MPR-FR-MMLS: a reopen that GitHub refuses fails the row with the typed
/// error of the write, and the milestone stays closed.
#[test]
fn a_refused_reopen_fails_the_row() {
    let plan = setup();
    plan.h.fake.lock().milestones[0].state = "closed".into();
    let proposal = record(&plan, vec![milestone_row("m", 1, vec![state_change("closed", "open")])]);
    plan.h.fake.lock().writes_before_failure = Some(0);
    let decided = accept(&plan, &proposal, "m").unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Failed);
    assert_eq!(row.error.as_ref().unwrap().code, "github_request_failed");
    assert_eq!(fake_milestone(&plan, 1).state, "closed");
}

/// MPR-FR-MDEP, MPR-FR-MDAP: an issue row that names a milestone row waits for
/// it. Once the milestone is created, the issue uses the number of the new
/// milestone.
#[test]
fn an_issue_waits_for_its_milestone_row_and_uses_the_real_milestone() {
    let plan = setup();
    let proposal = record(
        &plan,
        vec![
            new_milestone_row("m1", "Beta"),
            create_row("i1", issue_in_new_milestone("Build", "m1")),
            modify_row("i2", 2, vec![change("milestone", json!({ "row": "m1" }))]),
        ],
    );
    let listed_now = &listed(&plan)[0];
    let block = row_of(listed_now, "i1").blocked_by.clone().unwrap();
    assert_eq!(
        block,
        RowBlock { row_key: "m1".into(), reason: RowState::Waiting, on: BlockOn::Milestone }
    );
    assert!(row_of(listed_now, "i2").blocked_by.is_some());
    for key in ["i1", "i2"] {
        let refused = accept(&plan, &proposal, key).unwrap_err();
        assert_eq!(refused.code, "milestone_not_accepted");
        assert!(refused.message.contains("waiting"));
    }
    assert!(plan.h.fake.writes().is_empty(), "a refusal writes nothing");
    let made = accept(&plan, &proposal, "m1").unwrap();
    assert_eq!(row_of(&made, "i1").blocked_by, None, "the issue is free");
    let created = accept(&plan, &proposal, "i1").unwrap();
    let number = row_of(&created, "i1")
        .result
        .as_ref()
        .unwrap()
        .issue_number
        .clone()
        .unwrap()
        .as_u64()
        .unwrap();
    let issues = plan.h.fake.lock().issues.clone();
    assert_eq!(issues.iter().find(|i| i.number == number).unwrap().milestone, Some(2));
    let changed = accept(&plan, &proposal, "i2").unwrap();
    assert_eq!(state_of(&changed, "i2"), RowState::Accepted, "{:?}", row_of(&changed, "i2").error);
    assert!(plan.h.fake.writes().contains(&"set_milestone 2 Some(2)".to_string()));
}

/// MPR-FR-MDEP: a milestone row that is rejected or failed leaves the issue
/// row blocked for good, with the reason. The author can still reject it.
#[test]
fn a_rejected_or_failed_milestone_row_blocks_its_issue_for_good() {
    let plan = setup();
    let proposal = record(
        &plan,
        vec![
            new_milestone_row("rejected", "Alpha"),
            create_row("a", issue_in_new_milestone("A", "rejected")),
            new_milestone_row("failed", "Milestone 1"),
            create_row("b", issue_in_new_milestone("B", "failed")),
        ],
    );
    reject(&plan, &proposal, "rejected").unwrap();
    let refused = accept(&plan, &proposal, "a").unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.message.contains("rejected")),
        ("milestone_not_accepted", true)
    );
    let failed = accept(&plan, &proposal, "failed").unwrap();
    assert_eq!(state_of(&failed, "failed"), RowState::Failed);
    assert_eq!(
        row_of(&failed, "b").blocked_by,
        Some(RowBlock {
            row_key: "failed".into(),
            reason: RowState::Failed,
            on: BlockOn::Milestone
        })
    );
    let refused = accept(&plan, &proposal, "b").unwrap_err();
    assert!(refused.message.contains("failed"));
    for key in ["a", "b"] {
        let done = reject(&plan, &proposal, key).unwrap();
        assert_eq!(state_of(&done, key), RowState::Rejected);
    }
    assert!(plan.h.fake.writes().is_empty());
}

/// MPR-FR-MDEP: a row that waits for a parent row and for a milestone row is
/// blocked by its parent row first.
#[test]
fn the_parent_row_blocks_before_the_milestone_row() {
    let plan = setup();
    let mut child = issue_in_new_milestone("Child", "m");
    child.parent = Some(ParentRef::Row("p".into()));
    let proposal = record(
        &plan,
        vec![
            new_milestone_row("m", "Beta"),
            create_row("p", new_issue("Parent")),
            create_row("c", child),
        ],
    );
    let block = row_of(&listed(&plan)[0], "c").blocked_by.clone().unwrap();
    assert_eq!((block.row_key.as_str(), block.on), ("p", BlockOn::Parent));
    accept(&plan, &proposal, "p").unwrap();
    let block = row_of(&listed(&plan)[0], "c").blocked_by.clone().unwrap();
    assert_eq!((block.row_key.as_str(), block.on), ("m", BlockOn::Milestone));
}

/// MPR-FR-MWDR: an update that withdraws a milestone row that a remaining row
/// names is refused with `milestone_withdrawn`, and nothing changes.
#[test]
fn a_milestone_row_that_a_row_names_cannot_be_withdrawn() {
    let plan = setup();
    record(
        &plan,
        vec![new_milestone_row("m", "Beta"), create_row("i", issue_in_new_milestone("Build", "m"))],
    );
    let refused = update_map_plan_proposal(
        &plan.app(),
        &plan.discussion,
        vec![MapPlanUpdate::Withdraw("m".into())],
        Some(comment()),
    )
    .unwrap_err();
    assert_eq!(refused.code, "milestone_withdrawn");
    assert_eq!(listed(&plan)[0].rows.len(), 2);
    // With the dependent row gone too, the withdraw is allowed.
    let done = update_map_plan_proposal(
        &plan.app(),
        &plan.discussion,
        vec![MapPlanUpdate::Withdraw("i".into()), MapPlanUpdate::Withdraw("m".into())],
        Some(comment()),
    );
    assert_eq!(done.unwrap_err().code, "no_row_left");
}
