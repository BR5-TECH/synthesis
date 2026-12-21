//! Journey 57 of the coverage matrix: each finding keeps one ID, and a later
//! review answers every finding that is open
//! (`../../../../../specifications/infra/GTE-graduation-end-to-end-tests.md`).

use super::merge_arrange::{as_one_commit, conflicted_merge};
use super::scenario::{finding, Scenario, Setting, TurnScript as Script};
use crate::graduation::tests::scripted_turn::{resolved, unresolved};
use crate::graduation::{GraduationCheckpoint, GraduationRunState, ReviewSeverity};
use crate::tools::agent_exec::protocol::EnvelopeInvalid;
use serde_json::json;

const NOTE: &str = "The title is still not escaped.";

/// Two passes scripted up to the second review: the first review raises R1.1
/// and R1.2, both major.
fn second_review(name: &'static str, budget: u64) -> Scenario {
    Scenario::named(name)
        .with_setting(Setting::PassBudget, budget)
        .work_turn(Script::reports_success().writes("src/panel.ts", "1\n"))
        .review_turn(Script::answers_revise_with(vec![
            finding(ReviewSeverity::Major, "The list is not escaped."),
            finding(ReviewSeverity::Major, "The title is not escaped."),
        ]))
        .work_turn(Script::reports_success().writes("src/panel.ts", "2\n"))
}

// GRL-FR-AXSN, GRL-FR-ADGD, GRL-FR-FZAB, GRL-FR-GQAB, GXD-FR-HAQW, GXD-FR-QPFT,
// GRL-FR-RHST: the second review gets both open findings, resolves one, leaves
// one with a note, and raises one. The next work turn gets the two that stand,
// in ID order, and the settled one as history.
#[test]
fn a_recheck_carries_the_open_findings_from_pass_to_pass() {
    second_review("open findings travel", 3)
        .review_turn(
            Script::answers_revise(ReviewSeverity::Major, "The gate runs twice.")
                .rechecks(vec![resolved("R1.1"), unresolved("R1.2", NOTE)]),
        )
        .work_turn(Script::reports_success().writes("src/panel.ts", "3\n"))
        .review_turn(Script::answers_ready("The work answers the prompt."))
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| d.part("work").open_findings(&[]).addressable(&[]))
        .expect_dispatch(2, |d| d.part("work").open_findings(&["R1.1", "R1.2"]))
        .expect_dispatch(3, |d| {
            d.part("review")
                .open_findings(&["R1.1", "R1.2"])
                .addressable(&["R1.1", "R1.2"])
                .has_no_field("review_history")
        })
        .expect_dispatch(4, |d| {
            d.part("work")
                .pass(3)
                .open_findings(&["R1.2", "R2.1"])
                .addressable(&["R1.2", "R2.1"])
                .field_contains("loop_instruction", "1. R1.2 [major] The title is not escaped.")
                .field_contains("loop_instruction", NOTE)
                .field_contains("loop_instruction", "2. R2.1 [major] The gate runs twice.")
                .field_contains("loop_instruction", "Files: src/panel.ts")
                .review_history_passes(&[1])
        })
        .expect_review_history_passes(&[1, 1, 2])
        .expect_findings(&[
            ("R1.1", "resolved", 0),
            ("R1.2", "resolved", 1),
            ("R2.1", "resolved", 0),
        ]);
}

// GRL-FR-UQNV, GRL-FR-VIAT, GRL-FR-GQAB: a `revise` that holds only an
// unresolved major finding is a verdict, does not end the run, and starts the
// next pass on that finding.
#[test]
fn an_unresolved_finding_alone_starts_the_next_pass() {
    second_review("unresolved alone", 3)
        .review_turn(
            Script::answers_revise_with(Vec::new())
                .rechecks(vec![resolved("R1.1"), unresolved("R1.2", NOTE)]),
        )
        .work_turn(Script::reports_success())
        .review_turn(Script::answers_ready("The work answers the prompt."))
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(4, |d| d.part("work").pass(3).open_findings(&["R1.2"]))
        .expect_turns(3, 3);
}

