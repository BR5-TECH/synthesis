//! The pull request end of a completed run (`RPR-run-pull-request.md`
//! RPR-FR-SOHA through RPR-FR-WWSJ, RPR-FR-QQZA), with GitHub scripted.
//!
//! No scenario here reaches a network, a credential store or a remote.

use super::archive_support::*;
use super::pull_request_support::*;
use super::run_summary::ready_with;
use super::*;
use crate::graduation::openspec_start::PHASE_PROPOSE;
use crate::graduation::{PullRequestNote, PullRequestState, PHASE_APPLY};

/// Run `create_run_pull_request` as the command does.
fn create_again(fx: &Fixture, run: &GraduationRun) -> Result<RunPullRequestStatus, String> {
    crate::graduation::create_run_pull_request(fx.app.clone(), run.id.clone(), Default::default())
}

// RPR-FR-SOHA, RPR-FR-TCDJ, RPR-FR-PVKG, RPR-FR-MILL, RPR-FR-QQZA, RPR-FR-LXUO,
// RPR-FR-KWCA, GRD-FR-WTGN: a run that completes archives its change on the
// stream branch, then pushes that branch, then creates one pull request to its
// target branch. The push carries the archive commit. The run has no run summary,
// so the body is the fallback description (RPR-FR-VIKO). The target branch does not
// move. The run and the stream record hold the pull request, and the run waits
// for it.
#[test]
fn the_end_archives_then_pushes_then_creates_one_pull_request() {
    let (fx, _runner, _) = archive_fixture(ALL_DONE);
    let remote = bind(&fx);
    let stream = stream_with_changes(&fx, "editor", &["add-logout"]);
    let base_before = tip(&fx, &stream.base_branch);
    let run = ended_run(
        &fx,
        &stream,
        PHASE_APPLY,
        "add-logout",
        "2026-11-10T10:00:00Z",
        GraduationRunState::Reviewing,
    );

    let done = complete(&fx, &run);

    assert_eq!(remote.calls(), [PUSH, LIST, CREATE]);
    assert_eq!(
        remote.pushed(),
        [(stream.branch.clone(), "Archive OpenSpec change add-logout".to_string())],
        "the push carries the archive commit"
    );
    assert_eq!(
        remote.created(),
        [(
            "Apply add-logout".to_string(),
            "This pull request holds the work of \"Apply add-logout\".".to_string(),
            stream.base_branch.clone(),
            stream.branch.clone()
        )]
    );
    let held = done.pull_request.clone().expect("a pull request");
    assert_eq!(held.state, PullRequestState::Open);
    assert_eq!(
        (held.head.as_str(), held.base.as_str()),
        (stream.branch.as_str(), stream.base_branch.as_str())
    );
    assert_eq!(done.pr_note, None);
    assert_eq!(done.state, GraduationRunState::Waiting);
    assert_eq!(stream_now(&fx, &stream.id).expect("the stream").pull_request, Some(held));
    assert_eq!(tip(&fx, &stream.base_branch), base_before, "the target branch did not move");
}

// RPR-FR-SOHA, RPR-FR-MILL, RPR-FR-VIKO: a task run driven to its end makes the
// pull request in the same way. Its title is the run's name. Where no PR summary
// exists, its body is the run summary of the run, and where the last review gave
// none, the fallback description with the behaviors of that review.
#[test]
fn a_task_run_that_completes_ends_in_a_pull_request_with_a_description() {
    let summary = serde_json::json!({ "title": "Empty state", "description": "Shows it." });
    let advisory = Turn::answering(Answer::RawResult(serde_json::json!({
        "verdict": "revise",
        "rationale": "A minor thing.",
        "findings": [{ "severity": "minor", "description": "d", "correction": "c" }],
        "behaviors": [
            { "behavior": "It says so", "state": "confirmed" },
            { "behavior": "It is readable", "state": "not_clear", "note": "No screenshot." },
        ],
    })));
    for (case, review, body) in [
        ("a run summary", ready_with(summary), "Shows it."),
        (
            "an advisory end with no run summary",
            advisory,
            "This pull request holds the work of \"editor task\".\n\n- It says so\n\n\
             Not confirmed by the review:\n\n- It is readable",
        ),
    ] {
        let fx = Fixture::new();
        let remote = bind(&fx);
        let stream = fx.stream("editor");
        let run = ready_run(&fx, &stream);
        let dispatch =
            ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), review]);

        let done = fx.drive(&run, dispatch);

        assert_eq!(done.state, GraduationRunState::Waiting, "{case}");
        assert_eq!(
            remote.created(),
            [(
                "editor task".to_string(),
                body.to_string(),
                stream.base_branch.clone(),
                stream.branch.clone()
            )],
            "{case}"
        );
        assert!(done.pull_request.is_some(), "{case}");
    }
}

