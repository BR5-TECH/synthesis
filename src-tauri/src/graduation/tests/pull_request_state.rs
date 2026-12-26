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

// RPR-FR-GXVM, RPR-FR-ONCM, RPR-FR-SRPD: the read of every stream needs no
// `waiting` run. It removes the stream of a merged pull request, and a read
// that fails is counted and stops no other read.
#[test]
fn a_refresh_of_the_streams_reads_each_one_and_counts_the_unread() {
    let fx = Fixture::new();
    let (unreadable, _run, remote) = ended_in_pull_request(&fx);
    let merged = fx.stream("viewer");
    std::fs::write(merged.worktree().join("more.txt"), "work\n").unwrap();
    super::change_runs::commit_all(&merged.worktree(), "More work");
    let mut run = complete(&fx, &ready_run(&fx, &merged));
    assert_eq!(run.pull_request.as_ref().map(|p| p.number), Some(102));
    // A run that an earlier build left `completed` with an open pull request.
    run.state = GraduationRunState::Completed;
    runs::save_run(&fx.app, &mut run).unwrap();
    remote.fail_read(101, "github_unreachable");
    remote.set_state(102, "merged");

    let answer =
        crate::graduation::refresh_stream_pull_requests(fx.app.clone(), Default::default())
            .expect("an answer");

    assert_eq!(answer.unread, 1);
    assert!(stream_now(&fx, &merged.id).is_none(), "the merged stream is removed");
    assert_eq!(
        stream_now(&fx, &unreadable.id).and_then(|s| s.pull_request).map(|p| p.state),
        Some(PullRequestState::Open)
    );
}

