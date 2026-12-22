//! A merge run whose branch moved: what its record, its merge worktree and its
//! next turn hold after the merge restarted, and what a restart that cannot be
//! made leaves (`GRD-graduation.md` GRD-FR-XHSE, GRD-FR-KCZW, GRD-FR-BHHZ,
//! GRD-FR-PZPW, GRD-FR-VVFL, GRD-FR-HYUN, GRD-FR-SQXC, GRD-FR-LXXH).

use super::merge_handoff::*;
use super::*;
use crate::streams::{MergeRestarted, StreamMergePublication};

pub(super) fn as_commit() -> StreamMergePublication {
    StreamMergePublication::Commit { message: "Land feature".into() }
}

pub(super) fn settling() -> Turn {
    Turn::work()
        .writing("README.md", "settled readme\n")
        .writing("both-new.txt", "settled new\n")
        .writing("gone.txt", "kept\n")
}

pub(super) fn merge_run(fx: &Fixture) -> (crate::streams::WorkStream, GraduationRun) {
    fx.allow_execution();
    let stream = conflicted_stream(fx);
    let (run_id, _) = handed_off(fx, &stream, as_commit());
    (stream, fx.reload(&run_id))
}

/// A run at rest on its questions, with all three conflicts settled.
pub(super) fn resting_with_work(fx: &Fixture) -> (crate::streams::WorkStream, GraduationRun) {
    let (stream, run) = merge_run(fx);
    let mut asking = Turn::answering(Answer::Escalate(vec!["Which limit stands?".to_string()]));
    for (path, text) in [
        ("README.md", "settled readme\n"),
        ("both-new.txt", "settled new\n"),
        ("gone.txt", "kept\n"),
    ] {
        asking = asking.writing(path, text);
    }
    let paused = fx.drive(&run, ScriptedDispatch::new(vec![asking]));
    assert_eq!(paused.state, GraduationRunState::AwaitingAuthor);
    (stream, paused)
}

pub(super) fn answered(fx: &Fixture, run: &GraduationRun) -> GraduationRun {
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    crate::graduation::answer_graduation_escalation(
        fx.app.clone(),
        run.id.clone(),
        vec![GraduationEscalationAnswer {
            position: 1,
            answer: "The first one.".to_string(),
            summary: "The first one".to_string(),
            note: None,
        }],
        Default::default(),
    )
    .expect("the answers are accepted");
    fx.app.state::<GraduationState>().set_loop_enabled(true);
    fx.reload(&run.id)
}

pub(super) fn restarts(run: &GraduationRun) -> &[MergeRestart] {
    &run.merge.as_ref().expect("merge data").restarts
}

pub(super) fn base_file(fx: &Fixture, path: &str) -> String {
    std::fs::read_to_string(fx.root().join(path)).unwrap_or_default()
}

/// The parents of the base branch's head.
pub(super) fn head_parents(fx: &Fixture) -> Vec<String> {
    let repo = fx.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    head.parent_ids().map(|id| id.to_string()).collect()
}