// GRL-FR-UQNV, GRL-FR-ADGD, GOB-FR-BWWN: the advisory rule counts the unresolved
// and the new findings together, each at its severity, and no resolved one.
#[test]
fn the_advisory_rule_counts_unresolved_and_new_findings() {
    let minor = |text| finding(ReviewSeverity::Minor, text);
    let first = || {
        // One minor finding alone would end the run, so a major one is beside it.
        Scenario::named("advisory count")
            .with_setting(Setting::PassBudget, 2)
            .work_turn(Script::reports_success().writes("src/panel.ts", "1\n"))
            .review_turn(Script::answers_revise_with(vec![
                finding(ReviewSeverity::Major, "The list is not escaped."),
                minor("The label is long."),
            ]))
            .work_turn(Script::reports_success())
    };
    let recheck = || vec![resolved("R1.1"), unresolved("R1.2", NOTE)];
    let ended = first()
        .review_turn(
            Script::answers_revise_with(vec![minor("A comment is old.")]).rechecks(recheck()),
        )
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_findings(&[
            ("R1.1", "resolved", 0),
            ("R1.2", "advisory", 1),
            ("R2.1", "advisory", 0),
        ]);
    let passes = &ended.run.observability.passes;
    assert_eq!(passes.iter().map(|p| p.advisory).collect::<Vec<_>>(), [false, true]);
    assert_eq!(passes[1].prior_findings, recheck());
    assert_eq!(passes[1].findings[0].id.as_deref(), Some("R2.1"));

    first()
        .review_turn(
            Script::answers_revise_with(vec![minor("A comment is old."), minor("A name is long.")])
                .rechecks(recheck()),
        )
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor);
    first()
        .review_turn(
            Script::answers_revise_with(vec![minor("A comment is old.")])
                .rechecks(vec![unresolved("R1.1", NOTE), resolved("R1.2")]),
        )
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor);
}

// GRL-FR-AKGT, GRL-FR-HXQP, GRL-FR-OFRC, GRL-FR-MZHT, GRL-FR-PUSL: a review that
// leaves out an open finding is asked again once, in its session and checkout,
// with the IDs it left out. Nothing of the refused verdict is recorded.
#[test]
fn a_missing_recheck_is_corrected_in_the_review_session() {
    let outcome = second_review("missing re-check", 2)
        .review_turn(
            Script::answers_revise(ReviewSeverity::Critical, "Lost with the refused verdict.")
                .rechecks(vec![resolved("R1.1"), resolved("the-agent-made-this-up")])
                .leaves_a_session(),
        )
        .review_turn(Script::answers_ready("The work answers the prompt."))
        .run();
    let checkout = outcome.dispatches()[3].directory.clone();
    let outcome = outcome
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(4, |d| {
            d.part("review")
                .pass(2)
                .directory(&checkout)
                .resumes_session("s1")
                .open_findings(&["R1.1", "R1.2"])
                .field_contains("correction", "exactly one entry for each finding")
                .json_field(
                    "prior_findings_refusal",
                    &json!({ "missing": ["R1.2"], "repeated": [], "without_note": [],
                             "unknown_count": 1, "out_of_order": false }),
                )
        })
        .expect_findings(&[("R1.1", "resolved", 0), ("R1.2", "resolved", 0)])
        .expect_review_history_passes(&[1, 1])
        .expect_turns(2, 3)
        .expect_no_pending_correction()
        .expect_records(
            "turn answer refused",
            "stage_transition",
            &[&[("part", json!("review")), ("refusal", json!("prior_findings_mismatch"))]],
        );
    // GRL-FR-OFRC: no text of the agent goes into the correction or a log record.
    let correction = serde_json::to_string(&outcome.dispatches()[4].input).unwrap();
    assert!(!correction.contains("the-agent-made-this-up"));
    let filter = crate::logging::LogFilter {
        min_level: crate::logging::LogLevel::Debug,
        ..crate::logging::LogFilter::default()
    };
    let page = crate::logging::BUFFER.query(&filter, None, 20_000).expect("the records");
    let records = serde_json::to_string(&page.records).unwrap();
    assert!(records.contains("prior_findings_mismatch"), "the refusal is logged");
    for text in ["the-agent-made-this-up", "Lost with the refused verdict."] {
        assert!(!records.contains(text), "a record holds agent text: {text}");
    }
}

