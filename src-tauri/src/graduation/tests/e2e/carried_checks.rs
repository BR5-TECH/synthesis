//! Journey 57 of the coverage matrix: a turn does not repeat a
//! check that an earlier turn ran on the same files
//! (`../../../../../specifications/infra/GTE-graduation-end-to-end-tests.md`
//! GTE-FR-QMVR; `../ai/GRL-graduation-loop.md` GRL-FR-KYYW, GRL-FR-ICGH,
//! GRL-FR-DWRG, GRL-FR-NWIV, GRL-FR-XWOU, GRL-FR-MBQB, GRL-FR-ZTQI).
//!
//! The agent says which checks it ran and which it carried. The application says
//! what changed between the end of the turn that ran a check and the review.
//! What a turn edits after a check in the same turn is the agent's to say
//! (GRL-FR-SQWB).

use super::merge_arrange::{as_one_commit, conflicted_merge};
use super::scenario::{Scenario, Setting, TurnScript as Script};
use super::script::{check_carried, check_failed, check_passed, check_waived};
use crate::graduation::{GraduationRunState, ReviewSeverity};
use serde_json::json;

const REPORT: &str = ".synthesis-checks/report.md";
/// A tree that Git does not hold.
const GONE: &str = "0123456789012345678901234567890123456789";

/// One `earlier_checks` entry (GRL-FR-DWRG).
fn since(checks: &[&str], paths: &[&str]) -> serde_json::Value {
    json!({ "checks": checks, "changed_paths": paths, "changed_paths_omitted": 0 })
}

/// The `reported_checks` of a review (GRL-FR-ZTQI).
fn reported(ran: &[&str], carried: &[(&str, &[&str])]) -> serde_json::Value {
    let carried: Vec<serde_json::Value> = carried
        .iter()
        .map(|(name, paths)| {
            json!({ "name": name, "changed_paths": paths, "changed_paths_omitted": 0 })
        })
        .collect();
    json!({ "ran": ran, "carried": carried })
}

/// A work turn whose checks `records` it recorded under a report of its own.
fn records(report: &str, records: Vec<serde_json::Value>) -> Script {
    Script::reports_checks(records).writes(REPORT, report)
}

fn revise(what: &str) -> Script {
    Script::answers_revise(ReviewSeverity::Major, what)
}

fn ready() -> Script {
    Script::answers_ready("The work answers the prompt.")
}

// GRL-FR-KYYW, GRL-FR-ICGH, GRL-FR-DWRG, GRL-FR-ZTQI, GRL-FR-MBQB: a turn that
// asked the author about one red check leaves its record. The turn that takes
// the answer edits nothing, carries each check, the waived one included, and
// the review is told that nothing changed after they ran.
#[test]
fn the_answer_of_an_escalation_carries_every_check() {
    Scenario::named("answer carries the checks")
        .work_turn(
            Script::escalates(&["May the tmux tests fail?"])
                .writes("src/panel.ts", "1\n")
                .writes(REPORT, "build: 0\ntests: 100\n"),
        )
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor)
        .expect_dispatch(0, |d| d.lacks("earlier_checks"))
        .answered(
            &["Yes, they may fail."],
            vec![
                Script::reports_checks(vec![
                    check_carried(check_passed("build")),
                    check_carried(check_waived("tests", 100, 1)),
                ]),
                ready(),
            ],
        )
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["work", "review"])
        .expect_dispatch(0, |d| {
            d.purpose("escalation_answer")
                // No answer named a check yet, so one entry stands for each.
                .field_is("earlier_checks", json!([since(&[], &[])]))
                .lacks("reported_checks")
                .directory_held(REPORT, "build: 0\ntests: 100\n")
        })
        .expect_dispatch(1, |d| {
            d.field_is("reported_checks", reported(&[], &[("build", &[]), ("tests", &[])]))
                .lacks("earlier_checks")
                .directory_held(REPORT, "build: 0\ntests: 100\n")
        })
        .expect_committed_paths(&["src/panel.ts"]);
}

