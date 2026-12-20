//! MPR-FR-TVOR, MPR-FR-SKZQ, MPR-FR-QMRT, MPR-FR-OMDY, GDP-FR-WIJB,
//! GDP-FR-RXUD, GDP-FR-HWLN: the retry of a milestone row that failed for a
//! temporary cause. A retry resumes from what the earlier attempts wrote, and
//! never creates a second milestone for one row.

use super::super::reprepare::request_body;
use super::*;
use crate::delivery::github::http::retry::{ERR_OUTCOME_UNKNOWN, ERR_UNAVAILABLE};
use crate::delivery::github::tests::fake::milestone;
use crate::map_plan::{CreateMilestoneFields, ModifyMilestoneFields};

fn retry(
    plan: &Plan,
    proposal: &MapPlanProposal,
    key: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    retry_row(&plan.app(), &plan.discussion, &proposal.id, key)
}

fn fail_writes(plan: &Plan, after: usize, code: &str) {
    let mut fake = plan.h.fake.lock();
    fake.writes = 0;
    fake.writes_before_failure = Some(after);
    fake.failure_code = Some(code.into());
}

fn heal(plan: &Plan) {
    plan.h.fake.lock().writes_before_failure = None;
}

fn new_milestone_row(key: &str, title: &str) -> MapPlanRow {
    row(
        key,
        RowFields::CreateMilestone(CreateMilestoneFields {
            title: title.into(),
            description: None,
            due: None,
            release: None,
        }),
    )
}

/// A change of milestone 2, which is closed and holds no plan issue.
fn reopen_row(key: &str, changes: Vec<RowChange>) -> MapPlanRow {
    row(
        key,
        RowFields::ModifyMilestone(ModifyMilestoneFields {
            number: 2.into(),
            title: "Milestone 2".into(),
            base_updated_at: "2026-01-02T00:00:02Z".into(),
            open_issues: 0,
            closed_issues: 0,
            changes,
        }),
    )
}

fn with_closed_milestone(plan: &Plan) {
    plan.h.fake.lock().milestones.push(milestone(2, None, "closed"));
}

fn milestones_titled(plan: &Plan, title: &str) -> usize {
    plan.h.fake.lock().milestones.iter().filter(|m| m.title == title).count()
}

fn milestone_creates(plan: &Plan) -> usize {
    plan.h.fake.writes().iter().filter(|w| *w == "create_milestone").count()
}

fn reopen_changes() -> Vec<RowChange> {
    vec![
        change("title", json!("Renamed")),
        RowChange { before: json!("closed"), ..change("state", json!("open")) },
    ]
}

// MPR-FR-TVOR, GDP-FR-WIJB, MPR-FR-SKZQ, GDP-FR-RXUD: a milestone change whose
// reopen fails after the title write keeps what it wrote. The retry writes
// only the reopen, and checks the milestone against its `updated_at` after
// the title write.
#[test]
fn a_retry_of_a_milestone_change_writes_only_the_fields_not_done() {
    let plan = setup();
    with_closed_milestone(&plan);
    let proposal = record(&plan, vec![reopen_row("m", reopen_changes())]);
    fail_writes(&plan, 1, ERR_UNAVAILABLE);
    let failed = accept(&plan, &proposal, "m").unwrap();
    let row = row_of(&failed, "m");
    assert_eq!(row.state, RowState::Failed);
    let error = row.error.as_ref().unwrap();
    assert_eq!(
        (error.code.as_str(), error.cause.as_deref()),
        ("partial_edit", Some(ERR_UNAVAILABLE))
    );
    assert!(error.retryable);
    let progress = row.progress.clone().unwrap();
    assert_eq!(progress.fields_done, vec!["title".to_string()]);
    let after =
        plan.h.fake.lock().milestones.iter().find(|m| m.number == 2).unwrap().updated_at.clone();
    assert_eq!(progress.updated_at_after.as_deref(), Some(after.as_str()));
    assert_eq!(listed(&plan)[0].rows[0].progress, row.progress, "the progress is stored");

    heal(&plan);
    let done = retry(&plan, &proposal, "m").unwrap();
    let row = row_of(&done, "m");
    assert_eq!(row.state, RowState::Accepted, "{:?}", row.error);
    assert_eq!((row.error.clone(), row.progress.clone()), (None, None));
    let result = row.result.as_ref().unwrap();
    assert_eq!(result.milestone_number, Some(2.into()));
    assert_eq!(result.applied_changes, Some(vec!["title".to_string(), "state".to_string()]));
    let writes = plan.h.fake.writes();
    assert_eq!(
        writes.iter().filter(|w| w.starts_with("update_milestone")).count(),
        1,
        "{writes:?}"
    );
    assert_eq!(writes.iter().filter(|w| w.starts_with("reopen_milestone")).count(), 2);
    let fake = plan.h.fake.lock();
    let m = fake.milestones.iter().find(|m| m.number == 2).unwrap();
    assert_eq!((m.title.as_str(), m.state.as_str()), ("Renamed", "open"));
}

