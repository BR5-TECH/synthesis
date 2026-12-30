//! What a turn of a merge run is told and bounded by: the task input, the
//! instruction, the turn kind and the pass window (`GRL-graduation-loop.md`
//! GRL-FR-TXEB, GRL-FR-GADT, GRL-FR-SLQF, GRL-FR-MRVK, GRL-FR-CZBT,
//! `GXD-graduation-execution.md` GXD-FR-XQJR, GXD-FR-MKTZ, GXD-FR-BQLN,
//! GXD-FR-PWYD).

use super::*;
use crate::streams::StreamMergeConflict;

/// A merge run record, on the production shape, with no store behind it.
pub(super) fn bare_merge_run() -> GraduationRun {
    let prompt = "Reconcile the merge of the work stream \"feature\" into the branch main.";
    GraduationRun {
        id: "gmerge1".into(),
        stream_id: "w1".into(),
        stream_name: "feature".into(),
        direct_target: None,
        target_hold: None,
        project_key: "p".into(),
        state: GraduationRunState::Queued,
        standing_work: StandingWork::Keep,
        target_branch: None,
        pull_request: None,
        pr_note: None,
        assist: None,
        standing_work_message: None,
        standing_work_outcome: None,
        input: CapturedGraduationInput {
            task_id: String::new(),
            task_name: String::new(),
            prompt: prompt.into(),
            prompt_checksum: crate::fs::sha256_bytes(prompt.as_bytes()),
            captured_at: "t0".into(),
        },
        base_commit: None,
        commits: Vec::new(),
        auto_start: true,
        dispatched: false,
        archived: false,
        archived_at: None,
        work_turns: 0,
        review_turns: 0,
        turn_time_used_ms: 0,
        rest: None,
        logs: crate::graduation::logs::GraduationLogIndexes::default(),
        checkpoint: GraduationCheckpoint::default(),
        observability: GraduationObservability::default(),
        escalation: None,
        remote: None,
        executor: None,
        steering: Vec::new(),
        live_turn: None,
        work_backend: None,
        pending_permissions: Vec::new(),
        agent_notes: Vec::new(),
        branch_updates: Vec::new(),
        follow_ups: Vec::new(),
        blocker: None,
        interruption: None,
        restarted_from_run_id: None,
        sent_back_from_run_id: None,
        failure: None,
        merge: Some(GraduationMergeData {
            name: "Merge feature".into(),
            stream_branch: "synthesis-work/stream/feature".into(),
            base_branch: "main".into(),
            base_tip: "a".repeat(40),
            stream_tip: "b".repeat(40),
            merge_base: "c".repeat(40),
            snapshot_commit: "d".repeat(40),
            changed_paths: vec!["README.md".into(), "src/call.rs".into(), "src/queue.rs".into()],
            unresolved_paths: vec!["src/queue.rs".into()],
            conflicts: vec![StreamMergeConflict {
                path: "src/queue.rs".into(),
                base_change: "updated".into(),
                stream_change: "deleted".into(),
            }],
            restarts: Vec::new(),
            carried_commit: None,
            result: None,
            pull: None,
            openspec_gate: false,
        }),
        pr_summary: None,
        drift: None,
        openspec: None,
        run_summary: None,
        behaviors: Vec::new(),
        pushed_head: None,
        landings: Vec::new(),
        reverts: Vec::new(),
        proof: ProofRecord::default(),
        stage_overrides: None,
        created_at: "t0".into(),
        updated_at: "t0".into(),
    }
}

/// The same record without `merge` data: an ordinary task run.
pub(super) fn bare_task_run() -> GraduationRun {
    let mut run = bare_merge_run();
    run.merge = None;
    run.input.task_id = "d1".into();
    run.input.task_name = "a task".into();
    run
}

