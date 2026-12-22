//! What can go wrong around the restart of a merge run: a command that comes
//! while it is made, a write that fails, and conflicts that the new tips bring
//! (`GRD-graduation.md` GRD-FR-KCZW, GRD-FR-PZPW, GRD-FR-HYUN, GRD-FR-SQXC,
//! GRD-FR-YQXE, GRD-FR-LXXH, GRD-FR-XAUK, `GRL-graduation-loop.md` GRL-FR-TDYL).

use std::sync::{Arc, Mutex};

use tauri::Listener;

use super::merge_handoff::*;
use super::merge_restart_run::*;
use super::*;
use crate::graduation::driver::merge_restart::{check_tips, Phase, Tips};

fn worktree_of(fx: &Fixture, run: &GraduationRun) -> PathBuf {
    crate::graduation::store_base(&fx.app).unwrap().merge_worktree(&run.id)
}

fn busy(fx: &Fixture, stream: &crate::streams::WorkStream) -> Option<String> {
    crate::streams::stream_of(&fx.app, &stream.id).unwrap().busy_run_id
}

// GRD-FR-EWTN, GRD-FR-KCZW: a discard that comes while the merge restarts stands.
// The loop's copy still reads `queued`, and it writes nothing over the end.
#[test]
fn a_discard_during_a_restart_stands() {
    let fx = Fixture::new();
    let (stream, paused) = resting_with_work(&fx);
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");
    let mut copy = answered(&fx, &paused);
    let worktree = worktree_of(&fx, &copy);
    // The loop stands in the run, so the discard leaves the worktree to it.
    let kept = tempfile::tempdir().unwrap();
    let elsewhere = kept.path().join("mw");
    let repo = fx.repo();
    let snapshot = git2::Oid::from_str(&copy.merge.as_ref().unwrap().snapshot_commit).unwrap();
    let mut options = git2::WorktreeAddOptions::new();
    let branch = repo.branch("kept", &repo.find_commit(snapshot).unwrap(), true).unwrap();
    let reference = branch.into_reference();
    options.reference(Some(&reference));
    repo.worktree("kept", &elsewhere, Some(&options)).unwrap();
    crate::graduation::discard_graduation_run(fx.app.clone(), copy.id.clone(), Default::default())
        .expect("discarded");
    assert!(!worktree.exists());

    let tips = check_tips(&fx.app, &mut copy, &elsewhere, Phase::Work);

    assert_eq!(tips, Tips::Stopped);
    let stored = fx.reload(&copy.id);
    assert_eq!(stored.state, GraduationRunState::Discarded);
    assert!(restarts(&stored).is_empty());
    assert_eq!(busy(&fx, &stream), None);
}

// GRD-FR-MDQZ, GRD-FR-KCZW: a pause that comes while the merge restarts stays a
// pause. It does not become a blocker of the restart.
#[test]
fn a_pause_during_a_restart_stays_a_pause() {
    let fx = Fixture::new();
    let (_, paused) = resting_with_work(&fx);
    let mut copy = answered(&fx, &paused);
    crate::graduation::transition(&fx.app, &mut copy, GraduationRunState::Working).unwrap();
    crate::graduation::pause_graduation_run(fx.app.clone(), copy.id.clone(), Default::default())
        .expect("paused");
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");
    let worktree = worktree_of(&fx, &copy);

    let tips = check_tips(&fx.app, &mut copy, &worktree, Phase::Work);

    assert_eq!(tips, Tips::Stopped);
    let stored = fx.reload(&copy.id);
    assert_eq!(stored.state, GraduationRunState::Interrupted);
    assert_eq!(stored.interruption.unwrap().reason, GraduationInterruptionReason::AuthorPause);
    assert!(stored.blocker.is_none());
    assert!(stored.merge.unwrap().restarts.is_empty());
}