// GRL-FR-KYYW, GTE-FR-QMVR: the same holds for a merge run.
#[test]
fn a_merge_turn_that_takes_an_answer_carries_every_check() {
    conflicted_merge("merge answer carries the checks")
        .with_merge(as_one_commit())
        .merge_work_turn(
            Script::escalates(&["May the tmux tests fail?"])
                .writes("README.md", "both sides\n")
                .writes(REPORT, "tests: 100\n"),
        )
        .run()
        .expect_state(GraduationRunState::AwaitingAuthor)
        .answered(
            &["Yes, they may fail."],
            vec![
                Script::reports_checks(vec![check_carried(check_waived("tests", 100, 1))]),
                ready(),
            ],
        )
        .expect_dispatch(0, |d| {
            d.part("merge_work")
                .field_is("earlier_checks", json!([since(&[], &[])]))
                .directory_held(REPORT, "tests: 100\n")
        })
        .expect_dispatch(1, |d| {
            d.part("merge_review").field_is("reported_checks", reported(&[], &[("tests", &[])]))
        });
}

// GRL-FR-NWIV, GRL-FR-ZTQI: a review that only misses one check gets that check
// and no other, on the same files.
#[test]
fn a_revise_turn_with_no_edit_runs_only_the_missing_check() {
    Scenario::named("only the missing check")
        .work_turn(records("tests: 0\n", vec![check_passed("tests")]).writes("src/panel.ts", "1\n"))
        .review_turn(revise("The lint check is missing."))
        .work_turn(records(
            "tests: 0, carried\nlint: 0\n",
            vec![check_carried(check_passed("tests")), check_passed("lint")],
        ))
        .review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(1, |d| d.field_is("reported_checks", reported(&["tests"], &[])))
        .expect_dispatch(2, |d| {
            d.purpose("revise")
                .field_is("earlier_checks", json!([since(&["tests"], &[])]))
                .directory_held(REPORT, "tests: 0\n")
        })
        .expect_dispatch(3, |d| {
            d.field_is("reported_checks", reported(&["lint"], &[("tests", &[])]))
                .directory_held(REPORT, "tests: 0, carried\nlint: 0\n")
        });
}

// GRL-FR-ICGH, GRL-FR-DWRG, GRL-FR-ZTQI: an edit after a carried check stays
// visible to each review and each later turn, until a turn runs that check.
#[test]
fn a_change_that_a_carried_check_did_not_see_stays_visible() {
    let checks = || vec![check_passed("specs"), check_passed("tests")];
    Scenario::named("carried over an edit")
        .with_setting(Setting::PassBudget, 4)
        .work_turn(records("1\n", checks()).writes("src/panel.ts", "1\n"))
        .review_turn(revise("The document is wrong."))
        .work_turn(
            records("2\n", vec![check_passed("specs"), check_carried(check_passed("tests"))])
                .writes("docs/panel.md", "text\n"),
        )
        .review_turn(revise("The tests read that file."))
        .work_turn(records("3\n", checks()))
        .review_turn(revise("Say it in the summary."))
        .work_turn(Script::reports_checks(vec![
            check_carried(check_passed("specs")),
            check_carried(check_passed("tests")),
        ]))
        .review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(3, |d| {
            d.field_is("reported_checks", reported(&["specs"], &[("tests", &["docs/panel.md"])]))
        })
        .expect_dispatch(4, |d| {
            d.list_holds("earlier_checks", since(&["tests"], &["docs/panel.md"]))
                .list_holds("earlier_checks", since(&["specs"], &[]))
        })
        .expect_dispatch(5, |d| d.field_is("reported_checks", reported(&["specs", "tests"], &[])))
        .expect_dispatch(6, |d| {
            d.field_is("earlier_checks", json!([since(&["specs", "tests"], &[])]))
        })
        .expect_dispatch(7, |d| {
            d.field_is("reported_checks", reported(&[], &[("specs", &[]), ("tests", &[])]))
        });
}