// GRL-FR-AXSN, GRL-FR-AKGT: a verdict that leaves the field out, or gives an
// empty list, answers no open finding, so it is corrected with every ID.
#[test]
fn a_verdict_without_a_recheck_is_corrected() {
    let ready = || Script::answers_ready("Fine.");
    for wrong in [ready().leaving_out_the_recheck(), ready().rechecks(Vec::new())] {
        second_review("no re-check at all", 2)
            .review_turn(wrong.leaves_a_session())
            .review_turn(Script::answers_ready("The work answers the prompt."))
            .run()
            .expect_state(GraduationRunState::Completed)
            .expect_dispatch(4, |d| {
                d.resumes_session("s1").json_field(
                    "prior_findings_refusal",
                    &json!({ "missing": ["R1.1", "R1.2"], "repeated": [], "without_note": [],
                             "unknown_count": 0, "out_of_order": false }),
                )
            });
    }
}

// GRL-FR-UQNV: one unresolved minor finding alone, with no new finding beside
// it, ends the run as advisory.
#[test]
fn an_unresolved_minor_finding_alone_ends_as_advisory() {
    Scenario::named("one minor left")
        .work_turn(Script::reports_success().writes("src/panel.ts", "1\n"))
        .review_turn(Script::answers_revise_with(vec![
            finding(ReviewSeverity::Major, "The list is not escaped."),
            finding(ReviewSeverity::Minor, "The label is long."),
        ]))
        .work_turn(Script::reports_success())
        .review_turn(
            Script::answers_revise_with(Vec::new())
                .rechecks(vec![resolved("R1.1"), unresolved("R1.2", NOTE)]),
        )
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_findings(&[("R1.1", "resolved", 0), ("R1.2", "advisory", 1)]);
}

// GRL-FR-AXSN, GRL-FR-VBCL: a review that asks the author answers no finding.
// The fresh review after the answer gets the same open findings.
#[test]
fn a_review_that_escalates_changes_no_open_finding() {
    second_review("review escalates", 2)
        .review_turn(Script::escalates(&["Which title is meant?"]))
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_findings(&[("R1.1", "open", 0), ("R1.2", "open", 0)])
        .answered(&["The panel's."], vec![Script::answers_ready("The work answers the prompt.")])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| d.part("review").open_findings(&["R1.1", "R1.2"]));
}

// GRL-FR-VLZG, GRL-FR-MZHT: `ready` over an unresolved finding is corrected, and
// is not read as `revise`. The corrected verdict counts.
#[test]
fn ready_over_an_unresolved_finding_is_corrected() {
    second_review("ready over unresolved", 2)
        .review_turn(
            Script::answers_ready("Good enough.")
                .rechecks(vec![resolved("R1.1"), unresolved("R1.2", NOTE)])
                .leaves_a_session(),
        )
        .review_turn(
            Script::answers_revise_with(Vec::new())
                .rechecks(vec![resolved("R1.1"), unresolved("R1.2", NOTE)]),
        )
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_dispatch(4, |d| {
            d.resumes_session("s1")
                .field_contains("correction", "both cannot be true")
                .has_no_field("prior_findings_refusal")
        })
        .expect_findings(&[("R1.1", "resolved", 0), ("R1.2", "open", 1)]);
}

