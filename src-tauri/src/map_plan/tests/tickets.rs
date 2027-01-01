//! MPR-FR-XTPU to MPR-FR-QQCB, MPR-FR-VIAQ, GDP-FR-EBKS to GDP-FR-AURA: a row that
//! takes an existing ticket into the plan.

use super::*;
use crate::delivery::github::tests::fake::{issue, link, FakeState};
use crate::delivery::settings::DeliverySettings;
use crate::flow_validation::model::FlowDocument;
use crate::map_plan::flow_rows::apply_to_document;

/// A plan with the ticket #50, an open issue with no Type that is not in it, and the
/// row that takes it.
fn taking(plan: &Plan, change: impl FnOnce(&mut CreateIssueFields)) -> MapPlanRow {
    let mut ticket = issue(50, None);
    ticket.title = "Export hangs".into();
    ticket.body = "It hangs.".into();
    plan.h.fake.lock().issues.push(ticket.clone());
    let ticket = TicketRef::of_issue(&ticket, false);
    let mut fields = CreateIssueFields {
        body: Some(ticket.body.clone()),
        issue_type: Some("Bug".into()),
        ticket: Some(Box::new(ticket)),
        ..new_issue("Export hangs")
    };
    change(&mut fields);
    create_row("t", fields)
}

fn settled(fields: &mut CreateIssueFields) {
    fields.title = "The export must end".into();
    fields.body = Some("It must end.".into());
    fields.labels = vec!["docs".into()];
    fields.parent = Some(ParentRef::Issue(2.into()));
    fields.hld = Some(vec!["FA-1".into()]);
}

fn in_project(fake: &FakeState) -> usize {
    use crate::delivery::github::tests::fake::Board;
    fake.board.iter().filter(|(_, _, b)| matches!(b, Board::Issue(50))).count()
}

// MPR-FR-XTPU, MPR-FR-BLSS, GDP-FR-EBKS, GDP-FR-AURA: the accept puts the ticket into
// the Project and writes the changed fields. It makes no issue. Where a write fails,
// the retry makes the writes that are left, at each point.
#[test]
fn an_accept_takes_the_ticket_and_a_retry_ends_it() {
    let mut points = std::collections::VecDeque::from([None]);
    let mut clean: Option<usize> = None;
    while let Some(fails_after) = points.pop_front() {
        let plan = setup();
        let row = taking(&plan, settled);
        let proposal = record(&plan, vec![row]);
        let writes_of_one = clean.unwrap_or_default();
        if let Some(count) = fails_after {
            let mut fake = plan.h.fake.lock();
            fake.writes_before_failure = Some(fake.writes + count);
            fake.failure_code = Some("github_unreachable".into());
            drop(fake);
            let failed = accept(&plan, &proposal, "t").unwrap();
            assert_eq!(state_of(&failed, "t"), RowState::Failed, "{fails_after:?}");
            assert!(row_of(&failed, "t").error.as_ref().unwrap().retryable, "{fails_after:?}");
            plan.h.fake.lock().writes_before_failure = None;
            retry_row(&plan.app(), &plan.discussion, &proposal.id, "t").unwrap();
        } else {
            accept(&plan, &proposal, "t").unwrap();
        }
        let done = &listed(&plan)[0];
        let row = row_of(done, "t");
        assert_eq!(row.state, RowState::Accepted, "{fails_after:?}: {:?}", row.error);
        let result = row.result.as_ref().unwrap();
        assert_eq!(result.issue_number, Some(50.into()));
        assert!(result.issue_url.as_ref().unwrap().ends_with("/issues/50"));
        let writes = plan.h.fake.writes();
        assert!(!writes.iter().any(|w| w.starts_with("create_issue")), "{writes:?}");
        let looked_up = |c: &String| c.starts_with("list_created_issues");
        assert!(!plan.h.fake.calls().iter().any(looked_up), "the ticket is known");
        if fails_after.is_some() {
            assert!(writes.len() <= writes_of_one + 1, "{fails_after:?}: {writes:?}");
        }
        let fake = plan.h.fake.lock();
        assert_eq!(in_project(&fake), 1, "{fails_after:?}");
        let now = fake.issues.iter().find(|i| i.number == 50).unwrap();
        assert_eq!(now.title, "The export must end", "{fails_after:?}");
        assert_eq!(now.body, "It must end.\n\nFrom the HLD: FA-1", "{fails_after:?}");
        assert_eq!(now.issue_type.as_deref(), Some("Bug"));
        assert_eq!(now.parent.as_ref().map(|p| p.number), Some(2));
        assert_eq!(fake.issue_labels[&50], ["docs"]);
        drop(fake);
        if fails_after.is_none() {
            clean = Some(writes.len());
            points.extend((0..writes.len()).map(Some));
            assert!(points.len() >= 6, "the Project, and each changed field: {writes:?}");
        }
    }
}

// MPR-FR-QQCB, MPR-FR-XTPU: an edit that gives the ticket its own text back writes
// neither the title nor the text.
#[test]
fn an_edit_can_keep_the_ticket_as_it_is() {
    let plan = setup();
    let row = taking(&plan, |f| {
        f.title = "Other".into();
        f.body = Some("Other".into());
    });
    let proposal = record(&plan, vec![row]);
    let edits = RowEdits {
        title: Some("Export hangs".into()),
        body: Some("It hangs.\r\n".into()),
        ..RowEdits::default()
    };
    let done =
        accept_row_with_edits(&plan.app(), &plan.discussion, &proposal.id, "t", Some(&edits))
            .unwrap();
    assert_eq!(state_of(&done, "t"), RowState::Accepted);
    let fake = plan.h.fake.lock();
    let now = fake.issues.iter().find(|i| i.number == 50).unwrap();
    assert_eq!((now.title.as_str(), now.body.as_str()), ("Export hangs", "It hangs."));
    drop(fake);
    assert_eq!(plan.h.fake.writes().len(), 2, "the Project and the Type");
}

