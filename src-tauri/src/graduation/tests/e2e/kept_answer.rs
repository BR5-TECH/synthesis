//! The answer of a completed work turn whose container could not be confirmed
//! removed (`../../../../../specifications/core/GRD-graduation.md`
//! GRD-FR-PDNY, GRD-FR-HWKB, GRD-FR-VTQS).

use serde_json::json;

use super::merge_arrange::{as_one_commit, conflicted_merge};
use super::scenario::{Scenario, Setting, TurnScript as Script};
use super::script::{check_carried, check_passed, check_unfinished, check_waived};
use crate::graduation::{
    GraduationEscalationOrigin, GraduationInterruptionReason, GraduationRunState, ReviewSeverity,
};
use crate::tools::agent_exec::protocol::EnvelopeInvalid;

const REPORT: &str = ".synthesis-checks/report.md";
const BLOCKER: &str = "agent_container_running";
const HALF_HOUR: u64 = 30 * 60 * 1000;

/// `earlier_checks` that names `late.txt` as the one path that changed since
/// `checks` ran.
fn late_since(checks: &[&str]) -> serde_json::Value {
    json!([{ "checks": checks, "changed_paths": ["late.txt"], "changed_paths_omitted": 0 }])
}

fn ready() -> Script {
    Script::answers_ready("The work answers the prompt.")
}