// RPR-FR-MILL: the PR summary of the head and the base is the body before the
// run summary is.
#[test]
fn the_body_is_the_pr_summary_text_of_the_head_and_the_base() {
    let fx = Fixture::new();
    let remote = bind(&fx);
    let stream = fx.stream("editor");
    let mut summary = fx.enqueue(&stream, "Summarize");
    summary.state = GraduationRunState::Completed;
    summary.pr_summary = Some(crate::graduation::PrSummaryData {
        name: "Summarize".to_string(),
        head: stream.branch.clone(),
        base: stream.base_branch.clone(),
        mode: crate::graduation::PrSummaryMode::Diff,
        head_tip: None,
        merge_base: None,
        inputs: Vec::new(),
        result: Some(crate::graduation::RunSummary {
            title: "Summary".to_string(),
            description: "From the PR summary run.".to_string(),
        }),
    });
    crate::graduation::save_run(&fx.app, &mut summary).expect("saved");
    let mut run = ready_run(&fx, &stream);
    run.run_summary = Some(crate::graduation::RunSummary {
        title: "Run".to_string(),
        description: "From the run.".to_string(),
    });
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");

    complete(&fx, &run);

    assert_eq!(remote.created()[0].1, "From the PR summary run.");
}

// RPR-FR-UCXK, RPR-FR-TPMQ: the end creates a pull request once. A second call
// of `create_run_pull_request` returns the record and calls GitHub no more, and
// a second run of the same stream finds the open pull request and creates none.
#[test]
fn a_retry_and_a_second_run_create_no_second_pull_request() {
    let fx = Fixture::new();
    let remote = bind(&fx);
    let stream = fx.stream("editor");
    let first = complete(&fx, &ready_run(&fx, &stream));
    let held = first.pull_request.clone().expect("a pull request");
    assert_eq!(remote.calls(), [PUSH, LIST, CREATE]);

    let again = create_again(&fx, &first).expect("the record");
    assert_eq!(again.pull_request, Some(held.clone()));
    assert_eq!(remote.calls(), [PUSH, LIST, CREATE], "a retry makes no call");

    let second = complete(&fx, &ready_run(&fx, &stream));

    assert_eq!(remote.created().len(), 1, "one pull request for the stream");
    assert_eq!(remote.calls()[3..], [PUSH, LIST, DETAIL]);
    let adopted = second.pull_request.expect("the open pull request");
    assert_eq!((adopted.number, adopted.url.as_str()), (held.number, held.url.as_str()));
    // The first run holds the same record.
    assert_eq!(fx.reload(&first.id).pull_request.map(|p| p.number), Some(held.number));
}

// RPR-FR-UCXK: an open pull request of the head and the base that GitHub already
// holds is recorded on the run, and none is created.
#[test]
fn an_open_pull_request_that_exists_is_recorded_and_none_is_created() {
    let fx = Fixture::new();
    let remote = bind(&fx);
    let stream = fx.stream("editor");
    remote.existing(5, &stream.branch, &stream.base_branch);
    remote.existing(6, "another-branch", &stream.base_branch);

    let done = complete(&fx, &ready_run(&fx, &stream));

    assert!(remote.created().is_empty());
    let held = done.pull_request.expect("a pull request");
    assert_eq!(held.number, 5);
    assert_eq!(held.url, "https://github.com/acme/platform/pull/5");
}

// RPR-FR-CRRJ: GitHub answers `pull_request_exists` at the creation, so the
// pull request that now exists is recorded in place of a failure.
#[test]
fn a_creation_refused_as_existing_records_the_existing_pull_request() {
    let fx = Fixture::new();
    let remote = bind(&fx);
    let stream = fx.stream("editor");
    remote.script_create(Err(crate::git::ERR_PULL_REQUEST_EXISTS.to_string()));
    remote.appears_when_creation_refused(9, &stream.branch, &stream.base_branch);

    let done = complete(&fx, &ready_run(&fx, &stream));

    assert_eq!(done.pull_request.map(|p| p.number), Some(9));
    assert_eq!(done.pr_note, None);
}