// GRL-FR-TXEB, GXD-FR-MKTZ: a work turn of a merge run is `merge_work` and
// carries the merge context of the run's data, with no `reconciled_paths`.
#[test]
fn a_merge_work_input_carries_the_merge_context() {
    let run = bare_merge_run();

    let input = driver::compose_input(&run, driver::PART_WORK, driver::PURPOSE_GENERATE);

    assert_eq!(input.part, "merge_work");
    assert_eq!(input.graduation_input_version, 1);
    assert_eq!(input.task_name, "", "a merge run has no task name");
    assert_eq!(input.prompt, run.input.prompt);
    input.validate(2).expect("the input is valid");
    let merge = input.merge.as_ref().expect("the merge context");
    let data = run.merge.as_ref().unwrap();
    assert_eq!(merge.stream_branch, data.stream_branch);
    assert_eq!(merge.base_branch, data.base_branch);
    assert_eq!(merge.base_tip, data.base_tip);
    assert_eq!(merge.stream_tip, data.stream_tip);
    assert_eq!(merge.merge_base, data.merge_base);
    assert_eq!(merge.snapshot_commit, data.snapshot_commit);
    assert_eq!(merge.changed_paths, data.changed_paths);
    assert_eq!(merge.unresolved_paths, data.unresolved_paths);
    assert_eq!(merge.conflicts.len(), 1);
    assert_eq!(merge.conflicts[0].path, "src/queue.rs");
    assert_eq!(merge.conflicts[0].base_change, "updated");
    assert_eq!(merge.conflicts[0].stream_change, "deleted");
    assert!(merge.reconciled_paths.is_none(), "only a review is told what was reconciled");
}

// GRL-FR-TDYL, GRL-FR-TXEB: each conflict has the ID of its position, the same
// in both turn kinds and in a later pass.
#[test]
fn each_conflict_has_the_id_of_its_position() {
    let mut run = bare_merge_run();
    let data = run.merge.as_mut().unwrap();
    let mut second = data.conflicts[0].clone();
    second.path = "src/zone.rs".into();
    data.conflicts.push(second);
    for pass in [1, 2] {
        run.checkpoint.pass = pass;
        for part in [driver::PART_WORK, driver::PART_REVIEW] {
            let input = driver::compose_input(&run, part, driver::PURPOSE_GENERATE);
            let held: Vec<(String, String)> =
                input.merge.unwrap().conflicts.into_iter().map(|c| (c.id, c.path)).collect();
            let expected = [("C1", "src/queue.rs"), ("C2", "src/zone.rs")]
                .map(|(id, path)| (id.to_string(), path.to_string()));
            assert_eq!(held, expected, "{part} of pass {pass}");
        }
    }
}

// GRL-FR-TXEB: a review turn of a merge run is `merge_review` and its context
// also holds `reconciled_paths`: the paths the work changed beyond the
// unresolved ones.
#[test]
fn a_merge_review_input_names_the_paths_reconciled_beyond_the_unresolved_ones() {
    let mut run = bare_merge_run();
    run.checkpoint.changed_paths =
        vec!["src/call.rs".into(), "src/queue.rs".into(), "tests/q.rs".into()];

    let input = driver::compose_input(&run, driver::PART_REVIEW, driver::PURPOSE_GENERATE);

    assert_eq!(input.part, "merge_review");
    input.validate(2).expect("the input is valid");
    assert_eq!(
        input.merge.as_ref().unwrap().reconciled_paths,
        Some(vec!["src/call.rs".to_string(), "tests/q.rs".to_string()])
    );
    // The reconciled set is empty where the work changed only unresolved paths.
    run.checkpoint.changed_paths = vec!["src/queue.rs".into()];
    let input = driver::compose_input(&run, driver::PART_REVIEW, driver::PURPOSE_GENERATE);
    assert_eq!(input.merge.unwrap().reconciled_paths, Some(Vec::new()));
}

