//! MPR-FR-TVOR, MPR-FR-MKZB, MPR-FR-SKZQ, MPR-FR-CKKE, MPR-FR-IANE,
//! MPR-FR-NWEZ, GDP-FR-WIJB, GDP-FR-RXUD, GDP-FR-LQWE: the retry of a row that
//! failed for a temporary cause. A retry needs no agent, resumes from what the
//! earlier attempts wrote, and never creates a second issue for one row.

use super::super::follow_up::reset_deferred_for_test;
use super::super::reprepare::request_body;
use super::*;
use crate::delivery::github::http::retry::{ERR_OUTCOME_UNKNOWN, ERR_UNAVAILABLE};

fn retry(
    plan: &Plan,
    proposal: &MapPlanProposal,
    key: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    retry_row(&plan.app(), &plan.discussion, &proposal.id, key)
}

/// Fail each write after `after` writes with `code`.
fn fail_writes(plan: &Plan, after: usize, code: &str) {
    let mut fake = plan.h.fake.lock();
    fake.writes = 0;
    fake.writes_before_failure = Some(after);
    fake.failure_code = Some(code.into());
}

fn heal(plan: &Plan) {
    plan.h.fake.lock().writes_before_failure = None;
}

fn creates(plan: &Plan) -> usize {
    plan.h.fake.writes().iter().filter(|w| *w == "create_issue").count()
}

/// The issues of the fake with the title `title`.
fn issues_titled(plan: &Plan, title: &str) -> usize {
    plan.h.fake.lock().issues.iter().filter(|i| i.title == title).count()
}

// MPR-FR-TVOR, MPR-FR-MKZB, MPR-FR-SKZQ, GDP-FR-WIJB, GDP-FR-RXUD: a create
// whose Project add fails keeps the issue it made. The retry adds that issue
// to the Project and sets its parent, and creates nothing.
#[test]
fn a_retry_finishes_the_issue_that_the_failed_create_made() {
    let plan = setup();
    let mut fields = new_issue("Scheduler");
    fields.parent = Some(ParentRef::Issue(1.into()));
    let proposal = record(&plan, vec![create_row("a", fields)]);
    fail_writes(&plan, 1, ERR_UNAVAILABLE);
    let failed = accept(&plan, &proposal, "a").unwrap();
    let row = row_of(&failed, "a");
    assert_eq!(row.state, RowState::Failed);
    let error = row.error.as_ref().unwrap();
    assert_eq!(
        (error.code.as_str(), error.cause.as_deref()),
        ("partial_edit", Some(ERR_UNAVAILABLE))
    );
    assert!(error.retryable);
    let progress = row.progress.clone().unwrap();
    let issue = progress.issue.unwrap();
    assert_eq!((issue.number, issue.project_item, issue.parent), (101, false, false));
    assert!(progress.first_attempt_at.is_some());
    assert_eq!(listed(&plan)[0].rows[0].progress, row.progress, "the progress is stored");

    heal(&plan);
    let done = retry(&plan, &proposal, "a").unwrap();
    let row = row_of(&done, "a");
    assert_eq!(row.state, RowState::Accepted);
    assert_eq!((row.error.clone(), row.progress.clone()), (None, None));
    assert_eq!(row.result.as_ref().unwrap().issue_number, Some(101.into()));
    assert_eq!(creates(&plan), 1, "one create for the row: {:?}", plan.h.fake.writes());
    let writes = plan.h.fake.writes();
    assert_eq!(writes.iter().filter(|w| w.starts_with("add_project_item")).count(), 2);
    assert!(writes.contains(&"set_parent 101 Some(1)".to_string()));
    assert_eq!(issues_titled(&plan, "Scheduler"), 1);
    assert!(plan.h.cache().unwrap().issue(101).is_some(), "the cache holds the issue");
}