// GDP-FR-RXUD, MPR-FR-MSTL: a milestone that changed on GitHub after the
// write of the first attempt fails the retry with `changed_on_tracker`, and
// the retry writes nothing.
#[test]
fn a_retry_of_a_milestone_that_changed_after_the_attempt_writes_nothing() {
    let plan = setup();
    with_closed_milestone(&plan);
    let proposal = record(&plan, vec![reopen_row("m", reopen_changes())]);
    fail_writes(&plan, 1, ERR_UNAVAILABLE);
    accept(&plan, &proposal, "m").unwrap();
    heal(&plan);
    plan.h.fake.lock().milestones.iter_mut().find(|m| m.number == 2).unwrap().updated_at =
        "2026-12-01T00:00:00Z".into();
    let writes_before = plan.h.fake.writes().len();
    let decided = retry(&plan, &proposal, "m").unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Failed);
    assert_eq!(row.error.as_ref().unwrap().code, "changed_on_tracker");
    assert_eq!(plan.h.fake.writes().len(), writes_before, "the retry writes nothing");
    assert_eq!(row.progress.as_ref().unwrap().fields_done, vec!["title".to_string()]);
}

// MPR-FR-QMRT, GDP-FR-HWLN, MPR-FR-TVOR: a milestone create with no answer can
// have made the milestone. The row records its first attempt, and the retry
// takes the milestone by its title and creates nothing.
#[test]
fn a_retry_takes_the_milestone_of_a_create_with_no_answer() {
    let plan = setup();
    let proposal = record(&plan, vec![new_milestone_row("m", "Beta")]);
    plan.h.fake.lock().create_lost = true;
    let failed = accept(&plan, &proposal, "m").unwrap();
    let row = row_of(&failed, "m");
    assert_eq!(row.state, RowState::Failed);
    assert_eq!(row.error.as_ref().unwrap().code, ERR_OUTCOME_UNKNOWN);
    assert!(row.error.as_ref().unwrap().retryable);
    assert!(row.progress.as_ref().and_then(|p| p.first_attempt_at.as_ref()).is_some());
    assert_eq!(milestones_titled(&plan, "Beta"), 1);

    let done = retry(&plan, &proposal, "m").unwrap();
    let row = row_of(&done, "m");
    assert_eq!(row.state, RowState::Accepted, "{:?}", row.error);
    let made = plan.h.fake.lock().milestones.iter().find(|m| m.title == "Beta").unwrap().number;
    assert_eq!(row.result.as_ref().unwrap().milestone_number, Some(made.into()));
    let url = plan.h.fake.lock().milestones.iter().find(|m| m.number == made).unwrap().url.clone();
    assert_eq!(row.result.as_ref().unwrap().milestone_url.as_deref(), Some(url.as_str()));
    assert_eq!(row.progress, None);
    assert_eq!(milestone_creates(&plan), 1, "{:?}", plan.h.fake.writes());
    assert_eq!(milestones_titled(&plan, "Beta"), 1);
    assert!(plan.h.cache().unwrap().milestone(made).is_some(), "the cache holds it");
}