// GRL-FR-TXEB: the context is snake_case on the wire, `reconciled_paths` is on a
// review alone, and an ordinary run's input carries no `merge` key at all.
#[test]
fn the_merge_context_is_snake_case_and_absent_from_an_ordinary_input() {
    let run = bare_merge_run();
    let work = driver::compose_input(&run, driver::PART_WORK, driver::PURPOSE_GENERATE).to_map();
    let review =
        driver::compose_input(&run, driver::PART_REVIEW, driver::PURPOSE_GENERATE).to_map();

    let context = work["merge"].as_object().expect("an object");
    for key in [
        "stream_branch",
        "base_branch",
        "base_tip",
        "stream_tip",
        "merge_base",
        "snapshot_commit",
        "changed_paths",
        "unresolved_paths",
        "conflicts",
    ] {
        assert!(context.contains_key(key), "{key} is in {context:?}");
    }
    assert!(!context.contains_key("reconciled_paths"));
    assert!(context["conflicts"][0].get("base_change").is_some());
    assert!(context["conflicts"][0].get("stream_change").is_some());
    assert!(review["merge"].as_object().unwrap().contains_key("reconciled_paths"));

    let task = bare_task_run();
    for part in [driver::PART_WORK, driver::PART_REVIEW] {
        let map = driver::compose_input(&task, part, driver::PURPOSE_GENERATE).to_map();
        assert!(!map.contains_key("merge"), "{part}");
        assert_eq!(map["part"], part);
    }
}

// GRL-FR-TXEB: the merge parts are valid with a context alone, and the context
// is valid with a merge part alone.
#[test]
fn the_merge_parts_are_valid_only_with_a_context() {
    let run = bare_merge_run();
    let valid = driver::compose_input(&run, driver::PART_WORK, driver::PURPOSE_GENERATE);

    let mut without_context = valid.clone();
    without_context.merge = None;
    assert!(without_context.validate(2).is_err(), "merge_work without a context");

    let mut ordinary_part = valid.clone();
    ordinary_part.part = driver::PART_WORK.to_string();
    assert!(ordinary_part.validate(2).is_err(), "a context beside the work part");

    let mut review_part = valid.clone();
    review_part.part = driver::PART_MERGE_REVIEW.to_string();
    review_part.validate(2).expect("merge_review with a context");

    let mut unknown = valid;
    unknown.part = "merge".to_string();
    assert!(unknown.validate(2).is_err());

    // An ordinary part with no context stays valid.
    driver::compose_input(&bare_task_run(), driver::PART_WORK, driver::PURPOSE_GENERATE)
        .validate(2)
        .expect("an ordinary input");
}

// GRL-FR-GADT, GRL-FR-SLQF, GRL-FR-MRVK: a merge run never compiles work.md,
// review.md or rebase.md, and its two instructions are distinct; an ordinary
// run never gets a merge instruction.
#[test]
fn a_merge_run_carries_its_own_two_instructions() {
    let merge = bare_merge_run();
    let task = bare_task_run();

    for part in [driver::PART_WORK, driver::PART_MERGE_WORK] {
        assert_eq!(driver::instruction_for_run(&merge, part), driver::MERGE_WORK_PROMPT.as_str());
    }
    for part in [driver::PART_REVIEW, driver::PART_MERGE_REVIEW] {
        assert_eq!(driver::instruction_for_run(&merge, part), driver::MERGE_REVIEW_PROMPT.as_str());
    }
    assert_ne!(driver::MERGE_WORK_PROMPT.as_str(), driver::MERGE_REVIEW_PROMPT.as_str());
    for part in [
        driver::PART_WORK,
        driver::PART_REVIEW,
        driver::PART_MERGE_WORK,
        driver::PART_MERGE_REVIEW,
        driver::PART_SEMANTIC_MERGE,
    ] {
        let text = driver::instruction_for_run(&merge, part);
        assert_ne!(text, driver::WORK_PROMPT.as_str(), "{part}");
        assert_ne!(text, driver::REVIEW_PROMPT.as_str(), "{part}");
        assert_ne!(text, driver::REBASE_PROMPT.as_str(), "{part}");
    }

    assert_eq!(driver::instruction_for_run(&task, driver::PART_WORK), driver::WORK_PROMPT.as_str());
    assert_eq!(
        driver::instruction_for_run(&task, driver::PART_REVIEW),
        driver::REVIEW_PROMPT.as_str()
    );
    assert_eq!(
        driver::instruction_for_run(&task, driver::PART_SEMANTIC_MERGE),
        driver::REBASE_PROMPT.as_str()
    );
}

