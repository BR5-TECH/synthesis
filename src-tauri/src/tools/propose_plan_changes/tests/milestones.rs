//! PPT-FR-MCRT to PPT-FR-MROW, PPT-FR-FFML, PPT-FR-DGAA: the milestone rows of
//! `propose_plan_changes`, and the rows that name a milestone row.

use super::updates::{add, change, withdraw};
use super::*;
use crate::delivery::github::tests::fake::milestone;
use crate::map_plan::{CreateMilestoneFields, ModifyMilestoneFields};

fn new_milestone(key: &str, title: &str) -> Value {
    json!({ "key": key, "op": "create_milestone", "title": title })
}

fn change_milestone(key: &str, number: i64, fields: Value) -> Value {
    let mut row = json!({ "key": key, "op": "modify_milestone", "number": number });
    row.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    row
}

fn issue_in(key: &str, title: &str, milestone_row: &str) -> Value {
    json!({ "key": key, "op": "create_issue", "title": title, "milestone_row": milestone_row })
}

fn create_milestone_fields(row: &crate::map_plan::MapPlanRow) -> &CreateMilestoneFields {
    match &row.fields {
        RowFields::CreateMilestone(fields) => fields,
        other => panic!("a create milestone row, found {other:?}"),
    }
}

fn modify_milestone_fields(row: &crate::map_plan::MapPlanRow) -> &ModifyMilestoneFields {
    match &row.fields {
        RowFields::ModifyMilestone(fields) => fields,
        other => panic!("a modify milestone row, found {other:?}"),
    }
}

/// A closed milestone 2 with no issue, which the plan does not name.
fn with_closed_milestone(f: &Fixture) {
    let mut closed = milestone(2, None, "closed");
    closed.title = "Old plan".into();
    f.plan.h.fake.lock().milestones.push(closed);
}

// PPT-FR-MCRT, PPT-FR-FFML: a `create_milestone` row is recorded with its title,
// description, and due date. The call writes nothing to GitHub.
#[test]
fn a_new_milestone_is_recorded() {
    let f = Fixture::new();
    f.plan.h.fake.lock().calls.clear();
    let out = f
        .rows(json!([{
            "key": "m", "op": "create_milestone", "title": " Beta ",
            "description": "The beta", "due": "2028-02-29",
        }]))
        .unwrap();
    assert_eq!(out, json!({ "proposed": true, "rows": 1 }));
    let row = f.only_row();
    let fields = create_milestone_fields(&row);
    assert_eq!(
        (fields.title.as_str(), fields.description.as_deref(), fields.due.as_deref()),
        ("Beta", Some("The beta"), Some("2028-02-29"))
    );
    assert!(f.plan.h.fake.writes().is_empty());
}

// PPT-FR-MCRT, PPT-FR-ELJI: a blank title, a due date that is no calendar date
// of the form, and a title that another milestone has are refused. The title
// compares without case, and a closed milestone counts.
#[test]
fn a_new_milestone_follows_the_rules_of_its_fields() {
    let f = Fixture::new();
    with_closed_milestone(&f);
    assert_eq!(refused(f.rows(json!([new_milestone("m", "  ")]))).code, "blank_title");
    for due in ["2027-02-30", "31/01/2027", "2027-1-5", "2027-13-01", "2027-02-29", "tomorrow"] {
        let refusal = refused(
            f.rows(json!([{ "key": "m", "op": "create_milestone", "title": "T", "due": due }])),
        );
        assert_eq!(refusal.code, "bad_due", "{due}");
        assert_eq!(refusal.message, "`due` is a date in the form YYYY-MM-DD.");
    }
    for title in [" milestone 1", "OLD PLAN"] {
        let refusal = refused(f.rows(json!([new_milestone("m", title)])));
        assert_eq!(refusal.code, "milestone_title_taken", "{title}");
        assert_eq!(refusal.kind, ToolErrorKind::InvalidArgs);
        assert!(refusal.retryable);
    }
    assert!(f.proposals().is_empty());
}