// MPR-FR-QMRT, GDP-FR-HWLN: where the lookup finds no milestone, the retry
// creates it once.
#[test]
fn a_retry_creates_the_milestone_where_the_lookup_finds_none() {
    let plan = setup();
    let proposal = record(&plan, vec![new_milestone_row("m", "Gamma")]);
    fail_writes(&plan, 0, ERR_OUTCOME_UNKNOWN);
    accept(&plan, &proposal, "m").unwrap();
    assert_eq!(milestones_titled(&plan, "Gamma"), 0);
    heal(&plan);
    let done = retry(&plan, &proposal, "m").unwrap();
    assert_eq!(state_of(&done, "m"), RowState::Accepted);
    assert_eq!(milestones_titled(&plan, "Gamma"), 1);
    let calls = plan.h.fake.calls();
    let last_create = calls.iter().rposition(|c| c == "create_milestone").unwrap();
    assert!(calls[..last_create]
        .iter()
        .rev()
        .take_while(|c| *c != "create_milestone")
        .any(|c| c == "read_milestones"));
    assert_eq!(milestone_creates(&plan), 2, "the first attempt and the retry");
}

// GDP-FR-HWLN, GDP-FR-DTMT: a milestone with the title that was made before
// the first attempt is not the one of the row. The retry does not take it,
// and the create refuses with `milestone_title_taken`.
#[test]
fn a_retry_never_takes_an_older_milestone_with_the_title() {
    let plan = setup();
    let proposal = record(&plan, vec![new_milestone_row("m", "Delta")]);
    fail_writes(&plan, 0, ERR_OUTCOME_UNKNOWN);
    accept(&plan, &proposal, "m").unwrap();
    heal(&plan);
    let mut old = milestone(5, None, "open");
    old.title = "Delta".into();
    plan.h.fake.lock().milestones.push(old);
    let decided = retry(&plan, &proposal, "m").unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Failed);
    assert_eq!(row.error.as_ref().unwrap().code, "milestone_title_taken");
    assert_eq!(row.result, None);
    assert_eq!(milestone_creates(&plan), 1, "only the first attempt sent a create");
}

// MPR-FR-QMRT: the lookup never takes a milestone that another row of the
// proposal made, also where its title is the same.
#[test]
fn a_retry_never_takes_the_milestone_of_another_row() {
    let plan = setup();
    let proposal =
        record(&plan, vec![new_milestone_row("m", "Epsilon"), new_milestone_row("n", "Zeta")]);
    fail_writes(&plan, 0, ERR_OUTCOME_UNKNOWN);
    accept(&plan, &proposal, "m").unwrap();
    heal(&plan);
    let accepted = accept(&plan, &proposal, "n").unwrap();
    let other = row_of(&accepted, "n")
        .result
        .as_ref()
        .unwrap()
        .milestone_number
        .clone()
        .unwrap()
        .as_u64()
        .unwrap();
    // The other row's milestone takes the title of the failed row on GitHub.
    plan.h.fake.lock().milestones.iter_mut().find(|m| m.number == other).unwrap().title =
        "Epsilon".into();
    let decided = retry(&plan, &proposal, "m").unwrap();
    let row = row_of(&decided, "m");
    assert_ne!(row.result.as_ref().and_then(|r| r.milestone_number.clone()), Some(other.into()));
    assert_eq!(row.error.as_ref().map(|e| e.code.as_str()), Some("milestone_title_taken"));
}

// GDP-FR-HWLN: where the read of the milestones fails, the retry creates
// nothing, and the row stays `failed` and retryable.
#[test]
fn a_failed_milestone_lookup_creates_nothing() {
    let plan = setup();
    let proposal = record(&plan, vec![new_milestone_row("m", "Eta")]);
    fail_writes(&plan, 0, ERR_OUTCOME_UNKNOWN);
    accept(&plan, &proposal, "m").unwrap();
    heal(&plan);
    let calls_before = plan.h.fake.calls().len();
    plan.h.fake.lock().read_error = Some(ERR_UNAVAILABLE.into());
    let decided = retry(&plan, &proposal, "m").unwrap();
    plan.h.fake.lock().read_error = None;
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Failed);
    assert_eq!(row.error.as_ref().unwrap().code, ERR_UNAVAILABLE, "a new attempt ran");
    assert!(row.error.as_ref().unwrap().retryable);
    assert!(plan.h.fake.calls()[calls_before..].iter().any(|c| c == "read_milestones"));
    assert_eq!(milestone_creates(&plan), 1, "only the first attempt sent a create");
    assert_eq!(milestones_titled(&plan, "Eta"), 0);
}