// GRL-FR-ICGH, GRL-FR-ZTQI, GRL-FR-SMZQ: a turn that edits code and reports only
// one of the checks moves the tree of that check alone. The review is told which
// check ran, so the old entry of the other one does not count, and a later turn
// that carries it shows the edit.
#[test]
fn a_check_that_an_answer_leaves_out_keeps_its_own_tree() {
    Scenario::named("one check left out")
        .with_setting(Setting::PassBudget, 3)
        .work_turn(
            records("lint: 0\ntests: 0\n", vec![check_passed("lint"), check_passed("tests")])
                .writes("src/panel.ts", "1\n"),
        )
        .review_turn(revise("The label is wrong."))
        .work_turn(
            records("lint: 0, again\ntests: 0\n", vec![check_passed("lint")])
                .writes("src/panel.ts", "2\n"),
        )
        .review_turn(revise("The tests did not run."))
        .work_turn(records(
            "3\n",
            vec![check_carried(check_passed("lint")), check_carried(check_passed("tests"))],
        ))
        .review_turn(ready())
        .run()
        .expect_dispatch(3, |d| d.field_is("reported_checks", reported(&["lint"], &[])))
        .expect_dispatch(4, |d| {
            d.list_holds("earlier_checks", since(&["tests"], &["src/panel.ts"]))
                .list_holds("earlier_checks", since(&["lint"], &[]))
        })
        .expect_dispatch(5, |d| {
            let carried: &[(&str, &[&str])] = &[("lint", &[]), ("tests", &["src/panel.ts"])];
            d.field_is("reported_checks", reported(&[], carried))
        });
}

// GRL-FR-ICGH, GRL-FR-SMZQ: an answer that names no check moves no tree, and the
// review reads that no check ran.
#[test]
fn an_answer_with_no_check_moves_no_tree() {
    Scenario::named("no check named")
        .with_setting(Setting::PassBudget, 3)
        .work_turn(records("tests: 0\n", vec![check_passed("tests")]).writes("src/panel.ts", "1\n"))
        .review_turn(revise("The label is wrong."))
        .work_turn(
            Script::reports_result(json!({ "checks": [], "no_checks_reason": "A small edit." }))
                .writes("src/panel.ts", "2\n"),
        )
        .review_turn(revise("The tests did not run."))
        .work_turn(records("tests: 0, again\n", vec![check_passed("tests")]))
        .review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(3, |d| d.field_is("reported_checks", reported(&[], &[])))
        .expect_dispatch(4, |d| {
            d.field_is("earlier_checks", json!([since(&["tests"], &["src/panel.ts"])]))
        });
}

// GRL-FR-ZTQI: a carried check under another name has no tree of its own, so
// the review gets the changes since every check.
#[test]
fn a_carried_check_under_a_new_name_shows_every_change() {
    Scenario::named("renamed check")
        .work_turn(
            records("nextest: 0\n", vec![check_passed("nextest")]).writes("src/panel.ts", "1\n"),
        )
        .review_turn(revise("The document is wrong."))
        .work_turn(
            records("cargo-nextest: 0\n", vec![check_carried(check_passed("cargo-nextest"))])
                .writes("docs/panel.md", "text\n"),
        )
        .review_turn(ready())
        .run()
        .expect_dispatch(3, |d| {
            let carried: &[(&str, &[&str])] = &[("cargo-nextest", &["docs/panel.md"])];
            d.field_is("reported_checks", reported(&[], carried))
        });
}

// GRL-FR-DWRG, GRL-FR-ICGH, GRL-FR-ZTQI: a check correction is told what changed
// since each check too. A check that it carries over the edits of the refused
// turn and its own shows both.
#[test]
fn a_check_correction_shows_the_edits_of_both_turns() {
    Scenario::named("correction over two edits")
        .work_turn(
            records("1\n", vec![check_passed("specs"), check_passed("tests")])
                .writes("src/panel.ts", "1\n"),
        )
        .review_turn(revise("The document is wrong."))
        .work_turn(
            records("2\n", vec![check_failed("specs", 1), check_carried(check_passed("tests"))])
                .writes("docs/a.md", "text\n")
                .leaves_a_session(),
        )
        .work_turn(
            records("3\n", vec![check_passed("specs"), check_carried(check_passed("tests"))])
                .writes("docs/b.md", "text\n"),
        )
        .review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(3, |d| {
            d.field_contains("check_correction", "did not pass")
                .list_holds("earlier_checks", since(&["tests"], &["docs/a.md"]))
                .list_holds("earlier_checks", since(&["specs"], &[]))
        })
        .expect_dispatch(4, |d| {
            let carried: &[(&str, &[&str])] = &[("tests", &["docs/a.md", "docs/b.md"])];
            d.field_is("reported_checks", reported(&["specs"], carried))
        });
}