// PPT-FR-MCRT: two milestone rows of one call with the same title, and a rename
// to the title of a new milestone, are refused. The second row is the one that
// is refused.
#[test]
fn a_title_that_another_row_of_the_call_has_is_refused() {
    let f = Fixture::new();
    let refusal = refused(f.rows(json!([new_milestone("a", "Beta"), new_milestone("b", "beta ")])));
    assert_eq!(refusal.code, "milestone_title_taken");
    let refusal = refused(f.rows(json!([
        new_milestone("a", "Beta"),
        change_milestone("b", 1, json!({ "title": "BETA" })),
    ])));
    assert_eq!(refusal.code, "milestone_title_taken");
    assert!(f.proposals().is_empty());
}

// PPT-FR-MROW: a stray field of another `op` on a milestone row is `bad rows`,
// and a milestone field on an issue row is too.
#[test]
fn a_stray_field_on_a_milestone_row_is_refused() {
    let f = Fixture::new();
    for row in [
        json!({ "key": "m", "op": "create_milestone", "title": "T", "body": "x" }),
        json!({ "key": "m", "op": "create_milestone", "title": "T", "state": "closed" }),
        json!({ "key": "m", "op": "create_milestone", "title": "T", "labels": ["bug"] }),
        json!({ "key": "m", "op": "create_milestone", "title": "T", "milestone_row": "x" }),
        change_milestone("m", 1, json!({ "type": "Task" })),
        change_milestone("m", 1, json!({ "close_reason": "completed" })),
        json!({ "key": "m", "op": "create_issue", "title": "T", "due": "2027-01-01" }),
        modify("m", 2, json!({ "state": "closed" })),
        json!({ "key": "m", "op": "new_change", "name": "n", "body": "b", "description": "d" }),
    ] {
        assert_eq!(refused(f.rows(json!([row.clone()]))).code, "bad_rows", "{row}");
    }
    assert_eq!(
        refused(f.rows(json!([json!({ "key": "m", "op": "modify_milestone", "title": "T" })])))
            .code,
        "bad_rows"
    );
}

// PPT-FR-MMOD, PPT-FR-MSWR, MPR-FR-MSTL: a change is recorded with the
// `updated_at` of the milestone, the value before and the value after of each
// changed field, and the counts of its plan issues. `null` removes the due date.
#[test]
fn a_milestone_change_records_its_base_and_its_changes() {
    let f = Fixture::new();
    f.rows(json!([change_milestone(
        "m",
        1,
        json!({ "title": "Renamed", "description": "New words", "due": null }),
    )]))
    .unwrap();
    let row = f.only_row();
    let fields = modify_milestone_fields(&row);
    assert_eq!(fields.number, 1);
    assert_eq!(fields.title, "Milestone 1");
    assert_eq!(fields.base_updated_at, "2026-01-02T00:00:01Z");
    assert_eq!((fields.open_issues, fields.closed_issues), (1, 0));
    let by_field = |name: &str| fields.changes.iter().find(|c| c.field == name).unwrap();
    assert_eq!(by_field("title").before, json!("Milestone 1"));
    assert_eq!(by_field("title").after, json!("Renamed"));
    assert_eq!(by_field("description").before, json!(""));
    assert_eq!(by_field("due").before, json!("2026-12-01"));
    assert_eq!(by_field("due").after, Value::Null);
}

// PPT-FR-MMOD: a number that is no milestone of the repository, a bad state,
// and a row that changes nothing, a `state` equal to the state included.
#[test]
fn a_milestone_change_is_checked_against_the_milestone() {
    let f = Fixture::new();
    let missing = refused(f.rows(json!([change_milestone("m", 99, json!({ "title": "T" }))])));
    assert_eq!(missing.code, "not_a_milestone");
    assert_eq!(missing.kind, ToolErrorKind::NotFound);
    assert_eq!(missing.message, "Milestone number 99 is not a milestone of the repository.");
    let bad = refused(f.rows(json!([change_milestone("m", 1, json!({ "state": "done" }))])));
    assert_eq!(bad.code, "bad_state");
    for same in [
        json!({ "state": "open" }),
        json!({ "title": "Milestone 1" }),
        json!({ "due": "2026-12-01" }),
    ] {
        let refusal = refused(f.rows(json!([change_milestone("m", 1, same.clone())])));
        assert_eq!(refusal.code, "no_change", "{same}");
        assert_eq!(refusal.message, "Row 1 changes nothing in milestone 1 as it stands.");
    }
    let taken = {
        with_closed_milestone(&f);
        refused(f.rows(json!([change_milestone("m", 1, json!({ "title": "old plan" }))])))
    };
    assert_eq!(taken.code, "milestone_title_taken");
    assert!(f.proposals().is_empty());
}