// GRD-FR-PZPW, GRD-FR-LXXH: the record of a restart is written before the merge
// worktree. A worktree that cannot be written rests the run with the restart on
// its record, and Continue finishes that restart and makes no second one.
#[test]
fn a_worktree_that_cannot_be_written_is_written_at_continue() {
    let fx = Fixture::new();
    let (_, paused) = resting_with_work(&fx);
    let old = paused.merge.clone().unwrap();
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");
    let queued = answered(&fx, &paused);
    let worktree = worktree_of(&fx, &queued);
    let lock = git2::Repository::open(&worktree).unwrap().path().join("index.lock");
    std::fs::write(&lock, "").unwrap();

    let blocked = fx.drive(&queued, ScriptedDispatch::new(Vec::new()));

    assert_eq!(blocked.state, GraduationRunState::Blocked, "{blocked:?}");
    assert_eq!(blocked.blocker.as_ref().unwrap().code, "merge_restart_failed");
    assert_eq!(restarts(&blocked).len(), 1);
    let data = blocked.merge.as_ref().unwrap();
    assert_ne!(data.snapshot_commit, old.snapshot_commit);
    assert!(data.carried_commit.is_some(), "the worktree does not hold the tree yet");

    std::fs::remove_file(&lock).unwrap();
    let continued = fx.continue_run(&blocked);
    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    let done = fx.drive(&continued, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    assert_eq!(restarts(&done).len(), 1);
    let work = &dispatch.of_part("merge_work")[0];
    assert_eq!(work.diff_paths, vec!["README.md", "both-new.txt", "gone.txt"], "the work alone");
    assert_eq!(base_file(&fx, "later.txt"), "later\n");
    assert_eq!(base_file(&fx, "README.md"), "settled readme\n");
}

// GRD-FR-KCZW, GRL-FR-TDYL, GRL-FR-TXEB, GRL-FR-NDHW: the new tips bring a
// conflict in another file. The next work turn is told of it with its ID, and a
// marker left in it is a critical finding though the review answered `ready`.
#[test]
fn a_new_conflict_is_told_with_its_id_and_its_markers_are_checked() {
    let fx = Fixture::new();
    let (stream, paused) = resting_with_work(&fx);
    commit_file(&fx.repo(), "zebra.txt", "base zebra\n", "the base moves");
    let stream_repo = git2::Repository::open(stream.worktree()).unwrap();
    commit_file(&stream_repo, "zebra.txt", "stream zebra\n", "the stream moves");

    let queued = answered(&fx, &paused);
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work(),
        Turn::ready(),
        Turn::work().writing("zebra.txt", "both zebras\n"),
        Turn::ready(),
    ]);
    let done = fx.drive(&queued, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let work = dispatch.of_part("merge_work");
    let conflicts = work[0].input["merge"]["conflicts"].as_array().unwrap().clone();
    assert_eq!(conflicts.len(), 4);
    assert_eq!(conflicts[3]["id"], "C4");
    assert_eq!(conflicts[3]["path"], "zebra.txt");
    assert!(work[1].instruction_field("loop_instruction").unwrap().contains("zebra.txt"));
    assert_eq!(base_file(&fx, "zebra.txt"), "both zebras\n");
}

// GRD-FR-SQXC: a restart after a review verdict names its own redo paths alone.
#[test]
fn a_restart_after_a_verdict_names_its_own_redo_paths() {
    let fx = Fixture::new();
    let (_, paused) = resting_with_work(&fx);
    commit_file(&fx.repo(), "README.md", "base side, again\n", "the base moves");
    let queued = answered(&fx, &paused);
    let root = fx.root();
    let moving = Turn::ready().doing(move || {
        let repo = git2::Repository::open(&root).unwrap();
        commit_file(&repo, "both-new.txt", "base new, again\n", "the base moves again");
    });
    let dispatch = ScriptedDispatch::new(vec![settling(), moving, settling(), Turn::ready()]);

    let done = fx.drive(&queued, dispatch);

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let redo: Vec<_> = restarts(&done).iter().map(|r| r.redo_paths.clone()).collect();
    assert_eq!(redo, vec![vec!["README.md".to_string()], vec!["both-new.txt".to_string()]]);
}

// GRD-FR-XAUK, WKS-FR-WULF: the release of a stream tells the listings to reload
// once, and a read that releases nothing tells nobody.
#[test]
fn a_release_is_announced_and_a_read_that_releases_nothing_is_not() {
    let fx = Fixture::new();
    let (stream, mut failed) = merge_run(&fx);
    failed.state = GraduationRunState::Failed;
    crate::graduation::save_run(&fx.app, &mut failed).unwrap();
    crate::streams::claim_stream(&fx.app, &stream.id, &failed.id).unwrap();
    crate::graduation::reclaim_ended_merge_run(&fx.app, &failed);
    let seen = Arc::new(Mutex::new(0));
    let sink = Arc::clone(&seen);
    fx.app.listen(crate::streams::WORK_STREAMS_CHANGED, move |_| *sink.lock().unwrap() += 1);
    fx.app.state::<GraduationState>().set_loop_enabled(false);

    for expected in [1, 1] {
        crate::graduation::list_graduation_queue(fx.app.clone(), Default::default()).unwrap();
        assert_eq!(*seen.lock().unwrap(), expected);
    }
    assert_eq!(busy(&fx, &stream), None);
}
