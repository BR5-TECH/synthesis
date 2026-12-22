//! The state of a run's pull request and the three commands
//! (`RPR-run-pull-request.md` RPR-FR-ONCM, RPR-FR-SRPD, RPR-FR-NQZY,
//! RPR-FR-INSP, RPR-FR-AWLL), with GitHub scripted.

use super::pull_request_support::*;
use super::*;
use crate::graduation::PullRequestState;

fn refresh(fx: &Fixture, run: &GraduationRun) -> Result<RunPullRequestStatus, String> {
    crate::graduation::refresh_run_pull_request(fx.app.clone(), run.id.clone(), Default::default())
}

/// A stream that holds one commit of its own, and a run of it that ended in a
/// pull request: the pull request number is 101.
fn ended_in_pull_request(fx: &Fixture) -> (crate::streams::WorkStream, GraduationRun, Arc<Remote>) {
    let remote = bind(fx);
    let stream = fx.stream("editor");
    std::fs::write(stream.worktree().join("work.txt"), "work\n").unwrap();
    super::change_runs::commit_all(&stream.worktree(), "Work on the stream");
    let run = complete(fx, &ready_run(fx, &stream));
    assert_eq!(run.pull_request.as_ref().map(|p| p.number), Some(101));
    (stream, run, remote)
}

// RPR-FR-ONCM, RPR-FR-SRPD, RPR-FR-AWLL: a pull request that reads `merged` is
// recorded on the run, and the stream is removed although it holds commits that
// its target branch does not.
#[test]
fn a_merged_pull_request_removes_the_stream() {
    let fx = Fixture::new();
    let (stream, run, remote) = ended_in_pull_request(&fx);
    remote.set_state(101, "merged");

    let status = refresh(&fx, &run).expect("a status");

    assert_eq!(status.pull_request.map(|p| p.state), Some(PullRequestState::Merged));
    assert!(stream_now(&fx, &stream.id).is_none(), "the stream is removed");
    assert_eq!(
        fx.reload(&run.id).pull_request.map(|p| p.state),
        Some(PullRequestState::Merged),
        "the run keeps the record after the stream is gone"
    );
}

// RPR-FR-SRPD: the refusals of the removal still hold, and the removal tries
// again at the next read.
#[test]
fn a_refused_removal_is_tried_again_at_the_next_read() {
    let fx = Fixture::new();
    let (stream, run, remote) = ended_in_pull_request(&fx);
    std::fs::write(stream.worktree().join("scratch.txt"), "uncommitted\n").unwrap();
    remote.set_state(101, "merged");

    refresh(&fx, &run).expect("a status");

    assert!(stream_now(&fx, &stream.id).is_some(), "stream_dirty keeps the stream");
    assert_eq!(
        stream_now(&fx, &stream.id).and_then(|s| s.pull_request).map(|p| p.state),
        Some(PullRequestState::Merged)
    );

    std::fs::remove_file(stream.worktree().join("scratch.txt")).unwrap();
    crate::graduation::refresh_open_pull_requests_in_background(&fx.app);

    assert!(stream_now(&fx, &stream.id).is_none(), "the next read removed it");
}

// RPR-FR-LQTB: a run that completes after the merge keeps the stream while its
// own pull request is not merged, also where its push failed, because the branch
// is then the only copy of its commits.
#[test]
fn a_merged_pull_request_keeps_the_stream_of_a_later_run() {
    let fx = Fixture::new();
    let (stream, run, remote) = ended_in_pull_request(&fx);
    let later = ready_run(&fx, &stream);
    remote.set_state(101, "merged");
    refresh(&fx, &run).expect("a status");
    assert!(stream_now(&fx, &stream.id).is_some(), "the later run works");

    remote.fail_push("offline");
    assert!(complete(&fx, &later).pull_request.is_none());
    crate::graduation::refresh_open_pull_requests_in_background(&fx.app);
    assert!(stream_now(&fx, &stream.id).is_some(), "the commits are on no remote");

    remote.heal_push();
    let made = crate::graduation::create_run_pull_request(
        fx.app.clone(),
        later.id.clone(),
        Default::default(),
    )
    .expect("a new pull request");
    assert_eq!(made.pull_request.map(|p| p.number), Some(102));
    remote.set_state(102, "merged");
    refresh(&fx, &later).expect("a status");
    assert!(stream_now(&fx, &stream.id).is_none(), "each run is merged");
}