// MPR-FR-CKKE, GDP-FR-LQWE, GDP-FR-WMQK: a create with no answer can have
// made the issue. The retry finds it by its title and does not create it
// again.
#[test]
fn a_retry_finds_the_issue_of_a_create_with_no_answer() {
    let plan = setup();
    let proposal = record(&plan, vec![create_row("a", new_issue("Waveform writer"))]);
    plan.h.fake.lock().create_lost = true;
    let failed = accept(&plan, &proposal, "a").unwrap();
    let row = row_of(&failed, "a");
    assert_eq!(row.error.as_ref().unwrap().code, ERR_OUTCOME_UNKNOWN);
    assert!(row.error.as_ref().unwrap().retryable);
    let since = row.progress.as_ref().unwrap().first_attempt_at.clone().unwrap();
    assert!(row.progress.as_ref().unwrap().issue.is_none());

    let done = retry(&plan, &proposal, "a").unwrap();
    assert_eq!(state_of(&done, "a"), RowState::Accepted);
    assert_eq!(creates(&plan), 1);
    assert_eq!(issues_titled(&plan, "Waveform writer"), 1);
    assert!(plan.h.fake.calls().contains(&format!("list_created_issues {since}")));
}

// MPR-FR-CKKE, GDP-FR-LQWE: where the lookup finds no issue, the retry
// creates it once.
#[test]
fn a_retry_creates_the_issue_where_the_lookup_finds_none() {
    let plan = setup();
    let proposal = record(&plan, vec![create_row("a", new_issue("Clocks"))]);
    fail_writes(&plan, 0, ERR_OUTCOME_UNKNOWN);
    accept(&plan, &proposal, "a").unwrap();
    assert_eq!(issues_titled(&plan, "Clocks"), 0);
    heal(&plan);
    let done = retry(&plan, &proposal, "a").unwrap();
    assert_eq!(state_of(&done, "a"), RowState::Accepted);
    assert_eq!(issues_titled(&plan, "Clocks"), 1);
}

// MPR-FR-CKKE, GDP-FR-LQWE: a row that failed before progress was recorded
// looks from the creation of the proposal. Its `partial_edit` has no cause,
// so it is retryable.
#[test]
fn a_row_with_no_progress_looks_from_the_proposal() {
    let plan = setup();
    let proposal = record(&plan, vec![create_row("a", new_issue("Old"))]);
    fail_writes(&plan, 1, ERR_UNAVAILABLE);
    accept(&plan, &proposal, "a").unwrap();
    let store = plan.store();
    let mut stored = super::super::store::find(&store, &proposal.id).unwrap();
    stored.rows[0].progress = None;
    stored.rows[0].error = Some(RowError {
        code: "partial_edit".into(),
        message: "The edit stopped after 1 of its writes: GitHub refused the request.".into(),
        ..Default::default()
    });
    super::super::store::write(&store, &stored).unwrap();
    assert!(listed(&plan)[0].rows[0].error.as_ref().unwrap().retryable);

    heal(&plan);
    let done = retry(&plan, &proposal, "a").unwrap();
    assert_eq!(state_of(&done, "a"), RowState::Accepted);
    assert_eq!(creates(&plan), 1);
    assert!(plan.h.fake.calls().contains(&format!("list_created_issues {}", proposal.created_at)));
}