// RPR-FR-GXVM: a refresh that starts while a background read runs waits for it
// and reads again, so it sees a merge that the background read was too early for.
#[test]
fn a_refresh_during_a_background_read_reads_again() {
    let fx = Fixture::new();
    let (stream, _run, remote) = ended_in_pull_request(&fx);
    // The watch of the waiting runs is not part of this scenario.
    *remote.watch_error.lock().unwrap() = Some("github_unreachable".to_string());
    let details = |remote: &Remote| remote.calls().iter().filter(|call| *call == DETAIL).count();
    let before = details(&remote);
    let (inside_tx, inside_rx) = std::sync::mpsc::channel::<()>();
    let (asked_tx, asked_rx) = std::sync::mpsc::channel::<()>();
    let github = remote.clone();
    remote.during(DETAIL, move || {
        github.set_state(101, "merged");
        inside_tx.send(()).unwrap();
        asked_rx.recv().unwrap();
    });

    let app = fx.app.clone();
    let background = std::thread::spawn(move || {
        crate::graduation::refresh_open_pull_requests_in_background(&app);
    });
    inside_rx.recv().unwrap();
    asked_tx.send(()).unwrap();
    let answer =
        crate::graduation::refresh_stream_pull_requests(fx.app.clone(), Default::default())
            .expect("an answer");
    background.join().unwrap();

    assert_eq!(answer.unread, 0);
    assert_eq!(details(&remote) - before, 2, "the refresh made its own read");
    assert!(stream_now(&fx, &stream.id).is_none(), "the refresh saw the merge");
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

// RPR-FR-LAWK, RPR-FR-GXVM: a limit or a refused token ends the read of all the
// streams. Nothing more is sent, the watch neither, and the rest is unread.
#[test]
fn a_limit_or_a_refused_token_stops_the_reads_that_are_left() {
    let limit = "github_rate_limited: 2030-01-01T00:00:00Z";
    for (error, asked) in [(limit, true), ("github_token_rejected", true), (limit, false)] {
        let fx = Fixture::new();
        let (_stream, run, remote) = ended_in_pull_request(&fx);
        complete(&fx, &ready_run(&fx, &fx.stream("viewer")));
        remote.fail_read(101, error);
        remote.fail_read(102, error);
        let reads = || remote.calls().iter().filter(|call| *call == DETAIL).count();
        let before = reads();

        if asked {
            let answer =
                crate::graduation::refresh_stream_pull_requests(fx.app.clone(), Default::default())
                    .expect("an answer");
            assert_eq!(answer.unread, 2, "{error}");
        } else {
            crate::graduation::refresh_open_pull_requests_in_background(&fx.app);
        }

        assert_eq!(reads() - before, 1, "{error}, asked {asked}");
        assert!(fx.reload(&run.id).assist.is_none(), "{error}: the watch read nothing");
    }
}

// RPR-FR-FZRA: after a refusal the background leaves the pull request out, and a
// read that the author asks for ends the wait.
#[test]
fn a_refused_pull_request_waits_in_the_background_until_the_author_asks() {
    let fx = Fixture::new();
    let (_stream, run, remote) = ended_in_pull_request(&fx);
    let reads = || remote.calls().iter().filter(|call| *call == DETAIL).count();
    let background = || crate::graduation::refresh_open_pull_requests_in_background(&fx.app);
    let start = reads();
    remote.fail_read(101, "pull_request_not_found");

    background();
    background();
    assert_eq!(reads() - start, 1, "the second background read is left out");

    crate::graduation::refresh_stream_pull_requests(fx.app.clone(), Default::default())
        .expect("an answer");
    background();
    assert_eq!(reads() - start, 2, "the author asked, and the refusal stands");

    crate::graduation::forget_pull_request_refusals();
    background();
    assert_eq!(reads() - start, 3, "the tokens changed");

    remote.set_state(101, "open");
    refresh(&fx, &run).expect("a status");
    background();
    assert_eq!(reads() - start, 5, "an answer ends the wait");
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

// FMR-FR-VQLT, FMR-FR-LFBJ: a merge names the head, and the state is read at
// once. A pull request that is not open is not sent.
#[test]
fn a_merge_reads_the_state_at_once_and_is_sent_for_an_open_pull_request() {
    let fx = Fixture::new();
    let (_stream, run, remote) = ended_in_pull_request(&fx);
    let merge = || crate::graduation::merge_run_pull_request(&fx.app, &run.id, "abc");
    merge().unwrap();
    let state = fx.reload(&run.id).pull_request.map(|p| p.state);
    assert_eq!(state, Some(PullRequestState::Merged));
    assert!(merge().is_err());
    let sent: Vec<String> =
        remote.calls().into_iter().filter(|c| c.starts_with("merge ")).collect();
    assert_eq!(sent, ["merge 101 at abc"]);
}

// RPR-FR-ZGIX: each project has one background read at a time, and the backend
// starts one where none started for the time of READ_AGE.
#[test]
fn the_reads_of_two_projects_are_apart() {
    use crate::graduation::pull_request_end::{Reads, READ_AGE};
    let start = std::time::Instant::now();
    let mut reads = Reads::default();
    assert!(reads.is_due("a", start), "it was never read");
    assert!(reads.begin("a", start));
    assert!(!reads.begin("a", start), "one read runs");
    assert!(!reads.is_due("a", start + READ_AGE), "it still runs");
    assert!(reads.is_due("b", start) && reads.begin("b", start), "another project");
    reads.end("a");
    assert!(!reads.is_due("a", start + READ_AGE - std::time::Duration::from_secs(1)));
    assert!(reads.is_due("a", start + READ_AGE));
}

// RPR-FR-ZGIX: with no window, the backend reads the pull request itself. A read
// that a window started keeps it silent.
#[test]
fn the_backend_reads_where_no_window_does() {
    use crate::graduation::pull_request_end::{read_where_due, READ_AGE};
    let fx = Fixture::new();
    let (stream, _run, remote) = ended_in_pull_request(&fx);
    let reads = || remote.calls().iter().filter(|call| *call == DETAIL).count();
    crate::graduation::refresh_open_pull_requests_in_background(&fx.app);
    let after_window = (reads(), std::time::Instant::now());

    read_where_due(&fx.app, after_window.1);
    assert_eq!(reads(), after_window.0, "the read of the window is new");

    remote.set_state(101, "merged");
    read_where_due(&fx.app, after_window.1 + READ_AGE);
    assert!(stream_now(&fx, &stream.id).is_none(), "the merge was seen");
}

// RPR-FR-ZGIX: the timer has no project of its own, so one look serves each open
// project in the context of that project.
#[test]
fn one_look_reads_each_open_project() {
    use crate::graduation::pull_request_end::{look, reads};
    use crate::project::ProjectState;
    use crate::project_scope::ProjectScopes;
    let app = tauri::test::mock_app();
    app.manage(ProjectScopes::default());
    let folders = ["one", "two"].map(|id| {
        let folder = tempfile::tempdir().unwrap();
        let scopes = app.state::<ProjectScopes>();
        let project = scopes.get::<ProjectState>(id);
        project.set_root(folder.path().to_path_buf());
        project.set_anchor(id.to_string());
        folder
    });
    let now = std::time::Instant::now();

    look(app.handle(), now);

    for id in ["one", "two"] {
        assert!(!reads().is_due(id, now), "{id} was read");
    }
    assert!(reads().is_due("", now), "no read had no project");
    drop(folders);
}