// RPR-FR-NQZY: a pull request that reads `closed` keeps the stream, its branch
// and its working copy, and the run shows the state. A new pull request is then
// created on the terms of RPR-FR-UCXK.
#[test]
fn a_closed_pull_request_keeps_the_stream_and_a_rerun_makes_a_new_one() {
    let fx = Fixture::new();
    let (stream, run, remote) = ended_in_pull_request(&fx);
    remote.set_state(101, "closed");

    let status = refresh(&fx, &run).expect("a status");

    assert_eq!(status.pull_request.map(|p| p.state), Some(PullRequestState::Closed));
    let kept = stream_now(&fx, &stream.id).expect("the stream stays");
    assert!(kept.worktree().is_dir());
    assert_eq!(kept.pull_request.map(|p| p.state), Some(PullRequestState::Closed));

    let created = crate::graduation::create_run_pull_request(
        fx.app.clone(),
        run.id.clone(),
        Default::default(),
    )
    .expect("a new pull request");

    let held = created.pull_request.expect("a pull request");
    assert_eq!((held.number, held.state), (102, PullRequestState::Open));
    assert_eq!(remote.created().len(), 2);
}

// RPR-FR-ONCM: a read that fails keeps the last state and sets nothing else, and
// no event goes out.
#[test]
fn a_failed_read_keeps_the_last_state() {
    let fx = Fixture::new();
    let (_stream, run, remote) = ended_in_pull_request(&fx);
    let before = fx.reload(&run.id);
    let events = run_events(&fx, &run.id);
    remote.fail_read(101, "github_unreachable");

    let status = refresh(&fx, &run).expect("a status");

    assert_eq!(status.pull_request, before.pull_request);
    assert_eq!(fx.reload(&run.id).updated_at, before.updated_at, "nothing was written");
    assert_eq!(*events.lock().unwrap(), 0);
}

// RPR-FR-ONCM, AWK-FR-BVSO: the poll of GitHub reads each open pull request in
// the background, and a change of state emits `graduation run changed` for the
// run. A read that finds no change writes nothing and emits nothing.
#[test]
fn the_poll_reads_open_pull_requests_and_a_change_emits_an_event() {
    let fx = Fixture::new();
    fx.app.manage(crate::github_polling::GithubPollingState::default());
    let (_stream, run, remote) = ended_in_pull_request(&fx);
    // The first read of a waiting run records why it waits.
    let _ = crate::github_polling::poll_impl(&fx.app);
    let events = run_events(&fx, &run.id);
    let before = fx.reload(&run.id);

    // The poll refuses for want of settings. The read of the pull requests is
    // not part of what it refuses.
    let _ = crate::github_polling::poll_impl(&fx.app);
    assert_eq!(*events.lock().unwrap(), 0, "no change, no event");
    assert_eq!(fx.reload(&run.id).updated_at, before.updated_at);

    remote.set_state(101, "closed");
    let _ = crate::github_polling::poll_impl(&fx.app);

    assert_eq!(fx.reload(&run.id).pull_request.map(|p| p.state), Some(PullRequestState::Closed));
    assert!(*events.lock().unwrap() >= 1, "the change was announced");
}

// RPR-FR-INSP: `get_run_pull_request` answers the target branch, the pull
// request and the note, and writes nothing. A run with no pull request answers
// both as null, and an unknown run answers `unknown_run`.
#[test]
fn get_run_pull_request_reads_and_writes_nothing() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = ready_run(&fx, &stream);
    let events = run_events(&fx, &run.id);

    let status =
        crate::graduation::get_run_pull_request(fx.app.clone(), run.id.clone(), Default::default())
            .expect("a status");

    assert_eq!(status.target_branch.as_deref(), Some(stream.base_branch.as_str()));
    assert_eq!((&status.pull_request, &status.pr_note), (&None, &None));
    let wire = serde_json::to_value(&status).unwrap();
    assert_eq!(wire["targetBranch"], stream.base_branch.as_str());
    assert!(wire["pullRequest"].is_null() && wire["prNote"].is_null());
    assert_eq!(fx.reload(&run.id).updated_at, run.updated_at);
    assert_eq!(*events.lock().unwrap(), 0);
    assert_eq!(
        crate::graduation::get_run_pull_request(fx.app.clone(), "none".into(), Default::default())
            .unwrap_err(),
        "unknown_run"
    );
    let mut ghost = run.clone();
    ghost.id = "none".to_string();
    assert_eq!(refresh(&fx, &ghost).unwrap_err(), "unknown_run");
}

// RPR-FR-AWLL, RPR-FR-LXUO: a note that a failed end set is a typed code on the
// wire, and a pull request is `{ number, url, state, head, base, createdAt,
// stateCheckedAt }` in camelCase.
#[test]
fn the_record_and_the_note_have_the_wire_shape_of_the_contract() {
    let fx = Fixture::new();
    let (_stream, run, _remote) = ended_in_pull_request(&fx);

    let status =
        crate::graduation::get_run_pull_request(fx.app.clone(), run.id.clone(), Default::default())
            .expect("a status");
    let wire = serde_json::to_value(status).unwrap();

    let held = &wire["pullRequest"];
    for key in ["number", "url", "state", "head", "base", "createdAt", "stateCheckedAt"] {
        assert!(!held[key].is_null(), "{key}");
    }
    assert_eq!(held["state"], "open");
    assert!(wire["prNote"].is_null());
}