// MPR-FR-TVOR, MPR-FR-SKZQ, GDP-FR-RXUD: a change that stopped after its
// first field resumes with the fields that are not written, checked against
// the `updated_at` after the last write.
#[test]
fn a_retry_of_a_change_writes_only_the_fields_not_done() {
    let plan = setup();
    let changes = vec![change("title", json!("New title")), change("body", json!("New body"))];
    let proposal = record(&plan, vec![modify_row("m", 2, changes)]);
    fail_writes(&plan, 1, crate::github_polling::records::ERR_GITHUB_UNREACHABLE);
    let failed = accept(&plan, &proposal, "m").unwrap();
    let progress = row_of(&failed, "m").progress.clone().unwrap();
    assert_eq!(progress.fields_done, ["title"]);
    let after = plan.h.cache().unwrap().issue(2).unwrap().updated_at.clone();
    assert_eq!(progress.updated_at_after, Some(after));

    heal(&plan);
    plan.h.fake.lock().calls.clear();
    let done = retry(&plan, &proposal, "m").unwrap();
    let row = row_of(&done, "m");
    assert_eq!(row.state, RowState::Accepted);
    assert_eq!(
        row.result.as_ref().unwrap().applied_changes,
        Some(vec!["title".into(), "body".into()])
    );
    assert_eq!(plan.h.fake.writes(), ["update_issue 2"], "the body only");
    let made = plan.h.fake.lock().issues.iter().find(|i| i.number == 2).cloned().unwrap();
    assert_eq!((made.title.as_str(), made.body.as_str()), ("New title", "New body"));
}

// MPR-FR-SKZQ, MPR-FR-MKZB: a retry is refused for a waiting, an accepted, or
// a rejected row, and for a row that failed for a cause a retry cannot get
// past. A refusal writes nothing.
#[test]
fn a_retry_of_any_other_row_is_refused() {
    let plan = setup();
    let proposal = record(
        &plan,
        vec![
            modify_row("w", 2, vec![change("title", json!("A"))]),
            modify_row("p", 3, vec![change("title", json!("B"))]),
            draft_row("r", "R", "x"),
        ],
    );
    let refused = retry(&plan, &proposal, "w").unwrap_err();
    assert_eq!(refused.code, "row_not_retryable");
    reject(&plan, &proposal, "r").unwrap();
    assert_eq!(retry(&plan, &proposal, "r").unwrap_err().code, "row_not_retryable");
    fail_writes(&plan, 0, crate::github_polling::records::ERR_REQUEST_FAILED);
    let failed = accept(&plan, &proposal, "p").unwrap();
    assert!(!row_of(&failed, "p").error.as_ref().unwrap().retryable);
    plan.h.fake.lock().calls.clear();
    assert_eq!(retry(&plan, &proposal, "p").unwrap_err().code, "row_not_retryable");
    assert!(plan.h.fake.writes().is_empty());
    heal(&plan);
    accept(&plan, &proposal, "w").unwrap();
    assert_eq!(retry(&plan, &proposal, "w").unwrap_err().code, "row_not_retryable");
    assert_eq!(retry(&plan, &proposal, "none").unwrap_err().code, "row_not_found");
}

// MPR-FR-MKZB: a row error is retryable for the temporary codes, and for a
// `partial_edit` whose cause is one of them or that has no cause.
#[test]
fn which_errors_are_retryable() {
    let error = |code: &str, cause: Option<&str>| RowError {
        code: code.into(),
        cause: cause.map(str::to_string),
        ..Default::default()
    };
    for code in ["github_rate_limited", ERR_UNAVAILABLE, "github_unreachable", ERR_OUTCOME_UNKNOWN]
    {
        assert!(super::super::rules::retryable(&error(code, None)), "{code}");
        assert!(super::super::rules::retryable(&error("partial_edit", Some(code))), "{code}");
    }
    for code in
        ["github_request_failed", "changed_on_tracker", "label_unknown", "draft_create_failed"]
    {
        assert!(!super::super::rules::retryable(&error(code, None)), "{code}");
        assert!(!super::super::rules::retryable(&error("partial_edit", Some(code))), "{code}");
    }
    assert!(super::super::rules::retryable(&error("partial_edit", None)));
}

