//! What the instructions and the task input say about the check gate
//! (`../ai/GRL-graduation-loop.md` GRL-FR-JGBX, GRL-FR-WRHT, GRL-FR-XSFA,
//! GRL-FR-IPNO, GRL-FR-NTFD, GRL-FR-PNLQ).

use super::*;

fn work_instructions() -> [(&'static str, String); 2] {
    [
        (
            "work.md",
            crate::prompts::instruction_text(include_str!(
                "../../../../resources/prompts/graduation/work.md"
            )),
        ),
        (
            "merge-work.md",
            crate::prompts::instruction_text(include_str!(
                "../../../../resources/prompts/graduation/merge-work.md"
            )),
        ),
    ]
}

fn review_instructions() -> [(&'static str, String); 2] {
    [
        (
            "review.md",
            crate::prompts::instruction_text(include_str!(
                "../../../../resources/prompts/graduation/review.md"
            )),
        ),
        (
            "merge-review.md",
            crate::prompts::instruction_text(include_str!(
                "../../../../resources/prompts/graduation/merge-review.md"
            )),
        ),
    ]
}

// GRL-FR-JGBX, GRL-FR-IJTT: both work instructions say that a turn ends with
// every required check passed or with an escalation, that the environment is
// no exception, and that a success lists each full check in `result.checks`.
// The old way out — a failure the review reads — is gone.
#[test]
fn the_work_instructions_end_a_turn_green_or_with_an_escalation() {
    for (name, text) in work_instructions() {
        for needed in [
            "**Your turn ends with every check the project requires passed, or with an escalation to the author.**",
            "such as the environment",
            "is no exception",
            "answer `escalation_required` and ask the author",
            "A success carries `result`, with `checks`: one entry for each full check, as `.synthesis-checks/report.md` records it.",
            "`name`, `command`, `finished`",
            "`exit_status`",
            "`no_checks_reason`",
            "Report success only where every entry finished with exit status 0 or carries `waived_by`.",
            "do not report `outcome: \"failure\"`",
        ] {
            assert!(text.contains(needed), "{name} does not say `{needed}`");
        }
        for gone in [
            "or say plainly in your summary that you could not and why",
            "A review will read the working copy either way",
        ] {
            assert!(!text.contains(gone), "{name} still says `{gone}`");
        }
    }
}

// GRL-FR-WRHT, GRL-FR-HLNB: `waived_by` cites a decision of `input.decisions`
// in which the author lets that check fail, and the report names the same
// position.
#[test]
fn the_work_instructions_allow_a_waiver_only_from_an_author_decision() {
    for (name, text) in work_instructions() {
        for needed in [
            "An author's decision in `input.decisions` can let one check fail.",
            "set its `waived_by` to the 1-based position of that decision in `input.decisions`",
            "name the same position in the entry of that check in `.synthesis-checks/report.md`",
            "Never set `waived_by` for any other reason.",
        ] {
            assert!(text.contains(needed), "{name} does not say `{needed}`");
        }
    }
}

// GRL-FR-XSFA, GRL-FR-KYYW: both work instructions name `check_correction`
// and say that it lets the turn change files, and that the folder is kept for
// a turn that carries it.
#[test]
fn the_work_instructions_act_on_a_check_correction() {
    for (name, text) in work_instructions() {
        for needed in [
            "`input.check_correction`",
            "You may change files to do it.",
            "It also keeps the folder for a turn that carries `input.correction` or `input.check_correction`",
        ] {
            assert!(text.contains(needed), "{name} does not say `{needed}`");
        }
    }
}

// GRL-FR-NWIV, GRL-FR-SQWB, GRL-FR-KYYW: both work instructions say when a
// check of an earlier turn counts, how it is marked, and that an edit after a
// check removes its entry. The project's own instructions decide which check a
// changed file needs.
#[test]
fn the_work_instructions_say_when_an_earlier_check_counts() {
    for (name, text) in work_instructions() {
        for needed in [
            "Where `input.earlier_checks` is present, the folder holds the record of an earlier turn.",
            "The check finished with exit status 0, or a decision in `input.decisions` lets it fail.",
            "or the project's own instructions do not require this check for the files that changed",
            "that `input.earlier_checks` gives for the check, and every file you edit in your turn",
            "the list is not complete and the entry does not count",
            "This holds also for a turn that carries `input.check_correction` and `input.earlier_checks`",
            "An entry with no name stands for every check that no other entry names.",
            "Run every other required check.",
            "set `carried` to `true` on it in `result.checks`",
            "Never set `carried` on a check that you ran in this turn.",
            "run that check again or remove its entry, also before you escalate",
        ] {
            assert!(text.contains(needed), "{name} does not say `{needed}`");
        }
    }
}

// GRL-FR-SMZQ: both review instructions take a carried check on unchanged files
// as a check that ran, and find one that a changed file needs.
#[test]
fn the_review_instructions_judge_a_carried_check_by_what_changed() {
    for (name, text) in review_instructions() {
        for needed in [
            "**A carried check is a check that an earlier turn of this run ran.**",
            "Where its `changed_paths` is empty, that check ran on the very files you judge",
            "never ask for it to run again",
            "where the project requires the check for one of them, that is a finding",
            "**An entry of an earlier turn that was not carried does not count.**",
            "judge the record as one that lacks that check",
            "- `input.reported_checks` — the checks the work turn reported.",
        ] {
            assert!(text.contains(needed), "{name} does not say `{needed}`");
        }
    }
}

// GRL-FR-XSFA: an answer correction keeps the work and changes no file, a
// check correction lets the turn change files, and the escalate correction
// changes no file. None names a value of the answer.
#[test]
fn each_correction_states_whether_the_turn_may_change_files() {
    let refusals = &driver::REFUSALS;
    for section in driver::corrections::correction_sections() {
        let text = driver::prompt_section(refusals, section).expect("an answer section");
        assert!(text.contains("change no file"), "{section}");
        assert!(!text.contains("You may change files"), "{section}");
    }
    for section in ["checks_not_passing", "checks_record_missing", "work_failed"] {
        let text = driver::prompt_section(refusals, section).expect("a check section");
        assert!(text.contains("You may change files."), "{section}");
        assert!(text.contains("`escalation_required`"), "{section}");
        assert!(!text.contains("change no file"), "{section}");
    }
    let escalate = driver::prompt_section(refusals, "checks_escalate").expect("the section");
    assert!(escalate.contains("Change no file."));
    assert!(escalate.contains("You may not report success, and you may not report failure."));
    assert!(escalate.contains("between one and eight `questions`"));
}

// GRL-FR-NTFD, GRL-FR-PNLQ, GRL-FR-HLNB: both review instructions judge a
// failed check that names a decision against that decision.
#[test]
fn the_review_instructions_judge_a_waiver_against_its_decision() {
    for (name, text) in review_instructions() {
        for needed in [
            "**A failed check that names an author decision is judged against that decision.**",
            "Where the author's answer in that decision lets that check fail, the failure is not a finding.",
            "Where the decision does not exist or does not let that check fail, the failure is a finding.",
            "or failed under an author decision that lets it fail",
        ] {
            assert!(text.contains(needed), "{name} does not say `{needed}`");
        }
    }
}

// GRL-FR-IPNO: `check_correction` travels with `work` and `merge_work` alone,
// and never beside `correction`.
#[test]
fn a_check_correction_is_valid_on_a_work_part_alone_and_never_beside_a_correction() {
    let mut run = GraduationRun::new_for_test("g1", "d1", "2026-11-08T09:00:00Z");
    run.input.prompt = "Add the empty state.".into();
    let base = driver::compose_input(&run, driver::PART_WORK, driver::PURPOSE_GENERATE);

    let mut work = base.clone();
    work.check_correction = Some("fix the checks".into());
    assert_eq!(work.validate(0), Ok(()));
    let mut merge = work.clone();
    merge.part = driver::PART_MERGE_WORK.into();
    merge.merge = Some(Default::default());
    assert_eq!(merge.validate(0), Ok(()), "a check correction on merge_work");

    let mut both = work.clone();
    both.correction = Some("send this instead".into());
    assert!(both.validate(0).is_err(), "a check correction beside a correction");

    for part in [driver::PART_REVIEW, driver::PART_SEMANTIC_MERGE] {
        let mut other = work.clone();
        other.part = part.into();
        assert!(other.validate(0).is_err(), "a check correction on {part}");
    }
    let mut merge_review = work.clone();
    merge_review.part = driver::PART_MERGE_REVIEW.into();
    merge_review.merge = Some(Default::default());
    assert!(merge_review.validate(0).is_err(), "a check correction on merge_review");

    // An answer correction alone stays valid on every part it serves.
    let mut answer = base;
    answer.correction = Some("send this instead".into());
    assert_eq!(answer.validate(0), Ok(()));
}

/// GRL-FR-IJTT: a success whose one check finished red.
fn red_turn() -> Turn {
    Turn::answering(Answer::RawResult(serde_json::json!({ "checks": [{
        "name": "tests",
        "command": "run the tests",
        "finished": true,
        "exit_status": 1,
    }] })))
    .with_session("s1")
}

/// The result contract each dispatch named, in dispatch order, by part.
fn contracts(
    dispatch: &ScriptedDispatch,
) -> Vec<(String, Option<crate::tools::agent_exec::protocol::ResultContract>)> {
    dispatch.seen().into_iter().map(|seen| (seen.part, seen.result_contract)).collect()
}

// GRL-FR-IJTT, EAC-FR-43: every work turn names the `work_result` contract, the
// check correction of the gate included.
#[test]
fn every_work_turn_names_the_work_result_contract() {
    use crate::tools::agent_exec::protocol::ResultContract;
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let dispatch = ScriptedDispatch::new(vec![red_turn(), Turn::work(), Turn::ready()]);
    let run = fx.drive(&run, dispatch.clone());
    assert_eq!(run.state, GraduationRunState::Completed, "{run:?}");
    assert_eq!(
        contracts(&dispatch),
        vec![
            ("work".to_string(), Some(ResultContract::WorkResult)),
            ("work".to_string(), Some(ResultContract::WorkResult)),
            ("review".to_string(), Some(ResultContract::ReviewVerdict)),
        ]
    );
}

// GRL-FR-IJTT, GRL-FR-XWNQ, EAC-FR-43: every `merge_work` turn of a merge run
// names the `work_result` contract, the check correction and the escalate
// correction of the gate included, and its `merge_review` turn the
// `review_verdict` contract.
#[test]
fn every_merge_work_turn_names_the_work_result_contract() {
    use crate::streams::StreamMergePublication;
    use crate::tools::agent_exec::protocol::ResultContract;
    let work = Some(ResultContract::WorkResult);
    let settled = || {
        red_turn()
            .writing("README.md", "settled readme\n")
            .writing("both-new.txt", "settled new\n")
            .writing("gone.txt", "kept\n")
    };
    let cases = [
        (
            "corrected to green",
            vec![settled(), Turn::work(), Turn::ready()],
            GraduationRunState::Completed,
            vec![
                ("merge_work".to_string(), work),
                ("merge_work".to_string(), work),
                ("merge_review".to_string(), Some(ResultContract::ReviewVerdict)),
            ],
        ),
        (
            "escalated",
            vec![
                settled(),
                red_turn(),
                Turn::answering(Answer::Escalate(vec!["May the tests fail?".into()])),
            ],
            GraduationRunState::AwaitingAuthor,
            vec![
                ("merge_work".to_string(), work),
                ("merge_work".to_string(), work),
                ("merge_work".to_string(), work),
            ],
        ),
    ];
    for (case, turns, state, expected) in cases {
        let fx = Fixture::new();
        fx.allow_execution();
        let stream = super::merge_handoff::conflicted_stream(&fx);
        let (run_id, _) =
            super::merge_handoff::handed_off(&fx, &stream, StreamMergePublication::Uncommitted);
        let dispatch = ScriptedDispatch::new(turns);
        let run = fx.drive(&fx.reload(&run_id), dispatch.clone());
        assert_eq!(run.state, state, "{case}: {run:?}");
        assert_eq!(contracts(&dispatch), expected, "{case}");
    }
}

// GRL-FR-SBWE: both work instructions say that the environment holds what the
// work needs, and that a build or check that a fault of the environment stops
// goes to the author with the check, its error and what is missing.
#[test]
fn the_work_instructions_send_a_fault_of_the_environment_to_the_author() {
    for (name, text) in work_instructions() {
        for needed in [
            "## Your environment is complete",
            "holds every tool, library and service that this work needs",
            "is missing, broken or of the wrong version, stop and answer `escalation_required`",
            "Name the check, the error that its log reports, and what is missing.",
            "Only the author can correct the environment.",
        ] {
            assert!(text.contains(needed), "{name} does not say `{needed}`");
        }
    }
}

// GRL-FR-JRHK: both work instructions forbid a change to the environment that
// gets past such a fault: no install, download, unpack or compile outside the
// project's dependency manager, no flag or variable the project does not
// define, and no edit of the build configuration for that purpose.
#[test]
fn the_work_instructions_forbid_a_workaround_of_the_environment() {
    for (name, text) in work_instructions() {
        for needed in [
            "**Never change your environment to get past such a fault.**",
            "Do not install, download, unpack or compile a tool, a library or a package outside the project's own dependency manager.",
            "Do not set a compiler, linker or loader flag or variable that the project does not define",
            "Do not edit the project's build configuration for that purpose.",
        ] {
            assert!(text.contains(needed), "{name} does not say `{needed}`");
        }
    }
}

// GRL-FR-DTIX: both work instructions say that each turn uses the environment
// as it is, ignores an earlier workaround that it remembers, and runs the
// failed check again first after an answer about the environment.
#[test]
fn the_work_instructions_carry_no_earlier_workaround_over() {
    for (name, text) in work_instructions() {
        for needed in [
            "**Each turn uses the environment as it is now.**",
            "Do not use a change to the environment that an earlier turn or session made",
            "ignore such a step in your earlier conversation, also where you remember it",
            "first run the failed check again as the project defines it",
        ] {
            assert!(text.contains(needed), "{name} does not say `{needed}`");
        }
    }
}

// GRL-FR-OAXY: both review instructions say that a check run on an environment
// change that the project does not define is not in the record.
#[test]
fn the_review_instructions_count_a_check_on_a_changed_environment_as_not_run() {
    for (name, text) in review_instructions() {
        for needed in [
            "**A check run on a changed environment is a check that did not run.**",
            "a change to the environment that the project does not define",
            "such as an added compiler or linker flag, an added library path or a library from outside the image",
            "the record does not hold that check",
        ] {
            assert!(text.contains(needed), "{name} does not say `{needed}`");
        }
    }
}

// GRL-FR-BKOX: the check correction forbids a change to the environment, and
// sends a check that cannot pass in the environment as it is to the author.
#[test]
fn the_check_correction_forbids_a_workaround_of_the_environment() {
    let text =
        driver::prompt_section(&driver::REFUSALS, "checks_not_passing").expect("the section");
    assert!(text.contains("Never change your environment to make a check pass"));
    assert!(text.contains(
        "install, download or compile no tool or library outside the project's own dependency manager"
    ));
    assert!(text.contains("set no flag or variable that the project does not define"));
    assert!(text.contains(
        "Where you cannot make every required check pass in your environment as it is, answer `escalation_required`"
    ));
}

// GRL-FR-DWRG, GRL-FR-ZTQI: only a work part carries `earlier_checks`, and only
// a review part carries `reported_checks`.
#[test]
fn each_part_carries_its_own_side_of_the_check_record() {
    let mut run = GraduationRun::new_for_test("run-1", "", "2026-12-21T00:00:00Z");
    run.input.prompt = "Do it.".to_string();
    let compose = |part| driver::task_input::compose_input(&run, part, "generate");
    for (part, takes_earlier) in [("work", true), ("review", false)] {
        let mut earlier = compose(part);
        assert!(earlier.earlier_checks.is_empty() && earlier.reported_checks.is_none());
        earlier.earlier_checks = vec![Default::default()];
        assert_eq!(earlier.validate(0).is_ok(), takes_earlier, "{part}");
        let mut reported = compose(part);
        reported.reported_checks = Some(Default::default());
        assert_eq!(reported.validate(0).is_ok(), !takes_earlier, "{part}");
    }
}

// GXD-FR-KUHG: a checkpoint written before the check trees existed reads as one
// with no record to keep, and the three fields are read back as written.
#[test]
fn the_checkpoint_keeps_the_check_trees_and_the_reported_checks() {
    let mut run = GraduationRun::new_for_test("run-1", "", "2026-12-21T00:00:00Z");
    let old = toml::to_string(&run).unwrap();
    for field in ["checkTrees", "keptReport", "reportedChecks"] {
        assert!(!old.contains(field), "{field}");
    }
    assert_eq!(toml::from_str::<GraduationRun>(&old).unwrap().checkpoint, run.checkpoint);
    run.checkpoint.check_trees = Some(crate::graduation::CheckTrees {
        unnamed: Some("0123".to_string()),
        // The name is the agent's own text.
        named: [("cargo test --all \"x.y\"".to_string(), "4567".to_string())].into(),
    });
    run.checkpoint.kept_report = Some("sha256:89".to_string());
    run.checkpoint.reported_checks = Some(crate::graduation::CheckNames {
        ran: vec!["lint".to_string()],
        carried: vec!["tests".to_string()],
    });
    let read: GraduationRun = toml::from_str(&toml::to_string(&run).unwrap()).unwrap();
    assert_eq!(read.checkpoint, run.checkpoint);
}
