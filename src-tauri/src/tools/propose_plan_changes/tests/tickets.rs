//! PPT-FR-OIMA to PPT-FR-WGHH: a row that takes an existing ticket into the plan.

use super::*;
use crate::delivery::github::tests::fake::issue;
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::map_plan::ParentRef;

/// The plan of the fixture, and the open ticket #290, which is not in it.
fn fixture(issue_type: Option<&str>) -> Fixture {
    let f = Fixture::new();
    let mut ticket = issue(290, issue_type);
    ticket.title = "Export hangs".into();
    ticket.body = "It hangs.\n\nHLD: FA-1".into();
    ticket.parent = Some(link(2, "open"));
    ticket.milestone = Some(1);
    f.plan.h.fake.lock().issues.push(ticket);
    f
}

fn take(key: &str, number: u64) -> Value {
    json!({ "key": key, "op": "create_issue", "from_ticket": number })
}

fn text_of(parent: &str) -> Value {
    json!({ "key": "a", "op": "new_task", "name": "End it", "body": "It must end.", "parent_row": parent })
}

// PPT-FR-OIMA, PPT-FR-GOCD, PPT-FR-HVOO: a row with a number alone is the ticket as it
// stands, in one package with its task, for a defect and for a task. The tool writes
// nothing.
#[test]
fn a_row_starts_from_its_ticket() {
    for issue_type in ["Bug", "Task"] {
        let f = fixture(Some(issue_type));
        f.rows(json!([take("t", 290), text_of("t")])).unwrap();
        let proposal = &f.proposals()[0];
        let row = create_fields(&proposal.rows[0]);
        assert_eq!((row.title.as_str(), row.body.as_deref()), ("Export hangs", Some("It hangs.")));
        assert_eq!(row.issue_type.as_deref(), Some(issue_type));
        assert_eq!(row.parent, Some(ParentRef::Issue(2.into())));
        assert_eq!(row.milestone.as_ref().map(|m| m.title.as_str()), Some("Milestone 1"));
        assert_eq!(row.hld, Some(vec!["FA-1".to_string()]));
        let ticket = row.ticket.as_ref().unwrap();
        assert_eq!((ticket.number, ticket.in_plan, &ticket.title), (290, false, &row.title));
        assert!(f.plan.h.fake.writes().is_empty());
    }
}

// PPT-FR-MADM, PPT-FR-HVOO, PPT-FR-OIMA: a milestone and a parent outside the plan stay
// on the ticket, which keeps them for the compare. A ticket of the plan says so, and the
// author can want a task ticket with no text.
#[test]
fn a_row_shows_only_places_of_the_plan() {
    let f = fixture(Some("Bug"));
    {
        let mut fake = f.plan.h.fake.lock();
        let ticket = fake.issues.iter_mut().find(|i| i.number == 290).unwrap();
        (ticket.parent, ticket.milestone) = (Some(link(77, "open")), Some(99));
    }
    let mut alone = take("u", 3);
    alone["ticket_only"] = json!(true);
    f.rows(json!([take("t", 290), text_of("t"), alone])).unwrap();
    let proposal = &f.proposals()[0];
    let row = create_fields(&proposal.rows[0]);
    let ticket = row.ticket.as_ref().unwrap();
    assert_eq!((&row.parent, &row.milestone), (&None, &None));
    assert_eq!((&ticket.parent, &ticket.milestone), (&None, &None));
    assert_eq!((ticket.other_parent, ticket.other_milestone), (Some(77), Some(99)));
    let of_plan = |key: &str| proposal.rows.iter().find(|r| r.key == key).unwrap();
    assert!(create_fields(of_plan("u")).ticket.as_ref().unwrap().in_plan);
}

// PPT-FR-GOCD, PPT-FR-MADM: a value of the row is a change of the ticket, and the
// ticket keeps the value before. `null` removes one.
#[test]
fn a_value_of_the_row_changes_the_ticket() {
    let f = fixture(None);
    let mut row = take("t", 290);
    row.as_object_mut().unwrap().extend(
        json!({ "title": "The export must end", "type": "bug", "parent_issue": null, "labels": ["docs"] })
            .as_object()
            .unwrap()
            .clone(),
    );
    f.rows(json!([row, text_of("t")])).unwrap();
    let proposal = &f.proposals()[0];
    let row = create_fields(&proposal.rows[0]);
    let ticket = row.ticket.as_ref().unwrap();
    assert_eq!(
        (row.title.as_str(), ticket.title.as_str()),
        ("The export must end", "Export hangs")
    );
    assert_eq!((row.issue_type.as_deref(), ticket.issue_type.as_deref()), (Some("Bug"), None));
    assert_eq!((&row.parent, ticket.parent.clone()), (&None, Some(2.into())));
    assert_eq!(
        (row.body.as_deref(), row.labels.as_slice()),
        (Some("It hangs."), &["docs".to_string()][..])
    );
}

