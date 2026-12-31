//! The branch a run's pull request targets, and the record of the pull request
//! (`RPR-run-pull-request.md` RPR-FR-DKQQ, RPR-FR-UDHT, RPR-FR-TRNZ,
//! RPR-FR-SRXY, RPR-FR-AWLL; `GRD-graduation.md` GRD-FR-NHYJ).

use super::*;
use crate::graduation::{PullRequestNote, PullRequestState, RunPullRequest};

/// Start a task run on `stream`, which the fixture holds, so the run waits.
fn start_on(fx: &Fixture, stream: &crate::streams::WorkStream, name: &str) -> GraduationRun {
    let task = fx.task(name);
    crate::graduation::start_graduation(
        fx.app.clone(),
        task,
        stream.id.clone(),
        StandingWork::Keep,
        None,
        None,
        Default::default(),
    )
    .expect("a run")
}

/// Check out a new branch in the project's own working copy.
fn check_out_new_branch(fx: &Fixture, name: &str) {
    let repo = fx.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    repo.branch(name, &head, false).expect("a branch");
    repo.set_head(&format!("refs/heads/{name}")).expect("the head moves");
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force())).expect("checked out");
}

// RPR-FR-DKQQ, RPR-FR-UDHT, RPR-FR-SRXY: a start records the branch the stream
// was made from as the target of the run. A later checkout of the active
// worktree changes it for no run, and a second run of the stream takes the
// stream's own base branch, not the branch that is active now.
#[test]
fn a_start_records_the_target_branch_and_a_checkout_never_changes_it() {
    let fx = Fixture::new();
    fx.allow_execution();
    let stream = fx.stream("editor");
    fx.hold_stream(&stream.id);
    let active = crate::worktree::active_entry_for(&fx.root()).expect("an active worktree").branch;
    assert_eq!(active.as_deref(), Some(stream.base_branch.as_str()));

    let first = start_on(&fx, &stream, "first task");
    assert_eq!(first.target_branch.as_deref(), Some(stream.base_branch.as_str()));

    check_out_new_branch(&fx, "elsewhere");
    let second = start_on(&fx, &stream, "second task");

    assert_eq!(second.target_branch.as_deref(), Some(stream.base_branch.as_str()), "RPR-FR-UDHT");
    let reread =
        crate::graduation::get_graduation_run(fx.app.clone(), first.id, Default::default())
            .expect("the run");
    assert_eq!(reread.target_branch.as_deref(), Some(stream.base_branch.as_str()), "RPR-FR-SRXY");
}

// RPR-FR-TRNZ: a stream that records no branch to target refuses the start
// with `target_branch_required`, and no run, no queue entry and no task lock
// is made.
#[test]
fn a_stream_with_no_branch_to_target_refuses_the_start_and_makes_no_run() {
    let fx = Fixture::new();
    fx.allow_execution();
    let stream = fx.stream("editor");
    crate::streams::set_base_branch_for_test(&fx.app, &stream.id, "");
    let task = fx.task("a task");

    let refusal = crate::graduation::start_graduation(
        fx.app.clone(),
        task.clone(),
        stream.id.clone(),
        StandingWork::Keep,
        None,
        None,
        Default::default(),
    )
    .expect_err("refused");

    assert_eq!(refusal.to_string(), crate::graduation::ERR_TARGET_BRANCH_REQUIRED);
    let queue = crate::graduation::project_queue(&fx.app).expect("a queue");
    assert!(queue.runs.is_empty(), "no run was made");
    crate::graduation::queue::require_unlocked_task(&fx.app, &task).expect("no task lock");
}

// GRD-FR-NHYJ, RPR-FR-AWLL, RPR-FR-WWSJ: every run read returns the three
// fields, and a record written before they existed reads them as none.
#[test]
fn a_run_record_with_no_pull_request_fields_still_loads() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "work");
    assert_eq!(run.target_branch.as_deref(), Some(stream.base_branch.as_str()));

    let mut wire = serde_json::to_value(&run).unwrap();
    for key in ["targetBranch", "pullRequest", "prNote"] {
        assert!(wire.get(key).is_some(), "{key} is on every read");
    }
    let object = wire.as_object_mut().unwrap();
    for key in ["targetBranch", "pullRequest", "prNote"] {
        object.remove(key);
    }
    let old: GraduationRun = serde_json::from_value(wire).expect("an old record reads");
    assert_eq!(old.target_branch, None);
    assert_eq!(old.pull_request, None);
    assert_eq!(old.pr_note, None);
}

// RPR-FR-AWLL, RPR-FR-WWSJ: the wire shapes of the pull request and its note.
#[test]
fn the_pull_request_and_its_note_have_the_wire_shapes_of_the_contract() {
    let pull_request = RunPullRequest {
        number: 9,
        url: "https://github.com/o/r/pull/9".into(),
        state: PullRequestState::Merged,
        head: "synthesis-work/stream/x".into(),
        base: "main".into(),
        created_at: "2026-11-10T10:00:00Z".into(),
        state_checked_at: "2026-11-10T11:00:00Z".into(),
    };
    let wire = serde_json::to_value(&pull_request).unwrap();
    assert_eq!(
        wire,
        serde_json::json!({
            "number": 9, "url": "https://github.com/o/r/pull/9", "state": "merged",
            "head": "synthesis-work/stream/x", "base": "main",
            "createdAt": "2026-11-10T10:00:00Z", "stateCheckedAt": "2026-11-10T11:00:00Z"
        })
    );
    let notes: Vec<String> = [
        PullRequestNote::NoRemote,
        PullRequestNote::NotGithub,
        PullRequestNote::NoToken,
        PullRequestNote::PushFailed,
        PullRequestNote::CreateFailed,
        PullRequestNote::GithubAppFailed,
        PullRequestNote::ArchiveRefused,
    ]
    .iter()
    .map(|note| serde_json::to_value(note).unwrap().as_str().unwrap().to_string())
    .collect();
    assert_eq!(
        notes,
        [
            "no_remote",
            "not_github",
            "no_token",
            "push_failed",
            "create_failed",
            "github_app_failed",
            "archive_refused"
        ]
    );
}