// MPR-FR-IANE, MPR-FR-SKZQ: the follow-up waits while a row can be retried,
// and starts once the retry applies the row.
#[test]
fn the_follow_up_waits_for_a_retryable_row() {
    reset_deferred_for_test();
    let plan = setup();
    let mut typed = new_issue("Typed");
    typed.issue_type = Some("Task".into());
    let proposal = record(&plan, vec![draft_row("d", "Relay", "x"), create_row("a", typed)]);
    accept(&plan, &proposal, "d").unwrap();
    fail_writes(&plan, 1, ERR_UNAVAILABLE);
    let failed = accept(&plan, &proposal, "a").unwrap();
    assert!(failed.follow_up_requested_at.is_none());
    assert!(plan.turns.lock().unwrap().is_empty(), "no turn while a row can be retried");
    heal(&plan);
    let done = retry(&plan, &proposal, "a").unwrap();
    assert!(done.follow_up_requested_at.is_some());
    assert_eq!(plan.turns.lock().unwrap().len(), 1);
}

// MPR-FR-YLKL, MPR-FR-SKZQ: a child row whose parent row failed is free once
// the retry applies the parent.
#[test]
fn a_child_is_free_once_its_parent_is_retried() {
    let plan = setup();
    let mut child = new_issue("Child");
    child.parent = Some(ParentRef::Row("parent".into()));
    let proposal =
        record(&plan, vec![create_row("parent", new_issue("Parent")), create_row("child", child)]);
    fail_writes(&plan, 1, ERR_UNAVAILABLE);
    let failed = accept(&plan, &proposal, "parent").unwrap();
    assert_eq!(row_of(&failed, "child").blocked_by.as_ref().unwrap().reason, RowState::Failed);
    heal(&plan);
    let done = retry(&plan, &proposal, "parent").unwrap();
    assert_eq!(row_of(&done, "child").blocked_by, None);
    assert_eq!(state_of(&accept(&plan, &proposal, "child").unwrap(), "child"), RowState::Accepted);
}

// MPR-FR-NWEZ: a re-prepare names the issue that a failed create made, and
// says where it is not on the Project, so the agent changes it.
#[test]
fn a_reprepare_names_the_issue_that_a_failed_create_made() {
    let plan = setup();
    let proposal = record(&plan, vec![create_row("a", new_issue("Orphan"))]);
    fail_writes(&plan, 1, crate::github_polling::records::ERR_REQUEST_FAILED);
    let failed = accept(&plan, &proposal, "a").unwrap();
    let body = request_body(&failed, "planner");
    assert!(body.contains("#101"), "{body}");
    assert!(body.contains("not on the Project"), "{body}");
    assert!(!body.contains("the new issue"), "{body}");
}

// MPR-FR-CKKE, GDP-FR-LQWE: two rows with one title. The retry of the second
// never takes the issue that the first row made, and makes its own.
#[test]
fn a_retry_never_takes_the_issue_of_another_row() {
    let plan = setup();
    let mut second = new_issue("Write tests");
    second.parent = Some(ParentRef::Issue(2.into()));
    let mut first = new_issue("Write tests");
    first.parent = Some(ParentRef::Issue(1.into()));
    let proposal = record(&plan, vec![create_row("a", first), create_row("b", second)]);
    let done = accept(&plan, &proposal, "a").unwrap();
    let first_number =
        row_of(&done, "a").result.as_ref().unwrap().issue_number.clone().unwrap().as_u64().unwrap();
    fail_writes(&plan, 0, ERR_OUTCOME_UNKNOWN);
    accept(&plan, &proposal, "b").unwrap();
    heal(&plan);
    let done = retry(&plan, &proposal, "b").unwrap();
    let second_number =
        row_of(&done, "b").result.as_ref().unwrap().issue_number.clone().unwrap().as_u64().unwrap();
    assert_ne!(first_number, second_number);
    assert_eq!(issues_titled(&plan, "Write tests"), 2);
    assert!(!plan.h.fake.writes().contains(&format!("set_parent {first_number} Some(2)")));
}