// PPT-FR-SQOK, PPT-FR-MADM, PPT-FR-HVOO: each ticket that a row cannot take has its
// refusal, and nothing is recorded.
#[test]
fn a_ticket_that_cannot_be_taken_is_refused() {
    let f = fixture(Some("Task"));
    {
        let mut fake = f.plan.h.fake.lock();
        fake.pull_requests.push(294);
        fake.issues.push(issue(291, None));
        let mut closed = issue(292, Some("Bug"));
        closed.state = "closed".into();
        fake.issues.push(closed);
    }
    let made = crate::tasks::create_task_impl(&f.plan.h.root(), Some("Relay"), None).unwrap();
    crate::factory::orchestrator::ops_publish::attach_task(
        &f.plan.app(),
        &crate::logging::BUFFER,
        &crate::factory::orchestrator::effects::LiveEffects,
        "issue-3",
        &made.task.id,
    )
    .unwrap();
    for (what, rows, code) in [
        ("a pull request", json!([take("t", 294)]), "not_a_ticket"),
        ("no issue", json!([take("t", 999)]), "not_a_ticket"),
        ("closed", json!([take("t", 292), text_of("t")]), "ticket_is_closed"),
        ("no Type", json!([take("t", 291), text_of("t")]), "ticket_needs_type"),
        ("a task with no text", json!([take("t", 290)]), "task_needs_text"),
        ("a task with its text", json!([take("t", 3), text_of("t")]), "ticket_is_planned"),
        ("one ticket two times", json!([take("t", 290), take("u", 290)]), "bad_rows"),
        (
            "another op",
            json!([{ "key": "t", "op": "modify_issue", "number": 3, "from_ticket": 290 }]),
            "bad_rows",
        ),
    ] {
        assert_eq!(refused(f.rows(rows)).code, code, "{what}");
    }
    f.plan.h.fake.lock().types.clear();
    let mut typed = take("t", 291);
    typed["type"] = json!("Bug");
    let refusal = refused(f.rows(json!([typed, text_of("t")])));
    assert_eq!((refusal.code, refusal.message.as_str()), ("unknown_type", rows::NO_TYPES));
    f.plan.h.fake.lock().read_error = Some("github_unreachable".into());
    let rows = json!([take("t", 290), text_of("t")]);
    assert_eq!(refused(f.rows(rows)).code, "ticket_not_readable");
    assert!(f.proposals().is_empty());
}

// PPT-FR-WGHH: a Flow plan takes a ticket too, with no request but its read. A Flow item
// that names the ticket is the ticket in the plan already.
#[test]
fn a_flow_plan_takes_a_ticket() {
    let f = fixture(Some("Bug"));
    let flow = |items: &str| {
        let text = format!(r#"{{ "version": 3, "items": [{items}], "edges": [] }}"#);
        f.plan.h.write(".synthesis/plan.flow", &text);
    };
    flow("");
    f.plan.h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
    f.rows(json!([take("t", 290), text_of("t")])).unwrap();
    let proposal = &f.proposals()[0];
    let row = create_fields(&proposal.rows[0]);
    assert_eq!(
        (&row.title, &row.parent, &row.milestone),
        (&"Export hangs".to_string(), &None, &None)
    );
    f.decide_all();
    flow(
        r#"{ "id": "d1", "kind": "defect", "name": "X", "description": "Ticket: https://github.com/acme/widgets/issues/290" }"#,
    );
    let refusal = refused(f.rows(json!([take("t", 290), text_of("t")])));
    assert_eq!(refusal.code, "ticket_is_planned");
}

// PPT-FR-SQOK, PPT-FR-KOTV: an update sees the ticket of a row that it keeps.
#[test]
fn an_update_takes_no_ticket_a_second_time() {
    let f = fixture(Some("Bug"));
    f.rows(json!([take("t", 290), text_of("t")])).unwrap();
    let add = |row: Value| {
        let key = row["key"].clone();
        json!({ "rationale": RATIONALE, "updates": [{ "action": "add", "key": key, "row": row }] })
    };
    assert_eq!(refused(f.call(add(take("u", 290)))).code, "bad_rows");
    let change = json!({ "key": "a", "op": "new_task", "name": "End it now", "body": "End.", "parent_row": "t" });
    f.call(json!({ "rationale": RATIONALE, "updates": [{ "action": "change", "key": "a", "row": change }] }))
        .unwrap();
}