// MPR-FR-OMDY, MPR-FR-GIJN: a milestone create that failed for a temporary
// cause is the author's to retry: a re-prepare on demand is refused with
// `retry_first`.
#[test]
fn a_reprepare_waits_for_the_retry_of_a_milestone_create() {
    let plan = setup();
    let proposal = record(&plan, vec![new_milestone_row("m", "Theta")]);
    plan.h.fake.lock().create_lost = true;
    accept(&plan, &proposal, "m").unwrap();
    let refused = request_reprepare(&plan.app(), &plan.discussion, &proposal.id).unwrap_err();
    assert_eq!(refused.code, "retry_first");
    assert!(plan.turns.lock().unwrap().is_empty());
}

// MPR-FR-OMDY, MPR-FR-NWEZ: an automatic re-prepare names the changed issue
// and not the milestone create that GitHub can hold.
#[test]
fn a_reprepare_does_not_name_a_milestone_create() {
    let plan = setup();
    let mut stale = modify_row("i", 2, vec![change("title", json!("T"))]);
    if let RowFields::ModifyIssue(f) = &mut stale.fields {
        f.base_updated_at = "2025-12-31T00:00:00Z".into();
    }
    let proposal = record(&plan, vec![new_milestone_row("m", "Iota"), stale]);
    plan.h.fake.lock().create_lost = true;
    accept(&plan, &proposal, "m").unwrap();
    let decided = accept(&plan, &proposal, "i").unwrap();
    assert!(decided.reprepare_requested_at.is_some());
    let body = request_body(&decided, "planner");
    assert!(body.contains("#2"), "{body}");
    assert!(!body.contains("Iota"), "{body}");
}

// MPR-FR-QMRT: the lookup never takes a milestone that another row of the
// proposal changes, also where it has the title and is new.
#[test]
fn a_retry_never_takes_a_milestone_that_another_row_changes() {
    let plan = setup();
    with_closed_milestone(&plan);
    let proposal = record(
        &plan,
        vec![new_milestone_row("m", "Kappa"), reopen_row("r", vec![change("title", json!("X"))])],
    );
    fail_writes(&plan, 0, ERR_OUTCOME_UNKNOWN);
    accept(&plan, &proposal, "m").unwrap();
    heal(&plan);
    {
        let mut fake = plan.h.fake.lock();
        let changed = fake.milestones.iter_mut().find(|m| m.number == 2).unwrap();
        changed.title = "Kappa".into();
        changed.created_at = "2999-01-01T00:00:00Z".into();
    }
    let decided = retry(&plan, &proposal, "m").unwrap();
    let row = row_of(&decided, "m");
    assert_eq!(row.state, RowState::Failed);
    assert_eq!(row.error.as_ref().unwrap().code, "milestone_title_taken");
}

// MPR-FR-TVOR, MPR-FR-CKKE: only the first attempt records its instant, and
// that instant is no later than the attempt.
#[test]
fn a_second_failed_milestone_create_keeps_the_first_instant() {
    let plan = setup();
    let proposal = record(&plan, vec![new_milestone_row("m", "Lambda")]);
    let now = crate::notes::format_rfc3339_utc(
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
            as i64,
    );
    fail_writes(&plan, 0, ERR_OUTCOME_UNKNOWN);
    let first = accept(&plan, &proposal, "m").unwrap();
    let instant = row_of(&first, "m").progress.clone().unwrap().first_attempt_at.unwrap();
    assert!(instant <= now, "{instant} > {now}");
    fail_writes(&plan, 0, ERR_OUTCOME_UNKNOWN);
    let second = retry(&plan, &proposal, "m").unwrap();
    let row = row_of(&second, "m");
    assert_eq!(row.state, RowState::Failed);
    assert_eq!(row.progress.clone().unwrap().first_attempt_at, Some(instant));
}