// MPR-FR-CKKE: a row that failed before progress was recorded keeps the
// creation of the proposal as the start of each lookup, also after a retry
// that failed again.
#[test]
fn a_second_retry_of_an_old_row_still_looks_from_the_proposal() {
    let plan = setup();
    let proposal = record(&plan, vec![create_row("a", new_issue("Old"))]);
    fail_writes(&plan, 1, ERR_UNAVAILABLE);
    accept(&plan, &proposal, "a").unwrap();
    let store = plan.store();
    let mut stored = super::super::store::find(&store, &proposal.id).unwrap();
    stored.rows[0].progress = None;
    stored.rows[0].error = Some(RowError { code: "partial_edit".into(), ..Default::default() });
    super::super::store::write(&store, &stored).unwrap();
    plan.h.fake.lock().read_error = Some(ERR_UNAVAILABLE.into());
    let failed = retry(&plan, &proposal, "a").unwrap();
    assert_eq!(state_of(&failed, "a"), RowState::Failed);
    assert_eq!(row_of(&failed, "a").progress, None, "a failed lookup records no later instant");
    plan.h.fake.lock().read_error = None;
    heal(&plan);
    plan.h.fake.lock().calls.clear();
    assert_eq!(state_of(&retry(&plan, &proposal, "a").unwrap(), "a"), RowState::Accepted);
    assert!(plan.h.fake.calls().contains(&format!("list_created_issues {}", proposal.created_at)));
    assert_eq!(creates(&plan), 0, "the second retry creates nothing");
    assert_eq!(issues_titled(&plan, "Old"), 1);
}

// GDP-FR-RXUD: a retry whose known issue no longer exists fails with
// `tracker_item_not_found`, and creates nothing.
#[test]
fn a_retry_of_an_issue_that_is_gone_creates_nothing() {
    let plan = setup();
    let proposal = record(&plan, vec![create_row("a", new_issue("Gone"))]);
    fail_writes(&plan, 1, ERR_UNAVAILABLE);
    accept(&plan, &proposal, "a").unwrap();
    heal(&plan);
    plan.h.fake.lock().issues.retain(|i| i.number != 101);
    let failed = retry(&plan, &proposal, "a").unwrap();
    assert_eq!(row_of(&failed, "a").error.as_ref().unwrap().code, "tracker_item_not_found");
    assert_eq!(creates(&plan), 1);
}

// GDP-FR-LQWE, MPR-FR-TVOR: a lookup that fails refuses, creates nothing, and
// the row keeps its progress for the next retry.
#[test]
fn a_failed_lookup_creates_nothing_and_keeps_the_progress() {
    let plan = setup();
    let proposal = record(&plan, vec![create_row("a", new_issue("Lookup"))]);
    plan.h.fake.lock().create_lost = true;
    let first = accept(&plan, &proposal, "a").unwrap();
    let progress = row_of(&first, "a").progress.clone();
    plan.h.fake.lock().read_error = Some(ERR_UNAVAILABLE.into());
    let failed = retry(&plan, &proposal, "a").unwrap();
    let row = row_of(&failed, "a");
    assert_eq!(
        (row.state, row.error.as_ref().unwrap().code.as_str()),
        (RowState::Failed, ERR_UNAVAILABLE)
    );
    assert_eq!(row.progress, progress);
    assert_eq!(creates(&plan), 1);
}

// GDP-FR-RXUD, MPR-FR-RTGH: a resumed change whose issue changed on GitHub
// after the partial write fails with `changed_on_tracker` and writes nothing.
#[test]
fn a_resumed_change_of_an_issue_that_changed_writes_nothing() {
    let plan = setup();
    let changes = vec![change("title", json!("T1")), change("body", json!("B1"))];
    let proposal = record(&plan, vec![modify_row("m", 2, changes)]);
    fail_writes(&plan, 1, ERR_UNAVAILABLE);
    accept(&plan, &proposal, "m").unwrap();
    heal(&plan);
    plan.h.fake.lock().issues.iter_mut().find(|i| i.number == 2).unwrap().updated_at =
        "2027-01-01T00:00:00Z".into();
    plan.h.fake.lock().calls.clear();
    let failed = retry(&plan, &proposal, "m").unwrap();
    assert_eq!(row_of(&failed, "m").error.as_ref().unwrap().code, "changed_on_tracker");
    assert!(plan.h.fake.writes().is_empty());
}