// GRD-FR-XHSE, GRB-FR-VNKX, GXD-FR-BJYT, GRD-FR-KCZW, GRD-FR-SQXC, GRL-FR-TUOJ,
// GRL-FR-TXEB: an answer given after a tip moved is accepted. The dispatch
// restarts the merge, and the work turn that takes the answer stands on the new
// snapshot with the earlier work and the new commit in it, and is told what
// moved.
#[test]
fn an_answer_over_a_moved_tip_restarts_the_merge_and_reaches_the_work_turn() {
    let fx = Fixture::new();
    let (stream, paused) = resting_with_work(&fx);
    let old = paused.merge.clone().unwrap();
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");
    let moved_to = tip(&fx.repo(), &stream.base_branch).to_string();
    let before = live(&fx, &stream);

    let queued = answered(&fx, &paused);
    assert_eq!(live(&fx, &stream), before, "the answer itself writes nothing");
    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    let done = fx.drive(&queued, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let work = &dispatch.of_part("merge_work")[0];
    assert_eq!(work.purpose, "escalation_answer");
    assert_eq!(work.list_len("escalation_answers"), 1);
    let data = done.merge.as_ref().unwrap();
    assert_ne!(data.snapshot_commit, old.snapshot_commit);
    assert_eq!(done.base_commit.as_deref(), Some(data.snapshot_commit.as_str()));
    assert_eq!(work.head.as_deref(), Some(data.snapshot_commit.as_str()));
    assert_eq!(work.tree.get("README.md").map(String::as_str), Some("settled readme\n"));
    assert_eq!(work.tree.get("later.txt").map(String::as_str), Some("later\n"));
    assert_eq!(work.diff_paths, vec!["README.md", "both-new.txt", "gone.txt"], "the work alone");

    let restart = &restarts(&done)[0];
    assert_eq!(restarts(&done).len(), 1);
    assert_eq!((restart.pass, restart.redo_paths.len()), (1, 0));
    assert_eq!(restart.previous_base_tip, old.base_tip);
    assert_eq!(restart.base_tip, moved_to);
    assert_eq!(restart.previous_stream_tip, restart.stream_tip);
    assert_eq!(
        work.input["merge"]["restart"],
        serde_json::json!({
            "previous_base_tip": old.base_tip,
            "previous_stream_tip": old.stream_tip,
            "redo_paths": [],
        })
    );
    assert!(data.carried_commit.is_none(), "the worktree holds the carried tree");

    // The merge landed on the new tip and reverts nothing of it.
    assert_eq!(head_parents(&fx), vec![moved_to, old.stream_tip]);
    assert_eq!(base_file(&fx, "later.txt"), "later\n");
    assert_eq!(base_file(&fx, "README.md"), "settled readme\n");
}

// GRD-FR-CYIB, GRD-FR-VVFL, GRL-FR-CZBT, GRD-FR-BHHZ, GRD-FR-HYUN: Continue from a
// spent budget is accepted over a moved tip. The run keeps its open finding, has
// a window of two passes, and its work turn stands on the new conflict of the
// path whose work was lost.
#[test]
fn continue_over_a_moved_tip_keeps_the_findings_and_names_the_path_to_do_again() {
    let fx = Fixture::new();
    let (_, run) = merge_run(&fx);
    let spent = fx.drive(
        &run,
        ScriptedDispatch::new(vec![
            settling(),
            Turn::revise(ReviewSeverity::Major, "First."),
            settling(),
            Turn::revise(ReviewSeverity::Major, "Second."),
        ]),
    );
    assert_eq!(spent.state, GraduationRunState::AwaitingAuthor);
    commit_file(&fx.repo(), "README.md", "base side, again\n", "the base moves");

    let continued = fx.continue_run(&spent);
    let dispatch = ScriptedDispatch::new(vec![settling(), Turn::ready()]);
    let done = fx.drive(&continued, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let work = &dispatch.of_part("merge_work")[0];
    assert_eq!((work.pass, work.purpose.as_str()), (3, "revise"));
    assert!(work.instruction_field("loop_instruction").unwrap().contains("Second."));
    assert_eq!(work.input["merge"]["restart"]["redo_paths"], serde_json::json!(["README.md"]));
    let readme = work.tree.get("README.md").expect("README.md");
    assert!(readme.contains("base side, again\n") && readme.contains("<<<<<<< "), "{readme}");
    assert_eq!(work.tree.get("both-new.txt").map(String::as_str), Some("settled new\n"));
    assert_eq!((done.checkpoint.pass_floor, done.checkpoint.pass_limit), (3, 4));
}

// GRD-FR-VVFL, GOB-FR-BTXN, GRD-FR-SQXC: a tip that moves while a `ready` review
// runs restarts the merge at the apply. The verdict stands on its pass, the next
// pass starts with a work turn, and the stage history says why it went back.
#[test]
fn a_tip_that_moves_before_the_apply_starts_the_next_pass() {
    let fx = Fixture::new();
    let (_, run) = merge_run(&fx);
    let root = fx.root();
    let moving = Turn::ready().doing(move || {
        let repo = git2::Repository::open(&root).unwrap();
        commit_file(&repo, "later.txt", "later\n", "the base moves");
    });
    let dispatch = ScriptedDispatch::new(vec![settling(), moving, Turn::work(), Turn::ready()]);

    let done = fx.drive(&run, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let turns: Vec<(String, u32)> =
        dispatch.seen().iter().map(|seen| (seen.part.clone(), seen.pass)).collect();
    let expected = [("merge_work", 1), ("merge_review", 1), ("merge_work", 2), ("merge_review", 2)];
    assert_eq!(turns, expected.map(|(part, pass)| (part.to_string(), pass)));
    assert_eq!(restarts(&done)[0].pass, 2);
    assert!(done.observability.stage_history.iter().any(|entry| {
        entry.reason == observability::StageReason::MergeRestarted
            && entry.from == GraduationVisualStage::Review
            && entry.to == GraduationVisualStage::Working
    }));
    assert_eq!(base_file(&fx, "later.txt"), "later\n");
}

// GRD-FR-VVFL: a tip that moves during a work turn is found before the review.
// No review judged the pass, so the pass goes on with another work turn.
#[test]
fn a_tip_that_moves_during_a_work_turn_repeats_the_work_turn_of_the_pass() {
    let fx = Fixture::new();
    let (_, run) = merge_run(&fx);
    let root = fx.root();
    let moving = settling().doing(move || {
        let repo = git2::Repository::open(&root).unwrap();
        commit_file(&repo, "later.txt", "later\n", "the base moves");
    });
    let dispatch = ScriptedDispatch::new(vec![moving, Turn::work(), Turn::ready()]);

    let done = fx.drive(&run, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let turns: Vec<(String, u32)> =
        dispatch.seen().iter().map(|seen| (seen.part.clone(), seen.pass)).collect();
    let expected = [("merge_work", 1), ("merge_work", 1), ("merge_review", 1)];
    assert_eq!(turns, expected.map(|(part, pass)| (part.to_string(), pass)));
    assert_eq!(done.observability.passes.len(), 1, "one pass record");
    assert_eq!(base_file(&fx, "README.md"), "settled readme\n");
}

// GRD-FR-HYUN, GXD-FR-XPUR: a review that asked and got its answer does not go on
// after a restart. A work turn follows, which has the answer in the decision
// ledger and not as an answer to a question of its own.
#[test]
fn the_answer_of_a_review_reaches_the_work_turn_through_the_ledger() {
    let fx = Fixture::new();
    let (_, run) = merge_run(&fx);
    let asking = Turn::answering(Answer::Escalate(vec!["Is this intended?".to_string()]));
    let paused = fx.drive(&run, ScriptedDispatch::new(vec![settling(), asking]));
    assert_eq!(paused.state, GraduationRunState::AwaitingAuthor);
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");

    let queued = answered(&fx, &paused);
    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    let done = fx.drive(&queued, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let first = &dispatch.seen()[0];
    assert_eq!(first.part, "merge_work");
    assert_eq!(first.resume_session, None);
    assert_eq!(first.list_len("escalation_answers"), 0);
    assert_eq!(first.list_len("decisions"), 1);
}

// GRD-FR-HYUN: a restart closes an open check gate and drops a saved answer
// correction, because each one is about a tree that is gone.
#[test]
fn a_restart_drops_what_is_about_the_old_tree() {
    let fx = Fixture::new();
    let (_, paused) = resting_with_work(&fx);
    let mut queued = answered(&fx, &paused);
    queued.checkpoint.check_gate = Some(GraduationCheckGate {
        cause: GraduationCheckCause::ChecksRed,
        step: GraduationCheckGateStep::Escalate,
        resume: None,
    });
    queued.checkpoint.answer_correction = Some(GraduationAnswerCorrection {
        part: driver::PART_WORK.to_string(),
        reason: "escalation_shape".to_string(),
        resume: GraduationResumeRef {
            session_id: Some("refused-session".to_string()),
            ..Default::default()
        },
        ..Default::default()
    });
    crate::graduation::save_run(&fx.app, &mut queued).unwrap();
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");

    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    let done = fx.drive(&queued, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let work = &dispatch.of_part("merge_work")[0];
    assert!(work.input.get("correction").is_none(), "{:?}", work.input.get("correction"));
    assert!(work.input.get("check_correction").is_none());
    assert_eq!(work.resume_session, None, "the session of the refused answer is not resumed");
}

// GRD-FR-SQXC: two restarts with no review between them leave both redo paths to
// the next work turn, and each restart has an entry of its own.
#[test]
fn the_redo_paths_of_a_restart_stay_until_a_review_judged_them() {
    let fx = Fixture::new();
    let (stream, paused) = resting_with_work(&fx);
    commit_file(&fx.repo(), "README.md", "base side, again\n", "the base moves");
    let queued = answered(&fx, &paused);
    let stream_root = stream.worktree();
    let asking = Turn::answering(Answer::Escalate(vec!["And now?".to_string()])).doing(move || {
        let repo = git2::Repository::open(&stream_root).unwrap();
        commit_file(&repo, "both-new.txt", "stream new, again\n", "the stream moves");
    });
    let paused = fx.drive(&queued, ScriptedDispatch::new(vec![asking]));
    assert_eq!(paused.state, GraduationRunState::AwaitingAuthor, "{paused:?}");
    assert_eq!(restarts(&paused)[0].redo_paths, vec!["README.md"]);

    let queued = answered(&fx, &paused);
    let dispatch = ScriptedDispatch::new(vec![settling(), Turn::ready()]);
    let done = fx.drive(&queued, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    assert_eq!(restarts(&done).len(), 2);
    assert_eq!(restarts(&done)[1].redo_paths, vec!["README.md", "both-new.txt"]);
}

// GRD-FR-PZPW, GTE-FR-UGRN: a stop between the write of the record and the write of
// the worktree leaves a worktree of the old snapshot. The next dispatch writes
// the carried tree first, so the merge reverts no commit of the base branch.
#[test]
fn a_restart_that_a_stop_cut_in_two_is_finished_and_reverts_nothing() {
    let fx = Fixture::new();
    let (stream, paused) = resting_with_work(&fx);
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");
    std::fs::remove_file(fx.root().join("base-only.txt")).unwrap();
    commit_file(&fx.repo(), "later-too.txt", "more\n", "the base deletes a file");
    let mut cut = answered(&fx, &paused);
    let data = cut.merge.clone().unwrap();
    let worktree = crate::graduation::store_base(&fx.app).unwrap().merge_worktree(&cut.id);
    let settled = crate::graduation::run_tree(&worktree, &data.snapshot_commit).unwrap().unwrap();
    let carried =
        match crate::streams::restart_merge(&fx.app, &cut.id, &data, settled.tree).unwrap() {
            MergeRestarted::Carried(carried) => *carried,
            other => panic!("{other:?}"),
        };
    let merge = cut.merge.as_mut().unwrap();
    merge.base_tip = carried.base_tip.clone();
    merge.snapshot_commit = carried.snapshot_commit.clone();
    merge.carried_commit = Some(carried.carried_commit.clone());
    cut.base_commit = Some(carried.snapshot_commit.clone());
    crate::graduation::save_run(&fx.app, &mut cut).unwrap();
    assert!(!worktree.join("later.txt").exists(), "the worktree holds the old merge");

    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    let done = fx.drive(&cut, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let work = &dispatch.of_part("merge_work")[0];
    assert_eq!(work.diff_paths, vec!["README.md", "both-new.txt", "gone.txt"], "the work alone");
    assert_eq!(base_file(&fx, "later.txt"), "later\n");
    assert_eq!(base_file(&fx, "later-too.txt"), "more\n");
    assert!(!fx.root().join("base-only.txt").exists(), "the deletion of the base stands");
    assert_eq!(base_file(&fx, "README.md"), "settled readme\n");
    assert_eq!(head_parents(&fx)[1], tip(&fx.repo(), &stream.branch).to_string());
}

// GRD-FR-PZPW, GRL-FR-KYYW: files that the repository ignores stay in the merge
// worktree, and with them the check record, which the next turn can still use.
// An untracked file of the run is work, and it stays too.
#[test]
fn a_restart_keeps_ignored_files_and_the_check_record() {
    let fx = Fixture::new();
    commit_file(&fx.repo(), ".gitignore", "build/\n", "ignore the build");
    let (_, run) = merge_run(&fx);
    let mut first = settling().writing("helper.txt", "the run's own\n");
    first = first.writing("build/out.txt", "built\n");
    first = first.writing(".synthesis-checks/report.md", "tests: passed\n");
    let root = fx.root();
    let first = first.doing(move || {
        let repo = git2::Repository::open(&root).unwrap();
        commit_file(&repo, "later.txt", "later\n", "the base moves");
    });
    let dispatch = ScriptedDispatch::new(vec![first, Turn::work(), Turn::ready()]);

    let done = fx.drive(&run, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let second = &dispatch.of_part("merge_work")[1];
    assert_eq!(second.tree.get("build/out.txt").map(String::as_str), Some("built\n"));
    assert_eq!(second.tree.get("helper.txt").map(String::as_str), Some("the run's own\n"));
    let earlier = second.input.get("earlier_checks").expect("the record is still of use");
    assert!(
        earlier[0]["changed_paths"].as_array().unwrap().contains(&serde_json::json!("later.txt")),
        "{earlier}"
    );
}

// GRD-FR-LXXH, GRD-FR-KCZW: a restart that Git cannot make rests the run `blocked`
// with its old pins. Continue restarts the merge once the cause is gone.
#[test]
fn a_restart_that_fails_blocks_the_run_and_continue_tries_again() {
    let fx = Fixture::new();
    let (_, paused) = resting_with_work(&fx);
    let old = paused.merge.clone().unwrap();
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");
    let queued = answered(&fx, &paused);
    let worktree = crate::graduation::store_base(&fx.app).unwrap().merge_worktree(&queued.id);
    let link = worktree.join(".git");
    let kept = std::fs::read_to_string(&link).unwrap();
    std::fs::write(&link, "gitdir: /nowhere\n").unwrap();

    let blocked = fx.drive(&queued, ScriptedDispatch::new(Vec::new()));

    assert_eq!(blocked.state, GraduationRunState::Blocked, "{blocked:?}");
    assert_eq!(blocked.blocker.as_ref().unwrap().code, "merge_restart_failed");
    let data = blocked.merge.as_ref().unwrap();
    assert_eq!((&data.base_tip, &data.snapshot_commit), (&old.base_tip, &old.snapshot_commit));
    assert!(data.restarts.is_empty());
    assert!(blocked.holds_queue(), "a run at rest keeps its stream");

    std::fs::write(&link, kept).unwrap();
    let continued = fx.continue_run(&blocked);
    let done = fx.drive(&continued, ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]));
    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    assert_eq!(restarts(&done).len(), 1);
    assert!(done.blocker.is_none());
    assert_eq!(base_file(&fx, "README.md"), "settled readme\n");
}

// GRD-FR-XAUK, GRD-FR-PUFC, WKS-FR-LWEI: a stream whose record still names a
// `failed` merge run is released by a read of the queue. A stream that a run at
// rest holds is not.
#[test]
fn a_read_of_the_queue_releases_a_stream_from_a_failed_merge_run() {
    let fx = Fixture::new();
    let (stream, mut failed) = merge_run(&fx);
    let other = fx.stream("other");
    let resting = fx.enqueue(&other, "   ");
    let resting = fx.drive(&resting, ScriptedDispatch::new(Vec::new()));
    assert_eq!(resting.state, GraduationRunState::Blocked);
    failed.state = GraduationRunState::Failed;
    failed.dispatched = true;
    crate::graduation::save_run(&fx.app, &mut failed).unwrap();
    crate::streams::claim_stream(&fx.app, &stream.id, &failed.id).unwrap();
    let busy = |id: &str| crate::streams::stream_of(&fx.app, id).unwrap().busy_run_id;
    assert_eq!(busy(&stream.id).as_deref(), Some(failed.id.as_str()));

    fx.app.state::<GraduationState>().set_loop_enabled(false);
    crate::graduation::list_graduation_queue(fx.app.clone(), Default::default()).unwrap();

    assert_eq!(busy(&stream.id), None);
    assert_eq!(busy(&other.id).as_deref(), Some(resting.id.as_str()));
}

// GRD-FR-PUFC, GRD-FR-BNTC, GRD-FR-RKWQ: the record and the order of the project
// answer the same. A `failed` merge run holds nothing, a merge run at rest holds
// its queue and a slot, and a `failed` draft run holds its queue.
#[test]
fn a_failed_merge_run_holds_neither_its_queue_nor_a_slot() {
    let mut run = super::merge_input::bare_merge_run();
    run.dispatched = true;
    let entry = |run: &GraduationRun| QueueIndexEntry {
        state: run.state,
        dispatched: run.dispatched,
        merge: run.is_merge(),
        ..QueueIndexEntry::default()
    };
    for (state, held) in [
        (GraduationRunState::Failed, false),
        (GraduationRunState::Blocked, true),
        (GraduationRunState::AwaitingAuthor, true),
        (GraduationRunState::Interrupted, true),
    ] {
        run.state = state;
        assert_eq!((run.holds_queue(), run.holds_slot()), (held, held), "{state:?}");
        let entry = entry(&run);
        assert_eq!((entry.holds_queue(), entry.holds_slot()), (held, held), "{state:?}");
    }
    let mut draft = super::merge_input::bare_draft_run();
    draft.dispatched = true;
    draft.state = GraduationRunState::Failed;
    assert!(draft.holds_queue() && entry(&draft).holds_queue());
}