// GRL-FR-HXQP, GRL-FR-TVXI, GRL-FR-NSEY: a correction that is wrong too makes the
// verdict one that cannot be read, so a fresh review is asked. A second one
// rests the run `blocked`, and the open findings stand as they were.
#[test]
fn a_recheck_refused_twice_is_an_unreadable_verdict() {
    let wrong =
        || Script::answers_ready("Fine.").rechecks(vec![resolved("R1.1")]).leaves_a_session();
    second_review("re-check refused twice", 2)
        .review_turn(wrong())
        .review_turn(wrong())
        .review_turn(wrong())
        .review_turn(wrong())
        .run()
        .expect_state(GraduationRunState::Blocked)
        .expect_blocker("review_verdict_invalid")
        .expect_dispatch(4, |d| d.resumes_session("s1"))
        .expect_dispatch(5, |d| {
            d.part("review")
                .resumes_no_session()
                .has_no_field("prior_findings_refusal")
                .field_contains("correction", "`prior_findings`")
        })
        .expect_dispatch(6, |d| d.resumes_session("s1"))
        .expect_turns(2, 5)
        .expect_findings(&[("R1.1", "open", 0), ("R1.2", "open", 0)])
        .continued(vec![Script::answers_ready("The work answers the prompt.")])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| d.part("review").open_findings(&["R1.1", "R1.2"]));
}

// GRL-FR-HXQP, GRL-FR-PTCE: with no session to resume, or a vendor that does not
// resume it, a fresh review is asked. The run does not rest on
// `unreadable_answer`, and no correction stays pending.
#[test]
fn a_recheck_that_cannot_be_corrected_gets_a_fresh_review() {
    second_review("no session to correct in", 2)
        .review_turn(Script::answers_ready("Fine.").rechecks(vec![resolved("R1.1")]))
        .review_turn(Script::answers_ready("The work answers the prompt."))
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(4, |d| d.part("review").resumes_no_session())
        .expect_records(
            "review verdict refused",
            "review_turn",
            &[&[("refusal", json!("prior_findings_mismatch")), ("refusals", json!(1))]],
        )
        .expect_no_pending_correction();
    second_review("not resumed", 2)
        .review_turn(
            Script::answers_ready("Fine.").rechecks(vec![resolved("R1.1")]).leaves_a_session(),
        )
        .review_turn(Script::cannot_resume())
        .review_turn(Script::answers_ready("The work answers the prompt."))
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(5, |d| d.part("review").resumes_no_session())
        .expect_no_pending_correction();
}

// GRL-FR-HWLD, GRL-FR-OFRC, GRL-FR-QEUP: a correction of a re-check that a pause
// stopped is the first turn after Continue, with the same refusal, the same open
// findings, and the session of the refused turn.
#[test]
fn a_recheck_correction_survives_a_pause() {
    let refusal = json!({ "missing": ["R1.2"], "repeated": [], "without_note": [],
                          "unknown_count": 0, "out_of_order": false });
    second_review("re-check correction paused", 2)
        .review_turn(
            Script::answers_ready("Fine.").rechecks(vec![resolved("R1.1")]).leaves_a_session(),
        )
        .review_turn(Script::is_cancelled().pausing_the_run())
        .run()
        .expect_state(GraduationRunState::Interrupted)
        .expect_interruption("author_pause")
        .continued(vec![Script::answers_ready("The work answers the prompt.")])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| {
            d.part("review")
                .resumes_session("s1")
                .open_findings(&["R1.1", "R1.2"])
                .json_field("prior_findings_refusal", &refusal)
        })
        .expect_findings(&[("R1.1", "resolved", 0), ("R1.2", "resolved", 0)]);
}