// GRL-FR-DWRG, GRD-FR-OERK: the turn after Continue is told what the author
// edited while the run rested on its checks.
#[test]
fn an_edit_of_the_author_at_rest_reaches_the_turn_after_continue() {
    let red = || records("1\n", vec![check_passed("build"), check_failed("tests", 1)]);
    Scenario::named("author edits at rest")
        .work_turn(red().writes("src/panel.ts", "1\n").leaves_a_session())
        .work_turn(red().leaves_a_session())
        .work_turn(red().leaves_a_session())
        .run()
        .expect_checks_rest("checks_red", &[("tests", true, Some(1))])
        .expect_dispatch(2, |d| d.lacks("earlier_checks"))
        .dirtying_the_stream("src/a.ts", "author\n")
        .continued(vec![
            records("2\n", vec![check_passed("build"), check_passed("tests")]),
            ready(),
        ])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| {
            d.field_contains("check_correction", "did not pass")
                .field_is("earlier_checks", json!([since(&["build", "tests"], &["src/a.ts"])]))
        });
}

// GRL-FR-ZTQI: a review that starts after a rest reads the changes at its own
// dispatch, so an edit made during the rest is among them.
#[test]
fn an_edit_during_a_paused_review_is_shown_to_the_next_one() {
    Scenario::named("edit during a paused review")
        .with_setting(Setting::PassBudget, 3)
        .work_turn(records("1\n", vec![check_passed("tests")]).writes("src/panel.ts", "1\n"))
        .review_turn(revise("Say it in the summary."))
        .work_turn(records("2\n", vec![check_carried(check_passed("tests"))]))
        .review_turn(Script::is_cancelled().pausing_the_run())
        .run()
        .expect_state(GraduationRunState::Interrupted)
        .expect_dispatch(3, |d| d.field_is("reported_checks", reported(&[], &[("tests", &[])])))
        .dirtying_the_stream("src/a.ts", "author\n")
        .continued(vec![ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| {
            let carried: &[(&str, &[&str])] = &[("tests", &["src/a.ts"])];
            d.part("review").field_is("reported_checks", reported(&[], carried))
        });
}

// GRL-FR-ICGH, GRL-FR-KYYW: a later turn that is stopped moves no tree, so the
// turn after Continue sees every edit since the checks ran, also where the
// stopped turn wrote in the report.
#[test]
fn a_stopped_turn_moves_no_tree() {
    Scenario::named("stopped later turn")
        .work_turn(records("1\n", vec![check_passed("tests")]).writes("src/panel.ts", "1\n"))
        .review_turn(revise("The label is wrong."))
        .work_turn(
            Script::is_cancelled()
                .pausing_the_run()
                .writes("src/panel.ts", "2\n")
                .writes(REPORT, "half\n"),
        )
        .run()
        .expect_state(GraduationRunState::Interrupted)
        .continued(vec![records("3\n", vec![check_passed("tests")]), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| {
            d.directory_held(REPORT, "half\n")
                .field_is("earlier_checks", json!([since(&["tests"], &["src/panel.ts"])]))
        });
}

// GRL-FR-ICGH: an escalation of a turn that had a record moves no tree, because
// it does not say which checks it ran again.
#[test]
fn an_escalation_over_a_kept_record_moves_no_tree() {
    Scenario::named("escalation over a record")
        .work_turn(records("1\n", vec![check_passed("tests")]).writes("src/panel.ts", "1\n"))
        .review_turn(revise("The label is wrong."))
        .work_turn(
            Script::escalates(&["What should the label say?"])
                .writes("src/panel.ts", "2\n")
                .writes(REPORT, "2\n"),
        )
        .run()
        .answered(&["Save."], vec![records("3\n", vec![check_passed("tests")]), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| {
            d.field_is("earlier_checks", json!([since(&["tests"], &["src/panel.ts"])]))
        });
}

// GRL-FR-DWRG: an entry names at most 200 paths and counts the others.
#[test]
fn a_long_list_of_changes_is_bounded_and_counted() {
    let mut edits =
        records("2\n", vec![check_passed("specs"), check_carried(check_passed("tests"))]);
    for n in 0..203 {
        edits = edits.writes(&format!("docs/{n:03}.md"), "text\n");
    }
    Scenario::named("many changes")
        .work_turn(records("1\n", vec![check_passed("tests")]).writes("src/panel.ts", "1\n"))
        .review_turn(revise("Write the documents."))
        .work_turn(edits)
        .review_turn(ready())
        .run()
        .expect_dispatch(3, |d| {
            let carried = d.json("reported_checks")["carried"][0].clone();
            assert_eq!(carried["changed_paths"].as_array().unwrap().len(), 200);
            assert_eq!(carried["changed_paths_omitted"], json!(3));
            d
        });
}

// GRL-FR-KYYW: a check tree that cannot be read any more leaves nothing to
// carry, so the turn starts with an empty folder.
#[test]
fn a_check_tree_that_is_gone_leaves_no_record() {
    Scenario::named("check tree gone")
        .work_turn(Script::escalates(&["What should the label say?"]).writes(REPORT, "tests: 0\n"))
        .run()
        .rewriting_checkpoint(|checkpoint| {
            checkpoint.check_trees.as_mut().expect("a check tree").unnamed = Some(GONE.to_string());
        })
        .answered(
            &["Save."],
            vec![Script::reports_success().writes("src/panel.ts", "1\n"), ready()],
        )
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| d.lacks("earlier_checks").directory_lacks(REPORT));
}

// GRL-FR-ZTQI: a check tree that is lost before the review reads as a list that
// is not complete, and never as a check that ran on this change.
#[test]
fn a_check_tree_lost_before_the_review_is_not_an_unchanged_check() {
    Scenario::named("check tree gone before the review")
        .work_turn(
            Script::escalates(&["May the tests fail?"])
                .writes("src/panel.ts", "1\n")
                .writes(REPORT, "tests: 1\n"),
        )
        .run()
        .answered(
            &["Yes."],
            vec![
                Script::reports_checks(vec![check_carried(check_waived("tests", 1, 1))]),
                Script::is_cancelled().pausing_the_run(),
            ],
        )
        .expect_state(GraduationRunState::Interrupted)
        .rewriting_checkpoint(|checkpoint| {
            checkpoint.check_trees.as_mut().expect("a check tree").unnamed = Some(GONE.to_string());
        })
        .continued(vec![ready()])
        .expect_dispatch(0, |d| {
            let unknown =
                json!({ "name": "tests", "changed_paths": [], "changed_paths_omitted": 1 });
            d.part("review").field_is("reported_checks", json!({ "ran": [], "carried": [unknown] }))
        });
}

// GRL-FR-XWOU: a turn that says it ran a check and recorded nothing leaves its
// review no report, and not the report of the turn before. A check correction
// between the two changes nothing about that.
#[test]
fn a_check_that_ran_without_an_entry_leaves_the_review_no_report() {
    let first = || records("tests: 0\n", vec![check_passed("tests")]).writes("src/panel.ts", "1\n");
    Scenario::named("ran and not recorded")
        .work_turn(first())
        .review_turn(revise("The label is wrong."))
        .work_turn(
            Script::reports_checks(vec![check_passed("tests")]).writes("src/panel.ts", "2\n"),
        )
        .review_turn(ready())
        .run()
        .expect_dispatch(2, |d| d.directory_held(REPORT, "tests: 0\n"))
        .expect_dispatch(3, |d| d.field("checks", "missing").directory_lacks(REPORT));

    Scenario::named("ran and not recorded, with a correction")
        .work_turn(first())
        .review_turn(revise("The label is wrong."))
        .work_turn(
            Script::reports_checks(vec![check_failed("tests", 1)])
                .writes("src/panel.ts", "2\n")
                .leaves_a_session(),
        )
        .work_turn(
            Script::reports_checks(vec![check_passed("tests")]).writes("src/panel.ts", "3\n"),
        )
        .review_turn(ready())
        .run()
        .expect_dispatch(4, |d| d.field("checks", "missing").directory_lacks(REPORT));
}

// GRL-FR-XWOU, GRD-FR-OERK: Continue from `checks_not_passed` starts an episode,
// so the report it starts with is not the record of its turn either.
#[test]
fn a_turn_after_continue_that_records_nothing_leaves_no_report() {
    let red = |report| records(report, vec![check_failed("tests", 1)]).leaves_a_session();
    Scenario::named("nothing recorded after continue")
        .work_turn(red("1\n").writes("src/panel.ts", "1\n"))
        .work_turn(red("2\n"))
        .work_turn(red("3\n"))
        .run()
        .expect_checks_rest("checks_red", &[("tests", true, Some(1))])
        .continued(vec![Script::reports_checks(vec![check_passed("tests")]), ready()])
        .expect_dispatch(0, |d| d.directory_held(REPORT, "3\n"))
        .expect_dispatch(1, |d| d.field("checks", "missing").directory_lacks(REPORT));
}

// GRL-FR-ICGH, GRL-FR-MBQB: a first answer with no valid record says nothing
// about when its checks ran, so its correction has nothing to carry.
#[test]
fn an_answer_with_no_record_sets_no_tree() {
    Scenario::named("no record, no tree")
        .work_turn(
            Script::reports_result(json!({ "summary": "half an edit" }))
                .writes("src/panel.ts", "1\n")
                .writes(REPORT, "tests: 0\n")
                .leaves_a_session(),
        )
        .work_turn(records("tests: 0, again\n", vec![check_passed("tests")]))
        .review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(1, |d| {
            d.field_contains("check_correction", "no valid check record")
                .lacks("earlier_checks")
                .directory_held(REPORT, "tests: 0\n")
        });
}

// GRL-FR-MBQB: a red check with no decision of the author is not carried past
// the gate, whatever the answer says.
#[test]
fn a_red_check_is_not_carried_without_a_decision() {
    Scenario::named("red carried check")
        .work_turn(Script::escalates(&["What should the label say?"]).writes(REPORT, "tests: 1\n"))
        .run()
        .answered(
            &["Save."],
            vec![
                Script::reports_checks(vec![check_carried(check_failed("tests", 1))])
                    .writes("src/panel.ts", "1\n"),
                records("tests: 0\n", vec![check_passed("tests")]),
                ready(),
            ],
        )
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["work", "work", "review"])
        .expect_dispatch(1, |d| d.field_contains("check_correction", "did not pass"))
        .expect_dispatch(2, |d| d.field_is("reported_checks", reported(&["tests"], &[])));
}

// GRL-FR-MBQB: a first turn has no record to carry a check from, so the check
// reads as not finished and the turn gets its correction.
#[test]
fn a_first_turn_cannot_carry_a_check() {
    Scenario::named("nothing to carry")
        .work_turn(
            Script::reports_checks(vec![check_carried(check_passed("tests"))])
                .writes("src/panel.ts", "1\n"),
        )
        .work_turn(Script::reports_checks(vec![check_passed("tests")]))
        .review_turn(ready())
        .run()
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch_order(&["work", "work", "review"])
        .expect_dispatch(1, |d| d.field_contains("check_correction", "did not finish"))
        .expect_records(
            "work answer gated",
            "stage_transition",
            &[&[("cause", json!("checks_unfinished")), ("carried", json!(1))]],
        );
}

// GRL-FR-KYYW, GRL-FR-ICGH: a first turn that did not complete says nothing
// about its record, so the next turn starts with an empty folder.
#[test]
fn a_first_turn_that_did_not_complete_leaves_no_record() {
    Scenario::named("stopped turn leaves no record")
        .work_turn(
            Script::is_cancelled()
                .pausing_the_run()
                .writes("src/panel.ts", "1\n")
                .writes(REPORT, "tests: 0\n"),
        )
        .run()
        .expect_state(GraduationRunState::Interrupted)
        .continued(vec![Script::reports_success(), ready()])
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| d.lacks("earlier_checks").directory_lacks(REPORT));
}

// GRL-FR-KYYW: an earlier turn that wrote no report leaves nothing to carry.
#[test]
fn a_turn_with_no_report_leaves_no_record() {
    Scenario::named("no report, no record")
        .work_turn(Script::escalates(&["What should the label say?"]))
        .run()
        .answered(
            &["Save."],
            vec![Script::reports_success().writes("src/panel.ts", "1\n"), ready()],
        )
        .expect_state(GraduationRunState::Completed)
        .expect_dispatch(0, |d| d.lacks("earlier_checks"));
}