// GRD-FR-HWKB, GRD-FR-VTQS, GXD-FR-GMDI: the questions of a kept answer reach
// the author at Continue, with no turn dispatched. The answers then resume the
// session that asked.
#[test]
fn a_kept_escalation_asks_the_author_after_continue() {
    Scenario::named("kept escalation")
        .work_turn(
            Script::escalates(&["May the tmux tests fail?"])
                .writes("src/panel.ts", "1\n")
                .leaves_a_session()
                .leaving_its_container_running(),
        )
        .run()
        .expect_state(GraduationRunState::Blocked)
        .expect_blocker(BLOCKER)
        .expect_blocker_clears_by(
            "Stop the agent container the application log names, then continue the run. The answer of the agent is kept.",
        )
        .expect_no_escalation()
        .expect_kept_answer(true)
        .expect_commits(0)
        .continued(vec![])
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_dispatch_count(0)
        .expect_escalation_questions(&["May the tmux tests fail?"])
        .expect_escalation_origin(GraduationEscalationOrigin::Work)
        .expect_blocker_absent()
        .expect_kept_answer(false)
        .expect_turns(1, 0)
        .answered(&["Yes."], vec![Script::reports_success(), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| d.purpose("escalation_answer").resumes_session("s1"))
        .expect_committed_paths(&["src/panel.ts"]);
}

// GRD-FR-VTQS: a kept success goes to the review. It is no second work turn,
// and its time is charged once.
#[test]
fn a_kept_success_goes_to_the_review_after_continue() {
    Scenario::named("kept success")
        .work_turn(
            Script::reports_success()
                .writes("src/panel.ts", "1\n")
                .taking(600_000)
                .leaving_its_container_running(),
        )
        .run()
        .expect_state(GraduationRunState::Blocked)
        .expect_kept_answer(true)
        .expect_time_used(600_000, 660_000)
        .continued(vec![ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["review"])
        .expect_turns(1, 1)
        .expect_time_used(600_000, 660_000)
        .expect_kept_answer(false)
        .expect_commits(1)
        .expect_committed_paths(&["src/panel.ts"]);
}

// GRD-FR-VTQS: a kept answer passes the check gate as every answer does. The
// `null` exit status of the check that did not finish survives the record.
#[test]
fn a_kept_answer_with_an_unfinished_check_is_corrected() {
    Scenario::named("kept answer, unfinished check")
        .work_turn(
            Script::reports_checks(vec![check_unfinished("tests")])
                .writes("src/panel.ts", "1\n")
                .leaving_its_container_running(),
        )
        .run()
        .expect_state(GraduationRunState::Blocked)
        .expect_kept_answer(true)
        .continued(vec![Script::reports_checks(vec![check_passed("tests")]), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["work", "review"])
        .expect_dispatch(0, |d| d.field_contains("check_correction", "check"))
        .expect_turns(2, 1);
}

// GRD-FR-HWKB: a review is not kept, because the container can change the work
// after the review read it. The review runs again, and no work turn does.
#[test]
fn a_review_whose_container_is_left_runs_again() {
    Scenario::named("review, container left running")
        .work_turn(Script::reports_success().writes("src/panel.ts", "1\n"))
        .review_turn(ready().leaving_its_container_running())
        .run()
        .expect_state(GraduationRunState::Blocked)
        .expect_blocker(BLOCKER)
        .expect_kept_answer(false)
        .expect_commits(0)
        .continued(vec![ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["review"])
        .expect_commits(1);
}

// GRD-FR-HWKB: a turn that answered at the moment a command stopped it is not
// kept: a pause, a pause with a Resume after it, and a shutdown. Continue runs
// the work turn again.
#[test]
fn an_answer_given_beside_a_stop_is_not_kept() {
    let asks = || Script::escalates(&["Which panel is meant?"]).writes("src/panel.ts", "1\n");
    let stopped = [
        ("beside a pause", asks().pausing_the_run()),
        (
            "beside a pause and a resume",
            asks().then(|ctx| {
                ctx.pause();
                ctx.continue_run();
            }),
        ),
        (
            "beside a shutdown",
            asks().stopping_the_application(GraduationInterruptionReason::ApplicationShutdown),
        ),
    ];
    for (name, script) in stopped {
        Scenario::named(name)
            .work_turn(script.finishing_anyway().leaving_its_container_running())
            .run()
            .expect_state(GraduationRunState::Blocked)
            .expect_blocker(BLOCKER)
            .expect_kept_answer(false)
            .continued(vec![Script::reports_success(), ready()])
            .expect_state(GraduationRunState::Completed)
            .expect_dispatch_order(&["work", "review"]);
    }
}

// GRD-FR-HWKB: a turn that did not complete has no answer to keep.
#[test]
fn a_turn_that_did_not_complete_keeps_no_answer() {
    for (name, script) in
        [("timed out", Script::times_out()), ("exited with an error", Script::exits_nonzero())]
    {
        Scenario::named(name)
            .work_turn(script.writes("src/panel.ts", "1\n").leaving_its_container_running())
            .run()
            .expect_state(GraduationRunState::Blocked)
            .expect_blocker(BLOCKER)
            .expect_kept_answer(false)
            .continued(vec![Script::reports_success(), ready()])
            .expect_dispatch_order(&["work", "review"]);
    }
}

// GRD-FR-VTQS, GRL-FR-ICGH: where no tree was kept, the kept answer sets no
// check tree, so the turn that takes the author's answer runs every check.
#[test]
fn a_kept_answer_with_no_tree_changes_no_check_tree() {
    Scenario::named("kept answer, no tree")
        .work_turn(
            Script::escalates(&["May the tmux tests fail?"])
                .writes("src/panel.ts", "1\n")
                .writes(REPORT, "tests: 100\n")
                .leaving_its_container_running(),
        )
        .run()
        .rewriting_checkpoint(|checkpoint| {
            checkpoint.kept_answer.as_mut().expect("a kept answer").tree = None;
        })
        .continued(vec![])
        .expect_state(GraduationRunState::AwaitingAuthor)
        .answered(&["Yes."], vec![Script::reports_success(), ready()])
        .expect_dispatch(0, |d| d.lacks("earlier_checks"));
}

// GRD-FR-VTQS, GRL-FR-ICGH: a kept success sets the trees of its checks to the
// tree the turn left, not to the working copy as Continue finds it.
#[test]
fn a_kept_success_keeps_the_tree_of_its_checks() {
    let blocked = Scenario::named("kept success, a file after it")
        .work_turn(
            Script::reports_checks(vec![check_passed("tests")])
                .writes("src/panel.ts", "1\n")
                .writes(REPORT, "tests: 0\n")
                .leaving_its_container_running(),
        )
        .run();
    std::fs::write(blocked.worktree().join("late.txt"), "written after the turn\n")
        .expect("written");
    blocked
        .continued(vec![
            Script::answers_revise(ReviewSeverity::Major, "Not yet."),
            Script::reports_checks(vec![check_passed("tests")]),
            ready(),
        ])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["review", "work", "review"])
        .expect_dispatch(1, |d| d.field_is("earlier_checks", late_since(&["tests"])));
}

// GRD-FR-HWKB, GRL-FR-HWLD: the kept answer of an answer correction leaves no
// correction for a later turn.
#[test]
fn a_kept_correction_answer_spends_the_correction() {
    Scenario::named("kept answer of a correction")
        .work_turn(
            Script::answers_refused(EnvelopeInvalid::EscalationShape).writes("src/panel.ts", "1\n"),
        )
        .work_turn(Script::reports_success().leaves_a_session().leaving_its_container_running())
        .run()
        .expect_state(GraduationRunState::Blocked)
        .expect_kept_answer(true)
        .expect_no_pending_correction()
        .continued(vec![ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["review"]);
}

// GRD-FR-VTQS, GXD-FR-UREF, GRL-FR-LAVF: a kept answer of a check correction
// is the answer of that step. The gate goes on to its escalate step.
#[test]
fn a_kept_check_correction_does_not_start_the_gate_again() {
    let unfinished = || Script::reports_checks(vec![check_unfinished("tests")]).leaves_a_session();
    Scenario::named("kept answer of a check correction")
        .work_turn(unfinished().writes("src/panel.ts", "1\n"))
        .work_turn(unfinished().leaving_its_container_running())
        .run()
        .expect_state(GraduationRunState::Blocked)
        .expect_kept_answer(true)
        .continued(vec![Script::escalates(&["May the tests stay unfinished?"])])
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_dispatch_count(1)
        .expect_dispatch(0, |d| d.lacks("check_correction").field_contains("correction", "escalat"))
        .expect_turns(3, 0);
}

// GRD-FR-VTQS: no turn runs for a kept answer, so a run that used all of its
// total time still asks the author.
#[test]
fn a_kept_answer_is_settled_with_no_total_time_left() {
    Scenario::named("kept answer, no time left")
        .with_setting(Setting::StageTimeLimitMs, HALF_HOUR)
        .with_setting(Setting::TotalTimeLimitMs, HALF_HOUR)
        .work_turn(
            Script::escalates(&["Which panel is meant?"])
                .taking(HALF_HOUR)
                .leaving_its_container_running(),
        )
        .run()
        .expect_kept_answer(true)
        .continued(vec![])
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_dispatch_count(0)
        .expect_escalation_questions(&["Which panel is meant?"])
        .expect_no_rest();
}

// GRD-FR-VTQS, GRL-FR-XBUE: a pass budget that the author lowered rests the
// run first. The kept answer waits, and the next Continue settles it.
#[test]
fn a_kept_answer_waits_behind_a_lowered_pass_budget() {
    let blocked = Scenario::named("kept answer, lowered budget")
        .with_setting(Setting::PassBudget, 2)
        .work_turn(Script::reports_success().writes("src/panel.ts", "1\n"))
        .review_turn(Script::answers_revise(ReviewSeverity::Major, "Not yet."))
        .work_turn(
            Script::reports_success().writes("src/panel.ts", "2\n").leaving_its_container_running(),
        )
        .run()
        .expect_kept_answer(true);
    super::scenario::set_setting(blocked.fixture(), Setting::PassBudget, 1);
    blocked
        .continued(vec![])
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_rest_reason("pass_budget_exhausted", 1)
        .expect_kept_answer(true)
        .continued(vec![ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["review"])
        .expect_kept_answer(false);
}

// GRD-FR-HWKB, GRD-FR-VTQS, GRL-FR-ICGH: the same for a merge run. The checks
// of the kept answer stand on the tree the turn left, so a file that changed
// after it is named to the turn that takes the author's answer.
#[test]
fn a_kept_merge_escalation_keeps_the_tree_of_its_checks() {
    let blocked = conflicted_merge("kept merge escalation")
        .with_merge(as_one_commit())
        .merge_work_turn(
            Script::escalates(&["May the tmux tests fail?"])
                .writes("README.md", "both sides\n")
                .writes(REPORT, "tests: 100\n")
                .leaving_its_container_running(),
        )
        .run()
        .expect_state(GraduationRunState::Blocked)
        .expect_blocker(BLOCKER)
        .expect_kept_answer(true);
    let late = blocked.merge_worktree_path().join("late.txt");
    std::fs::write(late, "written after the turn\n").expect("written");
    blocked
        .continued(vec![])
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_dispatch_count(0)
        .expect_escalation_questions(&["May the tmux tests fail?"])
        .answered(
            &["Yes."],
            vec![
                Script::reports_checks(vec![check_carried(check_waived("tests", 100, 1))]),
                ready(),
            ],
        )
        .expect_dispatch(0, |d| d.part("merge_work").field_is("earlier_checks", late_since(&[])))
        .expect_state(GraduationRunState::Completed);
}

// GRD-FR-VTQS, GRD-FR-XHSE, GRD-FR-HYUN: a branch that moved while the run was
// blocked does not take the questions of the kept answer from the author. The
// merge restarts at the dispatch that carries the answers.
#[test]
fn a_kept_merge_escalation_is_asked_before_the_merge_restarts() {
    conflicted_merge("kept merge escalation, moved tip")
        .with_merge(as_one_commit())
        .merge_work_turn(
            Script::escalates(&["May the tmux tests fail?"])
                .writes("README.md", "both sides\n")
                .leaving_its_container_running(),
        )
        .run()
        .expect_kept_answer(true)
        .moving_the_base_tip()
        .continued(vec![])
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_dispatch_count(0)
        .expect_escalation_questions(&["May the tmux tests fail?"])
        .expect_restarts(0)
        .answered(&["Yes."], vec![Script::reports_success(), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_restarts(1)
        .expect_dispatch_order(&["merge_work", "merge_review"]);
}

// GRD-FR-VTQS, GRD-FR-XHSE: a kept success is not reviewed on a branch that
// moved. The merge restarts before the review, with a work turn.
#[test]
fn a_kept_merge_success_restarts_when_a_tip_moved() {
    conflicted_merge("kept merge success, moved tip")
        .with_merge(as_one_commit())
        .merge_work_turn(
            Script::reports_success()
                .writes("README.md", "both sides\n")
                .leaving_its_container_running(),
        )
        .run()
        .expect_kept_answer(true)
        .moving_the_base_tip()
        .continued(vec![Script::reports_success(), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_restarts(1)
        .expect_dispatch_order(&["merge_work", "merge_review"]);
}