// GRL-FR-HWLD, GRL-FR-PTCE: a pause during the review that then answers with a
// wrong re-check records nothing of it and saves the correction for Continue.
#[test]
fn a_recheck_refused_under_a_pause_is_corrected_after_continue() {
    second_review("re-check refused under a pause", 2)
        .review_turn(
            Script::answers_ready("Fine.")
                .rechecks(vec![resolved("R1.1")])
                .leaves_a_session()
                .pausing_the_run()
                .finishing_anyway(),
        )
        .run()
        .expect_state(GraduationRunState::Interrupted)
        .expect_findings(&[("R1.1", "open", 0), ("R1.2", "open", 0)])
        .continued(vec![Script::answers_ready("The work answers the prompt.")])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| {
            d.part("review")
                .resumes_session("s1")
                .field_contains("correction", "exactly one entry for each finding")
                .json_field(
                    "prior_findings_refusal",
                    &json!({ "missing": ["R1.2"], "repeated": [], "without_note": [],
                             "unknown_count": 0, "out_of_order": false }),
                )
        });
}

// GRL-FR-JVNB, GRL-FR-HXQP: a turn is corrected once. A malformed answer whose
// correction has a wrong re-check gets a fresh review, and a wrong re-check whose
// correction is malformed rests the run.
#[test]
fn a_review_turn_is_corrected_once_for_either_cause() {
    let wrong =
        || Script::answers_ready("Fine.").rechecks(vec![resolved("R1.1")]).leaves_a_session();
    second_review("malformed, then a wrong re-check", 2)
        .review_turn(Script::answers_refused(EnvelopeInvalid::Malformed))
        .review_turn(wrong())
        .review_turn(Script::answers_ready("The work answers the prompt."))
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(5, |d| d.part("review").resumes_no_session());
    second_review("a wrong re-check, then malformed", 2)
        .review_turn(wrong())
        .review_turn(Script::answers_refused(EnvelopeInvalid::Malformed))
        .run()
        .expect_state(GraduationRunState::Interrupted)
        .expect_interruption("unreadable_answer");
}

// GRL-FR-VIAT, GRL-FR-TVXI: a `revise` that resolves every open finding and
// raises none has nothing to correct, so it is no verdict.
#[test]
fn a_revise_with_nothing_to_correct_is_asked_again() {
    second_review("nothing to correct", 2)
        .review_turn(
            Script::answers_revise_with(Vec::new())
                .rechecks(vec![resolved("R1.1"), resolved("R1.2")])
                .leaves_a_session(),
        )
        .review_turn(Script::answers_ready("The work answers the prompt."))
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(4, |d| d.part("review").resumes_no_session());
}

// GRL-FR-XBUE, GRL-FR-AXSN: a run that spent its budget rests with its open
// finding set. Continue gives it to the next work turn, and the next review
// answers all of it.
#[test]
fn a_spent_budget_keeps_the_open_finding_set() {
    second_review("budget spent with open findings", 2)
        .review_turn(
            Script::answers_revise(ReviewSeverity::Major, "The gate runs twice.")
                .rechecks(vec![resolved("R1.1"), unresolved("R1.2", NOTE)]),
        )
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_rest_reason("pass_budget_exhausted", 2)
        .expect_findings(&[("R1.1", "resolved", 0), ("R1.2", "open", 1), ("R2.1", "open", 0)])
        .continued(vec![
            Script::reports_success(),
            Script::answers_ready("The work answers the prompt."),
        ])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| d.part("work").pass(3).open_findings(&["R1.2", "R2.1"]))
        .expect_dispatch(1, |d| d.part("review").open_findings(&["R1.2", "R2.1"]));
}