// GXD-FR-XQJR, GXD-FR-MKTZ, GRL-FR-MWPQ: a merge run dispatches `merge_work` and
// `merge_review` turns and no other kind; an ordinary run is unchanged.
#[test]
fn a_merge_run_dispatches_the_two_merge_turn_kinds() {
    let merge = bare_merge_run();
    let task = bare_task_run();

    assert_eq!(driver::turn_kind_for_run(&merge, driver::PART_WORK), TurnKind::MergeWork);
    assert_eq!(driver::turn_kind_for_run(&merge, driver::PART_MERGE_WORK), TurnKind::MergeWork);
    assert_eq!(driver::turn_kind_for_run(&merge, driver::PART_REVIEW), TurnKind::MergeReview);
    assert_eq!(driver::turn_kind_for_run(&merge, driver::PART_MERGE_REVIEW), TurnKind::MergeReview);

    assert_eq!(driver::turn_kind_for_run(&task, driver::PART_WORK), TurnKind::Work);
    assert_eq!(driver::turn_kind_for_run(&task, driver::PART_REVIEW), TurnKind::Review);
    assert_eq!(
        driver::turn_kind_for_run(&task, driver::PART_SEMANTIC_MERGE),
        TurnKind::SemanticRebase
    );
}

// GRL-FR-CZBT, GXD-FR-BQLN, GXD-FR-PWYD, GRL-FR-REPL: a merge run's window is two
// passes whatever the project's budget, and a Continue after exhaustion moves
// the floor so that the window again holds two passes.
#[test]
fn a_merge_runs_window_is_two_passes_whatever_the_projects_budget() {
    let mut run = bare_merge_run();
    assert_eq!(crate::graduation::MERGE_PASS_BUDGET, 2);

    for budget in [1u32, 2, 5, 40] {
        let settings =
            driver::LoopSettings { pass_budget: budget, ..driver::LoopSettings::default() };
        assert_eq!(settings.pass_limit_for(&run), 2, "budget {budget}, first window");
        assert_eq!(settings.pass_limit_from(&run, 3), 4, "budget {budget}, after a floor move");
        assert_eq!(settings.pass_limit_from(&run, 5), 6, "budget {budget}, after two moves");
    }

    run.checkpoint.pass_floor = 3;
    let settings = driver::LoopSettings::default();
    assert_eq!(settings.pass_limit_for(&run), 4, "the window follows the run's floor");

    // The budget the project sets still governs a run that is not a merge run.
    let task = bare_task_run();
    let wide = driver::LoopSettings { pass_budget: 5, ..driver::LoopSettings::default() };
    assert_eq!(wide.pass_limit_for(&task), 5);
    assert_eq!(wide.pass_limit_from(&task, 3), 7);
}

// GRL-FR-KWNP, GRB-FR-VTLQ: the turns of a merge run read the two time limits
// alone: a settings value for the pass budget changes nothing of a merge run's
// window, while both time limits stay the project's own.
#[test]
fn a_merge_run_still_reads_the_time_limits() {
    let settings = driver::LoopSettings {
        stage_time_limit_ms: 3_600_000,
        total_time_limit_ms: 5_400_000,
        pass_budget: 9,
        question_wait_ms: 0,
    };
    let merge = bare_merge_run();
    assert_eq!(settings.turn_bound(merge.turn_time_used_ms).limit_ms, 3_600_000);
    assert_eq!(settings.turn_bound(3_600_000).limit_ms, 1_800_000);
    assert_eq!(settings.pass_limit_for(&merge), 2);
}
