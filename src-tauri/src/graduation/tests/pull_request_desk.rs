//! The pull request desk of a turn (`GXD-graduation-execution.md` GXD-FR-XHRB,
//! GXD-FR-WOVQ).

use super::merge_input::bare_merge_run;
use super::*;
use crate::graduation::merge_run::{PullMergeSubject, PullSource};
use crate::graduation::pull_request_desk::{binding_for, desk_for};
use crate::tools::agent_exec::TurnKind;
use crate::tools::pull_request_tools::Access;

// GXD-FR-XHRB, GXD-FR-WOVQ: the work turn gets the full set and the review turn
// the read set, both for the branch of the stream and the target of the run.
#[test]
fn work_gets_the_full_set_and_review_the_read_set() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let mut run = fx.enqueue(&stream, "Write the panel.");
    run.target_branch = Some("release".into());
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    fx.drive(&run, dispatch.clone());
    let seen = dispatch.seen();
    let desks: Vec<_> = seen.iter().map(|s| s.pull_requests.clone().expect("a desk")).collect();
    assert_eq!(desks.iter().map(|d| d.access).collect::<Vec<_>>(), [Access::Full, Access::Read]);
    for desk in desks {
        assert_eq!(desk.own_branch, stream.branch);
        assert_eq!(desk.default_base.as_deref(), Some("release"));
        assert_eq!(desk.project_key, run.project_key);
    }
}

// GXD-FR-WOVQ: the own branch of a direct run is the branch of its worktree,
// and that of a pull run is the local branch.
#[test]
fn a_direct_run_and_a_pull_run_have_their_own_branch() {
    let fx = Fixture::new();
    let direct = fx.direct("Write it.", "d1");
    let found = binding_for(&fx.app, &direct, TurnKind::Work).expect("a binding");
    assert_eq!(found.own_branch, fx.branch());
    assert_eq!(found.default_base, direct.target_branch);

    let mut pull = bare_merge_run();
    pull.merge.as_mut().unwrap().pull = Some(PullMergeSubject {
        branch: "local".into(),
        upstream: "origin/local".into(),
        source: PullSource::Upstream,
        worktree_path: String::new(),
        strategy: crate::git::PullStrategy::Merge,
    });
    assert_eq!(
        binding_for(&fx.app, &pull, TurnKind::MergeWork).expect("a binding").own_branch,
        "local"
    );
    // GXD-FR-XHRB, AWK-FR-VFLD: each kind of turn has its own set, and a turn of
    // an attempt reads no comment and writes nothing.
    for (kind, attempt, access) in [
        (TurnKind::Work, false, Access::Full),
        (TurnKind::MergeWork, false, Access::Full),
        (TurnKind::Review, false, Access::Read),
        (TurnKind::MergeReview, false, Access::Read),
        (TurnKind::Work, true, Access::State),
        (TurnKind::Review, true, Access::State),
    ] {
        pull.assist.get_or_insert_default().attempt = attempt.then(Default::default);
        assert_eq!(binding_for(&fx.app, &pull, kind).unwrap().access, access);
    }
}

// GXD-FR-WOVQ: a run whose branch cannot be read carries no desk.
#[test]
fn a_run_with_no_branch_carries_no_desk() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let mut run = fx.enqueue(&stream, "Write the panel.");
    run.stream_id = "gone".into();
    assert!(desk_for(&fx.app, &run, TurnKind::Work).is_none());
}