// MPR-FR-OMDY, MPR-FR-GIJN: a failed create whose issue GitHub can hold is the
// author's to retry: a re-prepare on demand is refused with `retry_first`.
#[test]
fn a_reprepare_waits_for_the_retry_of_an_unknown_create() {
    let plan = setup();
    let proposal = record(&plan, vec![create_row("a", new_issue("Maybe"))]);
    plan.h.fake.lock().create_lost = true;
    accept(&plan, &proposal, "a").unwrap();
    let refused = request_reprepare(&plan.app(), &plan.discussion, &proposal.id).unwrap_err();
    assert_eq!(refused.code, "retry_first");
    assert!(plan.turns.lock().unwrap().is_empty());
}

// MPR-FR-OMDY, MPR-FR-NWEZ: an automatic re-prepare names the changed issue
// and not the create whose issue GitHub can hold.
#[test]
fn a_reprepare_does_not_name_an_unknown_create() {
    let plan = setup();
    let mut stale = modify_row("m", 2, vec![change("title", json!("T"))]);
    if let RowFields::ModifyIssue(f) = &mut stale.fields {
        f.base_updated_at = "2025-12-31T00:00:00Z".into();
    }
    let proposal = record(&plan, vec![create_row("a", new_issue("Maybe")), stale]);
    plan.h.fake.lock().create_lost = true;
    accept(&plan, &proposal, "a").unwrap();
    let decided = accept(&plan, &proposal, "m").unwrap();
    assert!(decided.reprepare_requested_at.is_some());
    let body = request_body(&decided, "planner");
    assert!(body.contains("#2"), "{body}");
    assert!(!body.contains("Maybe"), "{body}");
}

// MPR-FR-KYHC, FOR-FR-SGCY: the approval follows the Status in the attempt that
// writes it, also where a later field of the row fails. The retry does not
// follow it again, so a decision of the author in between stays.
#[test]
fn a_retry_follows_the_status_that_the_first_attempt_wrote() {
    use crate::factory::orchestrator::store::{home, load};
    let plan = setup();
    plan.h.save_delivery_settings(&crate::delivery::settings::DeliverySettings {
        source: crate::delivery::settings::DeliverySourceChoice::Github,
        ..Default::default()
    });
    let approvals = || load(&home(&plan.app()).unwrap()).unwrap().approvals.len();
    let ready = vec![modify_row("up", 2, vec![change("status", json!("Ready"))])];
    accept(&plan, &record(&plan, ready), "up").unwrap();
    assert_eq!(approvals(), 1);
    let back = RowChange { before: json!("Ready"), ..change("status", json!("Todo")) };
    let mut row = modify_row("back", 2, vec![back, change("hld", json!(["A-1"]))]);
    if let RowFields::ModifyIssue(f) = &mut row.fields {
        f.base_updated_at = plan.h.cache().unwrap().issue(2).unwrap().updated_at.clone();
    }
    let proposal = record(&plan, vec![row]);
    fail_writes(&plan, 1, ERR_UNAVAILABLE);
    let failed = accept(&plan, &proposal, "back").unwrap();
    assert_eq!(row_of(&failed, "back").progress.as_ref().unwrap().fields_done, ["status"]);
    assert_eq!(approvals(), 0, "the Status is written");
    heal(&plan);
    crate::factory::orchestrator::ops_items::approve_impl(
        &plan.app(),
        &crate::logging::BUFFER,
        &crate::factory::orchestrator::effects::LiveEffects,
        "issue-2",
        &crate::factory::orchestrator::plan::read_plan(&plan.app()).unwrap().revision,
    )
    .unwrap();
    let done = retry(&plan, &proposal, "back").unwrap();
    assert_eq!(row_of(&done, "back").state, RowState::Accepted);
    assert_eq!(approvals(), 1, "the retry writes no Status, so it follows none");
}