// GDP-FR-SECQ, GDP-FR-EBKS: a ticket that the Project has already is not added again,
// and only its changed field is written.
#[test]
fn a_ticket_of_the_plan_takes_only_its_change() {
    let plan = setup();
    let ticket = issue(51, Some("Task"));
    plan.h.fake.board_issue(ticket.clone(), Some("Todo"));
    crate::delivery::github::load_plan_impl(&plan.app(), true).unwrap();
    let fields = CreateIssueFields {
        body: Some(ticket.body.clone()),
        issue_type: Some("Task".into()),
        ticket: Some(Box::new(TicketRef::of_issue(&ticket, true))),
        ..new_issue("Clear title")
    };
    let proposal = record(&plan, vec![create_row("t", fields)]);
    let done = accept(&plan, &proposal, "t").unwrap();
    assert_eq!(state_of(&done, "t"), RowState::Accepted);
    let writes = plan.h.fake.writes();
    assert!(writes.len() == 1 && writes[0].starts_with("update_issue 51"), "{writes:?}");
}

// MPR-FR-GCDK, MPR-FR-ZTHU, GDP-FR-SECQ: a ticket that changed, that closed, or that has no Type of
// the plan fails the row, and nothing is written. A comment on it changes nothing.
#[test]
fn a_ticket_that_moved_on_fails_the_row() {
    type Change = fn(&mut crate::delivery::github::adapter::TrackerIssue);
    for (what, change, keep_type, code) in [
        ("the text", (|i| i.body = "New.".into()) as Change, false, Some("changed_on_tracker")),
        ("the title", |i| i.title = "New".into(), false, Some("changed_on_tracker")),
        ("the Type", |i| i.issue_type = Some("Task".into()), false, Some("changed_on_tracker")),
        ("a parent, set", |i| i.parent = Some(link(1, "open")), false, Some("changed_on_tracker")),
        ("a milestone, set", |i| i.milestone = Some(2), false, Some("changed_on_tracker")),
        ("moved", |i| i.repo = "other".into(), false, Some("tracker_item_not_found")),
        ("closed", |i| i.state = "closed".into(), false, Some("ticket_closed")),
        ("no Type", |_| {}, true, Some("type_unmapped")),
        ("a comment", |_| {}, false, None),
    ] {
        let plan = setup();
        let row = taking(&plan, |f| {
            f.parent = Some(ParentRef::Issue(2.into()));
            f.milestone = Some(MilestoneRef { number: 1.into(), title: "Milestone 1".into() });
            if keep_type {
                f.issue_type = None;
            }
        });
        let proposal = record(&plan, vec![row]);
        {
            let mut fake = plan.h.fake.lock();
            let issue = fake.issues.iter_mut().find(|i| i.number == 50).unwrap();
            issue.updated_at = "2026-05-01T00:00:00Z".into();
            change(issue);
        }
        let done = accept(&plan, &proposal, "t").unwrap();
        let error = row_of(&done, "t").error.as_ref();
        assert_eq!(error.map(|e| e.code.as_str()), code, "{what}");
        assert!(error.is_none_or(|e| !e.retryable), "{what}");
        assert_eq!(plan.h.fake.writes().is_empty(), code.is_some(), "{what}");
    }
}

// MPR-FR-VIAQ: a Flow plan gets one item with a line for the ticket. A second item for
// the same ticket is refused.
// MPR-FR-WQHB: a text of an agent gives an item no ticket line and takes none away.
#[test]
fn a_flow_item_names_its_ticket() {
    let plan = setup();
    let row = taking(&plan, |_| {});
    let RowFields::CreateIssue(fields) = &row.fields else { unreachable!() };
    let url = fields.ticket.as_ref().unwrap().url.clone();
    let mut proposal = record(&plan, vec![row]);
    let (mut doc, settings) = (FlowDocument::default(), DeliverySettings::default());
    let made = apply_to_document(&mut doc, &settings, &proposal, 0).unwrap();
    assert_eq!(made.issue_url.as_ref(), Some(&url));
    let line = format!("Ticket: {url}");
    assert_eq!(doc.items[0].description, Some(format!("It hangs.\n\n{line}")));
    let again = apply_to_document(&mut doc, &settings, &proposal, 0).unwrap_err();
    assert_eq!((again.code.as_str(), doc.items.len()), ("already_in_plan", 1));

    let foreign = "Ticket: https://github.com/acme/widgets/issues/7";
    let mut change = change("body", json!(format!("New text.\n{foreign}\nTicket: PAY-12")));
    change.before = json!(doc.items[0].description);
    let mut edit = modify_row("m", 1, vec![change]);
    if let RowFields::ModifyIssue(fields) = &mut edit.fields {
        fields.number = doc.items[0].id.as_str().into();
    }
    proposal.rows = vec![edit];
    apply_to_document(&mut doc, &settings, &proposal, 0).unwrap();
    assert_eq!(doc.items[0].description, Some(format!("New text.\nTicket: PAY-12\n\n{line}")));

    let plain = |fields: &mut CreateIssueFields| {
        fields.ticket = None;
        fields.body = Some(format!("Copied.\n\n{foreign}"));
    };
    proposal.rows = vec![taking(&plan, plain)];
    apply_to_document(&mut doc, &settings, &proposal, 0).unwrap();
    assert_eq!(doc.items[1].description.as_deref(), Some("Copied."));
}