// PPT-FR-MCLR: a close of a milestone that holds an open plan issue is
// refused, and the refusal names the issue. A milestone with no open plan
// issue closes.
#[test]
fn a_close_with_open_plan_issues_is_refused() {
    let f = Fixture::new();
    let refusal = refused(f.rows(json!([change_milestone("m", 1, json!({ "state": "closed" }))])));
    assert_eq!(refusal.code, "milestone_has_open_issues");
    assert_eq!(refusal.kind, ToolErrorKind::InvalidArgs);
    assert!(refusal.retryable);
    assert!(refusal.message.contains("#3"), "{}", refusal.message);
    assert!(f.proposals().is_empty());
    f.plan.h.fake.lock().milestones.push(milestone(2, None, "open"));
    f.plan.refresh();
    f.rows(json!([change_milestone("m", 2, json!({ "state": "closed" }))])).unwrap();
}

// PPT-FR-MCLR: an issue that a row of the same call closes counts as closed.
// The row records the counts after that close, and the tool closes nothing.
#[test]
fn an_issue_that_the_same_call_closes_counts_as_closed() {
    let f = Fixture::new();
    f.plan.h.fake.lock().calls.clear();
    f.rows(json!([
        change_milestone("m", 1, json!({ "state": "closed" })),
        modify("i", 3, json!({ "close_reason": "completed" })),
    ]))
    .unwrap();
    let rows = f.proposals()[0].rows.clone();
    let fields = modify_milestone_fields(&rows[0]);
    assert_eq!((fields.open_issues, fields.closed_issues), (0, 1));
    assert!(f.plan.h.fake.writes().is_empty());
    // A row that closes with `not_planned` counts too.
    f.decide_all();
    f.rows(json!([
        change_milestone("m", 1, json!({ "state": "closed" })),
        modify("i", 3, json!({ "close_reason": "not_planned" })),
    ]))
    .unwrap();
}

// PPT-FR-MCLR, PPT-FR-KOTV: the rows of an open proposal that the update keeps
// count, and a row that the update withdraws or changes does not.
#[test]
fn an_update_counts_the_closes_of_the_rows_it_keeps() {
    let f = Fixture::new();
    f.in_one_turn();
    f.rows(json!([modify("i", 3, json!({ "close_reason": "completed" })), draft("d")])).unwrap();
    f.updates(json!([add("m", change_milestone("m", 1, json!({ "state": "closed" })))])).unwrap();
    assert_eq!(f.keys(), ["i", "d", "m"]);
    let refusal = refused(f.updates(json!([
        withdraw("i"),
        change("m", change_milestone("m", 1, json!({ "state": "closed" }))),
    ])));
    assert_eq!(refusal.code, "milestone_has_open_issues");
    assert!(refusal.message.starts_with("Update 2 of 2: Row 2: "), "{}", refusal.message);
    assert_eq!(f.keys(), ["i", "d", "m"], "nothing changed");
}

// PPT-FR-MRPN, PPT-FR-MMOD: a state of `open` on a closed milestone reopens it.
#[test]
fn a_reopen_is_recorded() {
    let f = Fixture::new();
    with_closed_milestone(&f);
    f.rows(json!([change_milestone("m", 2, json!({ "state": "open" }))])).unwrap();
    let row = f.only_row();
    let fields = modify_milestone_fields(&row);
    let state = fields.changes.iter().find(|c| c.field == "state").unwrap();
    assert_eq!((state.before.clone(), state.after.clone()), (json!("closed"), json!("open")));
}

