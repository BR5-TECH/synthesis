//! Journey 33 of the coverage matrix: a branch tip moves under a merge run
//! (`../../../../../specifications/infra/GTE-graduation-end-to-end-tests.md`).
//!
//! A tip that moved restarts the merge on the current tips, wherever the run
//! stands. The work of the run is kept, a work turn and a review follow, and the
//! merge commit has the new tips as its parents. The run writes no branch and no
//! working copy before the apply.

use super::merge_arrange::{as_one_commit, conflicted_merge};
use super::scenario::TurnScript as Script;
use super::script::check_failed;
use crate::graduation::{GraduationRunState, ReviewSeverity};
use crate::tools::agent_exec::protocol::EnvelopeInvalid;

fn settling() -> Script {
    Script::reports_success().writes("README.md", "both sides\n")
}

fn ready() -> Script {
    Script::answers_ready("Both intents stand.")
}

fn revising(description: &str) -> Script {
    Script::answers_revise(ReviewSeverity::Major, description)
}

const MESSAGE: &str = "Merge the feature stream";

// GTE-FR-KBVN, GTE-FR-LMXV / GRD-FR-XHSE, GRD-FR-KCZW: a base tip that moved
// between the handoff and the first dispatch restarts the merge. The merge
// commit stands on the new base commit and keeps it.
#[test]
fn a_base_tip_that_moved_before_the_first_dispatch_restarts_the_merge() {
    conflicted_merge("base moved before dispatch")
        .with_merge(as_one_commit())
        .run()
        .expect_state(GraduationRunState::Queued)
        .moving_the_base_tip()
        .driving_the_merge(vec![settling(), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["merge_work", "merge_review"])
        .expect_pass(1)
        .expect_base_holds_the_merge_commit(MESSAGE)
        .expect_base_working_copy_holds("moved-on-base.txt", "another author\n", false)
        .expect_base_working_copy_holds("README.md", "both sides\n", false)
        .expect_stream_released()
        .expect_merge_workspace_reclaimed();
}

// GTE-FR-KBVN / GRD-FR-XHSE: the stream's tip is pinned too, so a commit on the
// stream branch restarts the merge the same way, and it lands with the merge.
#[test]
fn a_stream_tip_that_moved_before_the_first_dispatch_restarts_the_merge() {
    conflicted_merge("stream moved before dispatch")
        .with_merge(as_one_commit())
        .run()
        .moving_the_stream_tip()
        .driving_the_merge(vec![settling(), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_base_holds_the_merge_commit(MESSAGE)
        .expect_base_working_copy_holds("moved-on-stream.txt", "another author\n", false);
}

// GTE-FR-KBVN / GRD-FR-XHSE, GXD-FR-BJYT, GRD-FR-BHHZ: an answer over a moved tip
// is accepted, and the work of the turn that asked is kept.
#[test]
fn an_answer_over_a_moved_tip_is_accepted_and_keeps_the_work() {
    conflicted_merge("answer after a moved tip")
        .with_merge(as_one_commit())
        .merge_work_turn(Script::escalates(&["Which limit stands?"]).writes("README.md", "half\n"))
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor)
        .moving_the_stream_tip()
        .answered(&["The base limit stands."], vec![Script::reports_success(), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["merge_work", "merge_review"])
        .expect_dispatch(0, |turn| {
            turn.directory_held("README.md", "half\n")
                .directory_held("moved-on-stream.txt", "another author\n")
        })
        .expect_base_holds_the_merge_commit(MESSAGE)
        .expect_base_working_copy_holds("README.md", "half\n", false);
}

// GTE-FR-KBVN / GRD-FR-XHSE, GRD-FR-CYIB, GRL-FR-CZBT: Continue on a run that
// rests on a spent budget is accepted when the base tip moved, and gives the
// run two passes as it does where no tip moved.
#[test]
fn continue_after_a_spent_budget_restarts_the_merge_when_the_base_tip_moved() {
    conflicted_merge("continue after a moved base")
        .with_merge(as_one_commit())
        .merge_work_turn(Script::reports_success().writes("README.md", "one\n"))
        .merge_review_turn(revising("First."))
        .merge_work_turn(Script::reports_success().writes("README.md", "two\n"))
        .merge_review_turn(revising("Second."))
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor)
        .moving_the_base_tip()
        .continued(vec![settling(), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_pass(3)
        .expect_pass_window(3, 4)
        .expect_base_holds_the_merge_commit(MESSAGE);
}

// GTE-FR-KBVN / GRD-FR-XHSE, GRD-FR-VVFL: a tip that moves while a turn runs is
// found at the next dispatch. A work turn takes the place of the review.
#[test]
fn a_tip_that_moves_during_a_turn_restarts_the_merge_at_the_next_dispatch() {
    conflicted_merge("tip moves during a turn")
        .with_merge(as_one_commit())
        .merge_work_turn(settling().moving_the_base_tip_meanwhile())
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["merge_work", "merge_work", "merge_review"])
        .expect_pass(1)
        .expect_base_holds_the_merge_commit(MESSAGE)
        .expect_base_working_copy_holds("README.md", "both sides\n", false);
}

// GTE-FR-KBVN / GRD-FR-XHSE, GRD-FR-AQNW, GRB-FR-ZEPB: a tip that moves during the
// review restarts the merge at the apply, though the review answered `ready`.
// The result that no review judged on the new tips is not applied.
#[test]
fn a_tip_that_moves_before_the_apply_restarts_the_merge() {
    conflicted_merge("tip moves before apply")
        .with_merge(as_one_commit())
        .merge_work_turn(settling())
        .merge_review_turn(ready().moving_the_stream_tip_meanwhile())
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["merge_work", "merge_review", "merge_work", "merge_review"])
        .expect_pass(2)
        .expect_commits(1)
        .expect_base_holds_the_merge_commit(MESSAGE)
        .expect_base_working_copy_holds("moved-on-stream.txt", "another author\n", false);
}

// GTE-FR-KBVN / GRD-FR-JSBE, GRD-FR-CYIB: a run blocked at its apply whose tip
// moves meanwhile restarts the merge on Continue, and does not apply the old
// result.
#[test]
fn a_blocked_apply_restarts_the_merge_when_a_tip_moved() {
    conflicted_merge("blocked apply, moved tip")
        .with_merge(as_one_commit())
        .merge_work_turn(settling().dirtying_the_stream_meanwhile("scratch.txt", "x\n"))
        .merge_review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Blocked)
        .expect_blocker("merge_dirty_side")
        .cleaning_the_stream("scratch.txt")
        .moving_the_base_tip()
        .continued(vec![Script::reports_success(), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["merge_work", "merge_review"])
        .expect_blocker_absent()
        .expect_base_holds_the_merge_commit(MESSAGE);
}

// GTE-FR-UGRN / GRD-FR-YQXE: a base branch that got the stream by hand completes
// the run. No turn runs, nothing is written, and the stream is free.
#[test]
fn a_base_that_holds_the_stream_already_completes_the_run() {
    conflicted_merge("merged by hand")
        .with_merge(as_one_commit())
        .run()
        .merging_the_stream_by_hand()
        .driving_the_merge(Vec::new())
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_count(0)
        .expect_merge_result("already_merged", false, &[])
        .expect_commits(0)
        .expect_base_head_message_contains("Merged by hand")
        .expect_base_working_copy_clean()
        .expect_stream_released()
        .expect_merge_workspace_reclaimed();
}

// GTE-FR-UGRN / GRD-FR-LXXH, GRD-FR-PUFC: a base branch that turned the file into
// a link leaves a conflict with no text. The run fails with its own cause,
// writes nothing, and holds neither its stream nor a slot.
#[cfg(unix)]
#[test]
fn a_new_conflict_without_text_fails_the_run_and_frees_the_stream() {
    conflicted_merge("a link on the base")
        .with_merge(as_one_commit())
        .run()
        .turning_the_base_file_into_a_link("README.md")
        .driving_the_merge(Vec::new())
        .expect_state(GraduationRunState::Failed)
        .expect_failure_code("unsupported_conflict")
        .expect_dispatch_count(0)
        .expect_no_merge_result()
        .expect_stream_branch_unchanged()
        .expect_base_working_copy_clean()
        .expect_stream_released()
        .expect_slots_in_use(0)
        .expect_merge_workspace_reclaimed()
        .expect_stream_row_merge_run(GraduationRunState::Failed);
}

// GTE-FR-UGRN / GRD-FR-LXXH: a stream branch that is gone fails the run with
// `merge_branch_moved`.
#[test]
fn a_branch_that_cannot_be_read_fails_the_run() {
    conflicted_merge("the stream branch is gone")
        .with_merge(as_one_commit())
        .run()
        .losing_the_stream_branch()
        .driving_the_merge(Vec::new())
        .expect_state(GraduationRunState::Failed)
        .expect_failure_code("merge_branch_moved")
        .expect_dispatch_count(0)
        .expect_base_branch_unchanged()
        .expect_stream_released()
        .expect_merge_workspace_reclaimed();
}

// GTE-FR-KBVN / GRD-FR-XHSE: a review that is asked again after an unreadable
// verdict is a dispatch of its own, so a tip that moved before it restarts the
// merge.
#[test]
fn a_tip_that_moves_before_a_second_review_restarts_the_merge() {
    conflicted_merge("tip moves before a second review")
        .with_merge(as_one_commit())
        .merge_work_turn(settling())
        .merge_review_turn(Script::answers_unreadably().moving_the_base_tip_meanwhile())
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["merge_work", "merge_review", "merge_work", "merge_review"])
        .expect_pass(1)
        .expect_base_holds_the_merge_commit(MESSAGE);
}

// GTE-FR-KBVN / GRD-FR-HYUN: a tip that moves before a check correction closes the
// check gate. The turn that follows starts anew, with no correction.
#[test]
fn a_tip_that_moves_before_a_check_correction_closes_the_gate() {
    conflicted_merge("tip moves before a check correction")
        .with_merge(as_one_commit())
        .merge_work_turn(
            Script::reports_checks(vec![check_failed("tests", 101)])
                .writes("README.md", "both sides\n")
                .leaves_a_session()
                .moving_the_base_tip_meanwhile(),
        )
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["merge_work", "merge_work", "merge_review"])
        .expect_dispatch(1, |turn| turn.has_no_field("check_correction").resumes_no_session())
        .expect_check_gate(None)
        .expect_base_holds_the_merge_commit(MESSAGE);
}

