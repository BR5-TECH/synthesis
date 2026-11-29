//! A refused revert of a run that holds its queue (`GRD-graduation.md`
//! GRD-FR-BLCR, GRD-FR-TMFL, GRD-FR-TXNE, GRD-FR-QCZF): the run, its queue and
//! its record stay as they are, and one record tells the refusal by its code.

use super::merge_handoff::commit_file;
use super::*;

/// A fixture whose loop does not start by itself, so nothing is dispatched
/// behind a scenario's back.
fn quiet_fixture() -> Fixture {
    let fx = Fixture::new();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    fx
}

fn head_of(repo: &git2::Repository) -> String {
    repo.head().unwrap().peel_to_commit().unwrap().id().to_string()
}

/// A run of `stream` that rests in `state` and made one commit, which writes
/// `a.txt`, with a second run queued behind it.
fn held_run_with_a_commit(
    fx: &Fixture,
    stream: &crate::streams::WorkStream,
    state: GraduationRunState,
) -> (GraduationRun, GraduationRun) {
    let held = fx.enqueue_for(stream, "held", "d-held");
    let behind = fx.enqueue_for(stream, "behind", "d-behind");
    let repo = git2::Repository::open(stream.worktree()).unwrap();
    commit_file(&repo, "a.txt", "run\n", "the run's commit");
    let mut stored = fx.reload(&held.id);
    stored.state = state;
    stored.dispatched = true;
    stored.commits = vec![head_of(&repo)];
    crate::graduation::save_run(&fx.app, &mut stored).expect("saved");
    (stored, behind)
}

/// The records the diagnostic buffer holds for one run, every level included.
fn records_of(run_id: &str) -> Vec<crate::logging::LogRecord> {
    let filter = crate::logging::LogFilter {
        min_level: crate::logging::LogLevel::Debug,
        ..crate::logging::LogFilter::default()
    };
    let records = crate::logging::BUFFER.query(&filter, None, 5000).unwrap().records;
    records
        .into_iter()
        .filter(|record| record.fields.get("run_id").and_then(|v| v.as_str()) == Some(run_id))
        .collect()
}

/// The run, its queue and its commits are as before the refused revert, and
/// one WARN record names the refusal by `code` and names no path.
fn assert_nothing_changed(fx: &Fixture, held: &GraduationRun, behind: &GraduationRun, code: &str) {
    let stored = fx.reload(&held.id);
    assert_eq!(stored.state, held.state, "the run state is unchanged");
    assert!(stored.reverts.is_empty(), "no revert is recorded");
    assert_eq!(stored.commits, held.commits);
    assert_eq!(fx.reload(&behind.id).state, GraduationRunState::Queued, "the run behind stays");
    let queue = crate::graduation::project_queue(&fx.app).expect("the queue");
    let ids: Vec<&str> = queue.runs.iter().map(|run| run.id.as_str()).collect();
    assert_eq!(ids, vec![held.id.as_str(), behind.id.as_str()]);

    let refused: Vec<_> = records_of(&held.id)
        .into_iter()
        .filter(|record| record.message == "graduation run revert refused")
        .collect();
    assert_eq!(refused.len(), 1, "one record for the refusal");
    assert_eq!(refused[0].level, crate::logging::LogLevel::Warn);
    assert_eq!(refused[0].fields["code"], code);
    let text = serde_json::to_string(&refused[0]).unwrap();
    assert!(!text.contains("a.txt"), "the record names no path: {text}");
}

// GRD-FR-TMFL, GRD-FR-BLCR, GRD-FR-QCZF: an interrupted run whose revert is
// refused for an uncommitted edit at a path it changes stays interrupted. The
// run behind it stays queued, no revert is recorded, and the refusal is the
// code alone.
#[test]
fn a_dirty_refusal_leaves_an_interrupted_run_and_its_queue_as_they_are() {
    let fx = quiet_fixture();
    let stream = fx.stream("editor");
    let (held, behind) = held_run_with_a_commit(&fx, &stream, GraduationRunState::Interrupted);
    crate::fs::FsAccess::builder()
        .allow_root(stream.worktree())
        .build()
        .unwrap()
        .write_text_atomic(stream.worktree().join("a.txt"), "author\n")
        .expect("the author edits the run's file");

    let refused = crate::graduation::revert_graduation_run(
        fx.app.clone(),
        held.id.clone(),
        Default::default(),
    );

    assert_eq!(refused.map(|run| run.id), Err(ERR_REVERT_WORKTREE_DIRTY.to_string()));
    assert_nothing_changed(&fx, &held, &behind, ERR_REVERT_WORKTREE_DIRTY);
}

// GRD-FR-TXNE, GRD-FR-BLCR, GRD-FR-QCZF: a blocked run whose commit does not
// revert cleanly stays blocked. The refusal names the commit by its first 12
// characters, the branch does not move, the run behind it stays queued, and the
// record carries the code alone.
#[test]
fn a_conflict_refusal_leaves_a_blocked_run_and_its_queue_as_they_are() {
    let fx = quiet_fixture();
    let stream = fx.stream("editor");
    let (held, behind) = held_run_with_a_commit(&fx, &stream, GraduationRunState::Blocked);
    let repo = git2::Repository::open(stream.worktree()).unwrap();
    commit_file(&repo, "a.txt", "author\n", "the author's commit");
    let author = head_of(&repo);

    let refused = crate::graduation::revert_graduation_run(
        fx.app.clone(),
        held.id.clone(),
        Default::default(),
    );

    let short = &held.commits[0][..12];
    assert_eq!(refused.map(|run| run.id), Err(format!("{ERR_REVERT_CONFLICT}: {short}")));
    assert_eq!(head_of(&repo), author, "the branch did not move");
    assert_nothing_changed(&fx, &held, &behind, ERR_REVERT_CONFLICT);
    let record = records_of(&held.id)
        .into_iter()
        .find(|record| record.message == "graduation run revert refused")
        .unwrap();
    assert!(!serde_json::to_string(&record).unwrap().contains(short), "no commit id in the record");
}