// PPT-FR-MSRW: `milestone_row` names an earlier `create_milestone` row, for a
// new issue and for a changed issue.
#[test]
fn an_issue_names_its_milestone_row() {
    let f = Fixture::new();
    f.rows(json!([
        new_milestone("m", "Beta"),
        issue_in("i", "Build", "m"),
        modify("c", 2, json!({ "milestone_row": "m" })),
    ]))
    .unwrap();
    let rows = f.proposals()[0].rows.clone();
    assert_eq!(create_fields(&rows[1]).milestone_row.as_deref(), Some("m"));
    assert_eq!(create_fields(&rows[1]).milestone, None);
    let change = modify_fields(&rows[2]).changes.iter().find(|c| c.field == "milestone").unwrap();
    assert_eq!(change.after, json!({ "row": "m" }));
}

// PPT-FR-MSRW: another key, a later row, a `create_issue` row, a row that gives
// `milestone` as well, and `milestone: null` as well are refused.
#[test]
fn a_bad_milestone_row_is_refused() {
    let f = Fixture::new();
    for rows in [
        json!([issue_in("i", "Build", "nope")]),
        json!([issue_in("i", "Build", "m"), new_milestone("m", "Beta")]),
        json!([create("p", "Parent"), issue_in("i", "Build", "p")]),
    ] {
        assert_eq!(refused(f.rows(rows.clone())).code, "bad_milestone_row", "{rows}");
    }
    let both = json!([new_milestone("m", "Beta"), {
        "key": "i", "op": "create_issue", "title": "T", "milestone": "Milestone 1", "milestone_row": "m",
    }]);
    assert_eq!(refused(f.rows(both)).code, "bad_rows");
    let null = json!([
        new_milestone("m", "Beta"),
        modify("i", 2, json!({ "milestone": null, "milestone_row": "m" }))
    ]);
    assert_eq!(refused(f.rows(null)).code, "bad_rows");
    let refusal = refused(f.rows(json!([issue_in("i", "Build", "nope")])));
    assert_eq!(
        refusal.message,
        "`milestone_row` of row 1 must name the `key` of an earlier `create_milestone` row."
    );
    // The `milestone` that names a milestone by title stays as it was.
    f.rows(json!([{ "key": "i", "op": "create_issue", "title": "T", "milestone": "Milestone 1" }]))
        .unwrap();
}

// PPT-FR-MROW, PPT-FR-JDUV: a `change` cannot change the `op` of a row, a new
// milestone row can be added, and a milestone row that another row names
// cannot be withdrawn while that row stays.
#[test]
fn milestone_rows_follow_the_rules_of_updates() {
    let f = Fixture::new();
    f.in_one_turn();
    f.rows(json!([new_milestone("m", "Beta"), issue_in("i", "Build", "m")])).unwrap();
    let op =
        refused(f.updates(json!([change("m", change_milestone("m", 1, json!({ "title": "T" })))])));
    assert_eq!(op.code, "op_changed");
    let kept = refused(f.updates(json!([withdraw("m")])));
    assert_eq!(kept.code, "bad_milestone_row");
    f.updates(json!([
        change(
            "m",
            json!({ "op": "create_milestone", "title": "Beta, later", "due": "2027-07-07" })
        ),
        add("n", new_milestone("n", "Gamma")),
    ]))
    .unwrap();
    assert_eq!(f.keys(), ["m", "i", "n"]);
    assert_eq!(create_milestone_fields(&f.row("m")).title, "Beta, later");
    // A title that a kept row has is taken.
    let taken = refused(f.updates(json!([add("o", new_milestone("o", "gamma"))])));
    assert_eq!(taken.code, "milestone_title_taken");
}