// RPR-FR-JOEU, RPR-FR-WWSJ: a project that cannot make a pull request ends with
// a push only where a remote exists, and the run says why in a typed note. The
// run stays completed and its work stays on the branch.
#[test]
fn a_project_that_cannot_make_a_pull_request_ends_with_a_push_only() {
    // (the push error, the lookup error, the note, the calls)
    type Case<'a> = (Option<&'a str>, Option<&'a str>, PullRequestNote, &'a [&'a str]);
    let cases: [Case<'_>; 5] = [
        (Some("no remote configured"), None, PullRequestNote::NoRemote, &[PUSH]),
        (None, Some("not_a_github_remote"), PullRequestNote::NotGithub, &[PUSH, LIST]),
        (None, Some("github_token_missing"), PullRequestNote::NoToken, &[PUSH, LIST]),
        (Some("github_token_missing"), None, PullRequestNote::NoToken, &[PUSH]),
        (Some("github_host_mismatch"), None, PullRequestNote::NoToken, &[PUSH]),
    ];
    for (push, list, note, calls) in cases {
        let fx = Fixture::new();
        let remote = bind(&fx);
        let stream = fx.stream("editor");
        if let Some(error) = push {
            remote.fail_push(error);
        }
        if let Some(error) = list {
            remote.fail_list(error);
        }

        let done = complete(&fx, &ready_run(&fx, &stream));

        assert_eq!(done.pr_note, Some(note), "{note:?}");
        assert_eq!(remote.calls(), calls, "{note:?}");
        assert_eq!(done.pull_request, None);
        assert_eq!(done.state, GraduationRunState::Completed);
        assert!(remote.created().is_empty(), "{note:?}");
    }
}

// RPR-FR-PVKG, RPR-FR-WWSJ: a push that fails sets `push_failed` and creates no
// pull request. The push names the stream branch and the gateway has no force.
#[test]
fn a_failed_push_sets_the_note_and_creates_nothing() {
    let fx = Fixture::new();
    let remote = bind(&fx);
    let stream = fx.stream("editor");
    remote.fail_push("rejected by the remote");

    let done = complete(&fx, &ready_run(&fx, &stream));

    assert_eq!(done.pr_note, Some(PullRequestNote::PushFailed));
    assert_eq!(remote.calls(), [PUSH]);
    assert_eq!(remote.pushed().first().map(|p| p.0.as_str()), Some(stream.branch.as_str()));
}

// RPR-FR-CRRJ, RPR-FR-HVZD, RPR-FR-WWSJ: any other refusal of the creation sets
// `create_failed`, and an App that cannot act sets `github_app_failed`.
// `create_run_pull_request` runs the end again; a success clears the note.
#[test]
fn a_refused_creation_sets_a_note_and_a_retry_clears_it() {
    for (refusal, note) in [
        ("pull_request_rejected: No commits between a and b", PullRequestNote::CreateFailed),
        ("github_app_failed: github_app_suspended", PullRequestNote::GithubAppFailed),
    ] {
        let fx = Fixture::new();
        let remote = bind(&fx);
        let stream = fx.stream("editor");
        remote.script_create(Err(refusal.to_string()));

        let done = complete(&fx, &ready_run(&fx, &stream));
        assert_eq!(done.state, GraduationRunState::Completed, "{refusal}");
        assert_eq!(done.pr_note, Some(note), "{refusal}");
        assert_eq!(done.pull_request, None, "{refusal}");

        let status = create_again(&fx, &done).expect("the end ran again");

        assert_eq!(status.pr_note, None, "a success clears the note: {refusal}");
        assert!(status.pull_request.is_some(), "{refusal}");
        let target = status.target_branch.as_deref();
        assert_eq!(target, Some(stream.base_branch.as_str()), "{refusal}");
    }
}

// RPR-FR-DOAV, RPR-FR-WWSJ, RPR-FR-TPMQ: a refusal of the archive step stops the
// end before the push with `archive_refused`. The run stays completed, and a
// run again through `create_run_pull_request` ends in a pull request once the
// stream is clean.
#[test]
fn an_archive_refusal_stops_the_end_and_a_rerun_goes_on() {
    let (fx, _runner, _) = archive_fixture(ALL_DONE);
    let remote = bind(&fx);
    let stream = stream_with_changes(&fx, "editor", &["add-logout"]);
    let run = ended_run(
        &fx,
        &stream,
        PHASE_APPLY,
        "add-logout",
        "2026-11-10T10:00:00Z",
        GraduationRunState::Reviewing,
    );
    std::fs::write(stream.worktree().join("README.md"), "uncommitted\n").unwrap();

    let done = complete(&fx, &run);

    assert_eq!(done.pr_note, Some(PullRequestNote::ArchiveRefused));
    assert_eq!(done.state, GraduationRunState::Completed);
    assert!(remote.calls().is_empty(), "no push and no pull request");

    super::change_runs::commit_all(&stream.worktree(), "Keep the edit");
    let status = create_again(&fx, &done).expect("the end ran again");

    assert_eq!(status.pr_note, None);
    assert!(status.pull_request.is_some());
    assert_eq!(remote.calls(), [PUSH, LIST, CREATE]);
    assert!(
        remote.pushed()[0].1 == "Archive OpenSpec change add-logout",
        "the archive is on the pushed branch"
    );
}

// RPR-FR-SOHA, RPR-FR-TPMQ: a pull run, a rework run, a PR summary run, a run
// with no stream and a run with no target branch have no pull request end. The
// command answers `pull_request_not_applicable` for them and for a run that has
// not completed, and `unknown_run` for no run.
#[test]
fn runs_of_other_kinds_have_no_end() {
    let fx = Fixture::new();
    let remote = bind(&fx);
    let stream = fx.stream("editor");
    let mut rework = ready_run(&fx, &stream);
    rework.openspec = Some(RunOpenSpec::of_phase(crate::graduation::PHASE_REWORK, "add-logout"));
    let mut summary = ready_run(&fx, &stream);
    summary.pr_summary = Some(crate::graduation::PrSummaryData {
        name: "Summarize".to_string(),
        head: stream.branch.clone(),
        base: stream.base_branch.clone(),
        mode: crate::graduation::PrSummaryMode::Diff,
        head_tip: None,
        merge_base: None,
        inputs: Vec::new(),
        result: None,
    });
    let mut streamless = ready_run(&fx, &stream);
    streamless.stream_id = String::new();
    let mut untargeted = ready_run(&fx, &stream);
    untargeted.target_branch = None;
    let waiting = ready_run(&fx, &stream);

    for mut run in [rework, summary, streamless, untargeted] {
        run.state = GraduationRunState::Completed;
        crate::graduation::save_run(&fx.app, &mut run).expect("saved");
        crate::graduation::pull_request_end::start_after_completion(&fx.app, &run);
        assert_eq!(
            create_again(&fx, &run).unwrap_err(),
            crate::graduation::ERR_PULL_REQUEST_NOT_APPLICABLE
        );
    }
    assert_eq!(
        create_again(&fx, &waiting).unwrap_err(),
        crate::graduation::ERR_PULL_REQUEST_NOT_APPLICABLE,
        "a run that has not completed"
    );
    let mut ghost = waiting.clone();
    ghost.id = "none".to_string();
    assert_eq!(create_again(&fx, &ghost).unwrap_err(), "unknown_run");
    assert!(remote.calls().is_empty(), "no run of those kinds reached GitHub");
}

// RPR-FR-WPXG, RPR-FR-DFKO, RPR-FR-RGHX, GRD-FR-JGEC: the pull request of a run names the
// ticket that the task of the run delivers, and a run with no ticket names none. A
// failure of it changes nothing of the run.
#[test]
fn the_pull_request_names_the_ticket_of_the_run() {
    for (what, claimed, error) in
        [("no ticket", false, None), ("named", true, None), ("not named", true, Some("no_token"))]
    {
        let fx = Fixture::new();
        let remote = bind(&fx);
        *remote.link_error.lock().unwrap() = error.map(str::to_string);
        let stream = fx.stream("editor");
        let mut run = ready_run(&fx, &stream);
        if claimed {
            run.input.task_id = fx.shadow_task("Fix the login page", "Make it load.\n");
            crate::graduation::save_run(&fx.app, &mut run).expect("saved");
        }
        let done = complete(&fx, &run);
        let number = done.pull_request.as_ref().expect("a pull request").number;
        let expected: Vec<(u64, String)> =
            claimed.then(|| (number, "acme/widgets#4".to_string())).into_iter().collect();
        assert_eq!(*remote.linked.lock().unwrap(), expected, "{what}");
        assert_eq!((done.state, done.pr_note), (GraduationRunState::Waiting, None), "{what}");
    }
}

// RPR-FR-VKOE: a run that only writes an OpenSpec change names no ticket, because a merge
// of its pull request builds nothing. The run that applies the change names the ticket of
// the task that the change came from.
#[test]
fn an_openspec_ticket_closes_with_the_run_that_builds_it() {
    let (fx, _runner, _) = archive_fixture(ALL_DONE);
    let remote = bind(&fx);
    let stream = stream_with_changes(&fx, "editor", &["add-logout"]);
    let ended = |phase, at, state| ended_run(&fx, &stream, phase, "add-logout", at, state);
    let (first, second) = ("2026-11-10T09:00:00Z", "2026-11-10T10:00:00Z");
    let mut propose = ended(PHASE_PROPOSE, first, GraduationRunState::Reviewing);
    propose.input.task_id = fx.shadow_task("Add a logout", "It must end the session.\n");
    crate::graduation::save_run(&fx.app, &mut propose).expect("saved");
    complete(&fx, &propose);
    assert!(remote.linked.lock().unwrap().is_empty(), "nothing is built yet");
    let apply = ended(PHASE_APPLY, second, GraduationRunState::Reviewing);
    complete(&fx, &apply);
    let linked = remote.linked.lock().unwrap().clone();
    assert_eq!(linked.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(), ["acme/widgets#4"]);
}
