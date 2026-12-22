//! A stream whose pull request merged is removed with no unmerged check
//! (`RPR-run-pull-request.md` RPR-FR-SRPD, `WKS-work-streams.md` WKS-FR-EIBC,
//! WKS-FR-IJNP, WKS-FR-DSNC).

use super::merge_support::stream_ahead;
use super::*;
use crate::graduation::{PullRequestState, RunPullRequest};

fn pull_request(state: PullRequestState) -> RunPullRequest {
    RunPullRequest {
        number: 31,
        url: "https://github.com/o/r/pull/31".to_string(),
        state,
        head: "synthesis-work/stream/ahead".to_string(),
        base: "main".to_string(),
        created_at: "2026-11-10T10:00:00Z".to_string(),
        state_checked_at: "2026-11-10T11:00:00Z".to_string(),
    }
}

// RPR-FR-SRPD, WKS-FR-EIBC: a stream that holds commits its base branch does
// not hold is removed with no `stream_unmerged` check once its pull request
// reads `merged`. An open pull request and a closed one keep the check.
#[test]
fn a_merged_pull_request_removes_the_stream_with_no_unmerged_check() {
    let fx = Fixture::new();
    let stream = stream_ahead(&fx, "ahead");
    for state in [PullRequestState::Open, PullRequestState::Closed] {
        record_stream_pull_request(&fx.app, &stream.id, Some(pull_request(state))).expect("kept");
        let refusal =
            delete_work_stream(fx.app.clone(), stream.id.clone(), false, false, Default::default())
                .expect_err("still unmerged");
        assert!(refusal.starts_with(ERR_STREAM_UNMERGED), "{state:?}: {refusal}");
    }

    record_stream_pull_request(&fx.app, &stream.id, Some(pull_request(PullRequestState::Merged)))
        .expect("kept");
    delete_work_stream(fx.app.clone(), stream.id.clone(), false, false, Default::default())
        .expect("removed with no unmerged check");

    assert!(!branch_names(&fx.repo()).contains(&stream.branch));
    assert!(!Path::new(&stream.worktree_path).exists());
}

// RPR-FR-SRPD: the refusals of `stream_busy` and `stream_dirty` still hold for
// a stream whose pull request merged, and the stream stays for the next read.
#[test]
fn a_merged_pull_request_keeps_the_busy_and_dirty_refusals() {
    let fx = Fixture::new();
    let stream = stream_ahead(&fx, "ahead");
    record_stream_pull_request(&fx.app, &stream.id, Some(pull_request(PullRequestState::Merged)))
        .expect("kept");

    claim_stream(&fx.app, &stream.id, "a-run").expect("claimed");
    let refusal =
        delete_work_stream(fx.app.clone(), stream.id.clone(), false, false, Default::default())
            .expect_err("busy");
    assert_eq!(refusal, ERR_STREAM_BUSY);
    release_stream(&fx.app, &stream.id, "a-run").expect("released");

    std::fs::write(Path::new(&stream.worktree_path).join("loose.txt"), "x\n").unwrap();
    let refusal =
        delete_work_stream(fx.app.clone(), stream.id.clone(), false, false, Default::default())
            .expect_err("dirty");
    assert!(refusal.starts_with(ERR_STREAM_DIRTY), "{refusal}");
    assert!(get_work_stream(fx.app.clone(), stream.id, Default::default()).is_ok());
}

// WKS-FR-IJNP, RPR-FR-LXUO: the pull request of a stream is read from its
// record, and a record written before the field existed reads it as none.
#[test]
fn the_stream_record_carries_the_pull_request() {
    let fx = Fixture::new();
    let stream = fx.create("carrier", None).expect("created");
    assert_eq!(summary_of(&fx, &stream.id).stream.pull_request, None);

    record_stream_pull_request(&fx.app, &stream.id, Some(pull_request(PullRequestState::Open)))
        .expect("kept");
    assert_eq!(
        summary_of(&fx, &stream.id).stream.pull_request,
        Some(pull_request(PullRequestState::Open))
    );
    let wire = serde_json::to_value(summary_of(&fx, &stream.id).stream).unwrap();
    assert_eq!(wire["pullRequest"]["state"], "open");
    assert_eq!(wire["pullRequest"]["stateCheckedAt"], "2026-11-10T11:00:00Z");

    let mut old = wire.clone();
    old.as_object_mut().unwrap().remove("pullRequest");
    let read: WorkStream = serde_json::from_value(old).expect("an old record reads");
    assert_eq!(read.pull_request, None);
}