// GXD-FR-HAAE, GXD-FR-QPFT, GOB-FR-BWWN: a run recorded before findings had an
// ID goes on. It has no open finding, its review answers none, and the work turn
// still gets the instruction and no latest finding as settled.
#[test]
fn a_run_recorded_without_a_findings_ledger_goes_on() {
    second_review("no ledger on disk", 2)
        .review_turn(Script::is_cancelled().pausing_the_run())
        .run()
        .rewriting_checkpoint(|checkpoint: &mut GraduationCheckpoint| {
            checkpoint.findings.clear();
            checkpoint.resume_part = None;
            for entry in &mut checkpoint.review_history {
                entry.finding.id = None;
            }
        })
        .continued(vec![
            Script::reports_success(),
            Script::answers_ready("The work answers the prompt."),
        ])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| {
            d.part("work")
                .open_findings(&[])
                .field_contains("loop_instruction", "The title is not escaped.")
                .has_no_field("review_history")
        })
        .expect_dispatch(1, |d| d.part("review").open_findings(&[]))
        .expect_findings(&[]);
}

// GRL-FR-MRVK, GRL-FR-UQNV, GRL-FR-TDYL, GXD-FR-HAQW: a merge review that leaves
// one minor finding is never advisory. Its work turns may name the conflicts and
// the open findings, and its review turns the open findings alone.
#[test]
fn a_merge_run_tracks_its_findings_and_its_conflicts() {
    conflicted_merge("merge re-check")
        .with_merge(as_one_commit())
        .merge_work_turn(Script::reports_success().writes("README.md", "both sides\n"))
        .merge_review_turn(Script::answers_revise(ReviewSeverity::Minor, "A line is long."))
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(
            Script::answers_revise_with(Vec::new()).rechecks(vec![unresolved("R1.1", NOTE)]),
        )
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_rest_reason("pass_budget_exhausted", 2)
        .expect_dispatch(0, |d| d.part("merge_work").addressable(&["C1"]))
        .expect_dispatch(1, |d| d.part("merge_review").addressable(&[]))
        .expect_dispatch(2, |d| d.part("merge_work").addressable(&["R1.1", "C1"]))
        .expect_dispatch(3, |d| d.part("merge_review").addressable(&["R1.1"]))
        .expect_findings(&[("R1.1", "open", 1)]);
}

// GRL-FR-HXQP, GRL-FR-MRVK: a merge review is corrected on the same terms, in
// its session and checkout, and still carries the merge.
#[test]
fn a_wrong_recheck_of_a_merge_review_is_corrected() {
    let outcome = conflicted_merge("merge re-check corrected")
        .with_merge(as_one_commit())
        .merge_work_turn(Script::reports_success().writes("README.md", "both sides\n"))
        .merge_review_turn(Script::answers_revise(ReviewSeverity::Major, "The limit is lost."))
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(Script::answers_ready("Fine.").rechecks(Vec::new()).leaves_a_session())
        .merge_review_turn(Script::answers_ready("Both intents stand."))
        .run();
    let checkout = outcome.dispatches()[3].directory.clone();
    outcome
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(4, |d| {
            d.part("merge_review")
                .directory(&checkout)
                .resumes_session("s1")
                .open_findings(&["R1.1"])
                .merge_conflict("README.md", "updated", "updated")
        })
        .expect_findings(&[("R1.1", "resolved", 0)]);
}

// GRL-FR-NDHW, GRL-FR-YRJE: a `ready` merge review over a conflict marker that
// still stands is replaced. The re-check it gave stands, in the ledger and in
// the pass record, and the application's own finding gets the next ID.
#[test]
fn a_replaced_merge_review_keeps_its_recheck() {
    let outcome = conflicted_merge("marker after a re-check")
        .with_merge(as_one_commit())
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(Script::answers_revise(ReviewSeverity::Major, "The limit is lost."))
        .merge_work_turn(Script::reports_success())
        .merge_review_turn(Script::answers_ready("Both intents stand."))
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_findings(&[("R1.1", "resolved", 0), ("R2.1", "open", 0)]);
    let last = outcome.run.observability.passes.last().unwrap().clone();
    assert_eq!(last.prior_findings, [resolved("R1.1")]);
    assert_eq!(last.findings[0].id.as_deref(), Some("R2.1"));
}