// GTE-FR-KBVN / GRD-FR-MDQZ, GRD-FR-XHSE: a pause in the turn in which a tip moved
// rests the run as a pause. The restart comes with Continue.
#[test]
fn a_pause_with_a_moved_tip_restarts_the_merge_at_continue() {
    conflicted_merge("pause and a moved tip")
        .with_merge(as_one_commit())
        .merge_work_turn(settling().moving_the_base_tip_meanwhile().pausing_the_run())
        .run()
        .expect_state(GraduationRunState::Interrupted)
        .expect_interruption("author_pause")
        .expect_restarts(0)
        .continued(vec![Script::reports_success(), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_restarts(1)
        .expect_base_holds_the_merge_commit(MESSAGE)
        .expect_base_working_copy_holds("README.md", "both sides\n", false);
}

// GTE-FR-KBVN / GRD-FR-VVFL, GRL-FR-CZBT: a restart after a judged pass opens a
// window of two passes, so a revision after it does not spend the budget. The
// used total time goes on.
#[test]
fn a_restart_opens_a_new_window_of_two_passes() {
    conflicted_merge("a new window")
        .with_merge(as_one_commit())
        .merge_work_turn(settling().taking(400))
        .merge_review_turn(revising("First."))
        .merge_work_turn(settling())
        .merge_review_turn(ready().moving_the_base_tip_meanwhile())
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(revising("Third."))
        .merge_work_turn(settling())
        .merge_review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_pass(4)
        .expect_pass_window(3, 4)
        .expect_time_used(400, u64::MAX)
        .expect_base_holds_the_merge_commit(MESSAGE);
}

// GTE-FR-KBVN / GRD-FR-HYUN, GRL-FR-QZFB: a restart starts the count of a blocker
// again, so the same blocker after it blocks the run and asks nobody to decide.
#[test]
fn a_restart_starts_the_blocker_count_again() {
    conflicted_merge("blocker count after a restart")
        .with_merge(as_one_commit())
        .merge_work_turn(settling().dirtying_the_stream_meanwhile("scratch.txt", "x\n"))
        .merge_review_turn(ready())
        .run()
        .expect_blocker("merge_dirty_side")
        .moving_the_base_tip()
        .continued(vec![Script::reports_success(), ready()])
        .expect_state(GraduationRunState::Blocked)
        .expect_blocker("merge_dirty_side")
        .expect_blocker_attempt(1);
}

// GTE-FR-KBVN / GRD-FR-XHSE, GRD-FR-HYUN: a tip that moves before the correction
// of a refused answer restarts the merge. The correction is not sent, because
// its answer was about a tree that is gone, for a work turn and for a review.
#[test]
fn a_tip_that_moves_before_a_correction_restarts_the_merge_without_it() {
    conflicted_merge("tip moves before a work correction")
        .with_merge(as_one_commit())
        .merge_work_turn(
            Script::answers_refused(EnvelopeInvalid::EscalationShape)
                .writes("README.md", "both sides\n")
                .moving_the_base_tip_meanwhile(),
        )
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["merge_work", "merge_work", "merge_review"])
        .expect_dispatch(1, |turn| turn.has_no_field("correction").resumes_no_session())
        .expect_no_pending_correction()
        .expect_base_holds_the_merge_commit(MESSAGE)
        .expect_base_working_copy_holds("README.md", "both sides\n", false);

    conflicted_merge("tip moves before a review correction")
        .with_merge(as_one_commit())
        .merge_work_turn(settling())
        .merge_review_turn(
            Script::answers_refused(EnvelopeInvalid::EscalationShape)
                .moving_the_base_tip_meanwhile(),
        )
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["merge_work", "merge_review", "merge_work", "merge_review"])
        .expect_no_pending_correction()
        .expect_base_holds_the_merge_commit(MESSAGE);
}