// PPT-FR-MCRT: a `change` that gives an earlier row the title of a later
// milestone row that the update keeps is refused, and nothing changes.
#[test]
fn a_change_cannot_take_the_title_of_a_kept_milestone_row() {
    let f = Fixture::new();
    f.in_one_turn();
    f.rows(json!([new_milestone("m", "Beta"), new_milestone("n", "Gamma")])).unwrap();
    let taken = refused(f.updates(json!([change("m", new_milestone("m", " gamma "))])));
    assert_eq!(taken.code, "milestone_title_taken");
    assert_eq!(create_milestone_fields(&f.row("m")).title, "Beta", "nothing changed");
    f.updates(json!([change("m", new_milestone("m", "Delta"))])).unwrap();
    assert_eq!(create_milestone_fields(&f.row("m")).title, "Delta");
}

// PPT-FR-MROW: milestone rows count toward the 20 rows of a call.
#[test]
fn milestone_rows_count_toward_twenty() {
    let f = Fixture::new();
    let rows: Vec<Value> =
        (0..21).map(|n| new_milestone(&format!("m{n}"), &format!("M{n}"))).collect();
    assert_eq!(refused(f.rows(json!(rows))).code, "bad_rows");
    let rows: Vec<Value> =
        (0..20).map(|n| new_milestone(&format!("m{n}"), &format!("M{n}"))).collect();
    assert_eq!(f.rows(json!(rows)).unwrap(), json!({ "proposed": true, "rows": 20 }));
}

// PPT-FR-FFML: the description names the new ops, `milestone_row`, and the
// close rule, and the schema describes each milestone field.
#[test]
fn the_description_names_the_milestone_ops_and_the_close_rule() {
    for word in [
        "`create_milestone`",
        "`modify_milestone`",
        "`milestone_row`",
        "`list_plan_milestones`",
        "A milestone with open plan issues cannot be closed",
        "propose rows that close those issues in the same batch",
    ] {
        assert!(DESCRIPTION.contains(word), "{word}");
    }
    let schema = parameters();
    let row = &schema["properties"]["rows"]["items"]["properties"];
    for field in ["milestone_row", "description", "due", "state"] {
        assert!(row[field]["description"].as_str().is_some_and(|d| !d.is_empty()), "{field}");
    }
    assert_eq!(row["state"]["enum"], json!(["open", "closed"]));
}

// PPT-FR-DGAA: a call with milestone rows logs the count of rows of each kind,
// and no title, description, or milestone name.
#[test]
fn a_milestone_call_is_logged_without_content() {
    static BUFFER: crate::logging::LogBuffer = crate::logging::LogBuffer::new();
    let f = Fixture::new();
    let rows = json!([
        { "key": "m", "op": "create_milestone", "title": "ZEBRA-TITLE", "description": "ZEBRA-WORDS" },
        change_milestone("c", 1, json!({ "title": "ZEBRA-RENAME" })),
        issue_in("i", "ZEBRA-ISSUE", "m"),
    ]);
    run(&f.tool().with_buffer(&BUFFER), json!({ "rationale": RATIONALE, "rows": rows })).unwrap();
    let ai = BUFFER
        .query(
            &LogFilter {
                min_level: LogLevel::Debug,
                domains: vec![Domain::Ai],
                ..LogFilter::default()
            },
            None,
            1000,
        )
        .unwrap()
        .records;
    let info: Vec<_> = ai.iter().filter(|r| r.level == LogLevel::Info).collect();
    assert_eq!(info.len(), 1);
    assert_eq!(info[0].fields["createMilestoneRows"], 1);
    assert_eq!(info[0].fields["modifyMilestoneRows"], 1);
    assert_eq!(info[0].fields["createRows"], 1);
    f.decide_all();
    let refusal = refused(run(
        &f.tool().with_buffer(&BUFFER),
        json!({ "rationale": RATIONALE, "rows": [new_milestone("m", "ZEBRA-TITLE"), new_milestone("n", "zebra-title")] }),
    ));
    assert_eq!(refusal.code, "milestone_title_taken");
    assert!(!serde_json::to_string(
        &BUFFER
            .query(
                &LogFilter {
                    min_level: LogLevel::Debug,
                    domains: vec![Domain::Ai],
                    ..LogFilter::default()
                },
                None,
                1000
            )
            .unwrap()
            .records
    )
    .unwrap()
    .contains("ZEBRA"));
}
