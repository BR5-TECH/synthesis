//! The update of a worktree's branch from the remote default branch
//! (`GTC-git.md` GTC-FR-QXHP .. GTC-FR-JVJT) and the default gap of the
//! worktree listing (`WTC-worktree-context.md` WTC-FR-NXPF, WTC-FR-BURL).
//!
//! The remote-tracking ref of the default branch is written directly: the read
//! and the update make no network request, so a written ref is the same as a
//! fetch that brought the commit.

use super::pull_support::*;
use super::*;
use crate::git::{
    PullStrategy, ERR_BRANCH_IS_DEFAULT, ERR_DEFAULT_REF_MISSING, ERR_NO_BRANCH_CHECKED_OUT,
    ERR_PULL_TIPS_MOVED, ERR_REBASE_REWRITES_PUBLISHED, ERR_UNKNOWN_WORKTREE,
};

const FEATURE: &str = "feature";

/// A repository whose default branch is published on `origin`, with the
/// primary worktree on `feature`, both at one base commit. Returns the name of
/// the default branch.
fn on_feature(fx: &Fixture) -> String {
    local_commit(fx, &[("a.md", "one\ntwo\nthree\n")], "base");
    let default = branch_of(fx);
    let repo = fx.repo();
    repo.remote("origin", "file:///nowhere/synthesis-update-test").unwrap();
    let base = head_of(fx);
    repo.reference(&format!("refs/remotes/origin/{default}"), base, true, "test").unwrap();
    repo.reference_symbolic(
        "refs/remotes/origin/HEAD",
        &format!("refs/remotes/origin/{default}"),
        true,
        "test",
    )
    .unwrap();
    repo.branch(FEATURE, &repo.find_commit(base).unwrap(), false).unwrap();
    repo.set_head(&format!("refs/heads/{FEATURE}")).unwrap();
    default
}

/// A commit the remote default branch holds on top of its current tip.
fn default_commit(fx: &Fixture, default: &str, files: &[(&str, &str)], message: &str) -> git2::Oid {
    let repo = fx.repo();
    let name = format!("refs/remotes/origin/{default}");
    let parent = repo.find_reference(&name).unwrap().peel_to_commit().unwrap().id();
    let tip = commit_on(&repo, parent, files, message);
    repo.reference(&name, tip, true, "test").unwrap();
    tip
}

/// Make `feature` track `origin/feature`, standing at `tip`.
fn publish_feature(fx: &Fixture, tip: git2::Oid) {
    let repo = fx.repo();
    repo.reference(&format!("refs/remotes/origin/{FEATURE}"), tip, true, "test").unwrap();
    let mut config = repo.config().unwrap();
    config.set_str(&format!("branch.{FEATURE}.remote"), "origin").unwrap();
    config.set_str(&format!("branch.{FEATURE}.merge"), &format!("refs/heads/{FEATURE}")).unwrap();
}

fn root_path(fx: &Fixture) -> String {
    fx.root().to_string_lossy().into_owned()
}

fn update(
    fx: &Fixture,
    path: &str,
    strategy: PullStrategy,
    local: git2::Oid,
    default_tip: git2::Oid,
) -> (crate::git::PullReconcileOutcome, bool) {
    update_from_default_branch_blocking(
        &fx.app,
        path,
        strategy,
        &local.to_string(),
        &default_tip.to_string(),
    )
}

// GTC-FR-QXHP, GTC-FR-SOWR: the read names the branch, the default branch and
// its ref, both tips, both counts, and the missing commits newest first.
#[test]
fn the_read_reports_what_the_default_branch_holds_that_the_branch_lacks() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let local = local_commit(&fx, &[("c.md", "local\n")], "local work");
    default_commit(&fx, &default, &[("b.md", "1\n")], "first upstream");
    let tip = default_commit(&fx, &default, &[("d.md", "2\n")], "second upstream");

    let shown = read_default_branch_update(&fx.app, &root_path(&fx)).unwrap();

    assert_eq!(shown.branch, FEATURE);
    assert_eq!(shown.default_branch, default);
    assert_eq!(shown.default_ref, format!("origin/{default}"));
    assert_eq!(
        (shown.local_tip.as_str(), shown.default_tip.as_str()),
        (local.to_string().as_str(), tip.to_string().as_str())
    );
    assert_eq!((shown.ahead, shown.behind), (1, 2));
    let summaries: Vec<&str> = shown.missing_commits.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(summaries, vec!["second upstream", "first upstream"]);
    assert_eq!(shown.worktree_path, root_path(&fx));
}

// GTC-FR-SOWR: the read lists at most fifty commits and counts all of them.
#[test]
fn the_read_names_at_most_fifty_commits_and_counts_the_rest() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    for index in 0..52 {
        default_commit(&fx, &default, &[("b.md", &format!("{index}\n"))], &format!("c{index}"));
    }

    let shown = read_default_branch_update(&fx.app, &root_path(&fx)).unwrap();

    assert_eq!(shown.behind, 52);
    assert_eq!(shown.missing_commits.len(), 50);
    assert_eq!(shown.missing_commits[0].summary, "c51");
}

// GTC-FR-LLEC: a branch with no upstream may be rebased.
#[test]
fn a_branch_with_no_upstream_may_be_rebased() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    local_commit(&fx, &[("c.md", "local\n")], "local work");
    default_commit(&fx, &default, &[("b.md", "1\n")], "upstream");

    let shown = read_default_branch_update(&fx.app, &root_path(&fx)).unwrap();

    assert!(!shown.has_upstream);
    assert!(shown.rebase_allowed);
}

// GTC-FR-LLEC: a branch whose upstream holds none of its own commits may be
// rebased.
#[test]
fn a_branch_whose_own_commits_are_not_pushed_may_be_rebased() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    publish_feature(&fx, head_of(&fx));
    local_commit(&fx, &[("c.md", "local\n")], "local work");
    default_commit(&fx, &default, &[("b.md", "1\n")], "upstream");

    let shown = read_default_branch_update(&fx.app, &root_path(&fx)).unwrap();

    assert!(shown.has_upstream);
    assert!(shown.rebase_allowed);
}

// GTC-FR-LLEC, GTC-FR-OEXU: a branch whose upstream holds one of its own
// commits may not be rebased, and a rebase is refused with nothing written.
#[test]
fn a_rebase_that_would_rewrite_a_pushed_commit_is_refused() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let local = local_commit(&fx, &[("c.md", "local\n")], "local work");
    publish_feature(&fx, local);
    let tip = default_commit(&fx, &default, &[("b.md", "1\n")], "upstream");

    let shown = read_default_branch_update(&fx.app, &root_path(&fx)).unwrap();
    assert!(!shown.rebase_allowed);

    let before = refs_of(&fx);
    let (outcome, _) = update(&fx, &root_path(&fx), PullStrategy::Rebase, local, tip);
    assert_eq!(outcome.state, crate::git::PULL_REFUSED);
    assert_eq!(outcome.error.as_deref(), Some(ERR_REBASE_REWRITES_PUBLISHED));
    assert_eq!(refs_of(&fx), before);
    assert_eq!(read(&fx, "b.md"), "");

    // A merge keeps the pushed commit, so it stays available.
    let (outcome, _) = update(&fx, &root_path(&fx), PullStrategy::Merge, local, tip);
    assert_eq!(outcome.state, crate::git::RECONCILE_MERGED, "{outcome:?}");
}

// GTC-FR-AKAP: a path that is no worktree of the repository is refused.
#[test]
fn a_path_that_is_no_worktree_is_refused() {
    let fx = Fixture::new();
    on_feature(&fx);
    let elsewhere = tempfile::TempDir::new().unwrap();

    let error = read_default_branch_update(&fx.app, &elsewhere.path().to_string_lossy());

    assert_eq!(error.err().as_deref(), Some(ERR_UNKNOWN_WORKTREE));
}

// GTC-FR-AKAP: the default branch itself has nothing to update from.
#[test]
fn the_default_branch_is_refused() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    fx.repo().set_head(&format!("refs/heads/{default}")).unwrap();

    let error = read_default_branch_update(&fx.app, &root_path(&fx));

    assert_eq!(error.err().as_deref(), Some(ERR_BRANCH_IS_DEFAULT));
}

// GTC-FR-AKAP: an absent remote-tracking ref of the default branch is refused.
#[test]
fn an_absent_default_ref_is_refused() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let repo = fx.repo();
    repo.find_reference("refs/remotes/origin/HEAD").unwrap().delete().unwrap();
    repo.find_reference(&format!("refs/remotes/origin/{default}")).unwrap().delete().unwrap();

    let error = read_default_branch_update(&fx.app, &root_path(&fx));

    assert_eq!(error.err().as_deref(), Some(ERR_DEFAULT_REF_MISSING));
}

// GTC-FR-AKAP: a detached HEAD has no branch to update.
#[test]
fn a_detached_head_is_refused() {
    let fx = Fixture::new();
    on_feature(&fx);
    let repo = fx.repo();
    repo.set_head_detached(head_of(&fx)).unwrap();

    let error = read_default_branch_update(&fx.app, &root_path(&fx));

    assert_eq!(error.err().as_deref(), Some(ERR_NO_BRANCH_CHECKED_OUT));
}

// GTC-FR-USMQ: a merge Git settles lands one merge commit that names the
// default ref, with the local tip and then the default tip as parents.
#[test]
fn a_merge_from_the_default_branch_lands_one_merge_commit() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let local = local_commit(&fx, &[("c.md", "local\n")], "local work");
    let tip = default_commit(&fx, &default, &[("b.md", "remote\n")], "upstream");

    let (outcome, is_active) = update(&fx, &root_path(&fx), PullStrategy::Merge, local, tip);

    assert_eq!(outcome.state, crate::git::RECONCILE_MERGED, "{outcome:?}");
    assert!(is_active);
    let repo = fx.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.parent_ids().collect::<Vec<_>>(), vec![local, tip]);
    assert_eq!(
        head.message().ok(),
        Some(format!("Merge origin/{default} into {FEATURE}").as_str())
    );
    assert_eq!(read(&fx, "b.md"), "remote\n");
    assert_eq!(read(&fx, "c.md"), "local\n");
}

// GTC-FR-USMQ: a rebase Git settles replays the local commits onto the default
// tip.
#[test]
fn a_rebase_from_the_default_branch_replays_the_local_commits() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let local = local_commit(&fx, &[("c.md", "local\n")], "local work");
    let tip = default_commit(&fx, &default, &[("b.md", "remote\n")], "upstream");

    let (outcome, _) = update(&fx, &root_path(&fx), PullStrategy::Rebase, local, tip);

    assert_eq!(outcome.state, crate::git::RECONCILE_REBASED, "{outcome:?}");
    let repo = fx.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.parent_ids().collect::<Vec<_>>(), vec![tip]);
    assert_eq!(head.message().ok(), Some("local work"));
    assert_eq!(read(&fx, "b.md"), "remote\n");
}

// GTC-FR-USMQ (per GTC-FR-NJUY): a tip other than the one shown refuses the
// update, and nothing is written.
#[test]
fn a_tip_the_author_was_not_shown_refuses_the_update() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let local = local_commit(&fx, &[("c.md", "local\n")], "local work");
    let shown = default_commit(&fx, &default, &[("b.md", "1\n")], "upstream");
    default_commit(&fx, &default, &[("b.md", "2\n")], "moved on");
    let before = refs_of(&fx);

    let (outcome, _) = update(&fx, &root_path(&fx), PullStrategy::Merge, local, shown);

    assert_eq!(outcome.error.as_deref(), Some(ERR_PULL_TIPS_MOVED));
    assert_eq!(refs_of(&fx), before);
}

// GTC-FR-USMQ, WTS-FR-VAGT, UFM-FR-XZUK: an update of a worktree that does not root the
// project lands in that worktree and leaves the active one as it was.
#[test]
fn an_update_of_another_worktree_lands_there_alone() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let repo = fx.repo();
    // The primary worktree goes back to the default branch, so `feature` is
    // free for a linked worktree.
    repo.set_head(&format!("refs/heads/{default}")).unwrap();
    let linked = canonical(fx.store.path()).join("wt-feature");
    let reference = repo.find_reference(&format!("refs/heads/{FEATURE}")).unwrap();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&reference));
    repo.worktree("wt-feature", &linked, Some(&options)).unwrap();
    let local = repo.find_branch(FEATURE, git2::BranchType::Local).unwrap();
    let local = local.get().peel_to_commit().unwrap().id();
    let tip = default_commit(&fx, &default, &[("b.md", "remote\n")], "upstream");
    let primary_head = head_of(&fx);
    let path = linked.to_string_lossy().into_owned();

    let shown = read_default_branch_update(&fx.app, &path).unwrap();
    assert_eq!((shown.branch.as_str(), shown.behind), (FEATURE, 1));
    let (outcome, is_active) = update(&fx, &path, PullStrategy::Merge, local, tip);

    assert!(!is_active);
    assert_eq!(outcome.state, crate::git::RECONCILE_MERGED, "{outcome:?}");
    assert_eq!(std::fs::read_to_string(linked.join("b.md")).unwrap(), "remote\n");
    assert_eq!(head_of(&fx), primary_head);
    assert_eq!(read(&fx, "b.md"), "");
}

// GTC-FR-JVJT, GRD-FR-PLSB, GRD-FR-VCTH: a pull run from the default branch
// records that source and is titled for the branch and the default branch.
#[test]
fn a_pull_run_from_the_default_branch_is_titled_as_an_update() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let local = local_commit(&fx, &[("a.md", "x\n")], "local");
    let tip = default_commit(&fx, &default, &[("a.md", "y\n")], "upstream");
    let mut request = pull_request(&fx, local, tip, PullStrategy::Merge);
    if let Some((subject, _)) = request.pull.as_mut() {
        subject.branch = FEATURE.to_string();
        subject.upstream = format!("origin/{default}");
        subject.source = crate::graduation::PullSource::DefaultBranch;
    }

    let run = crate::graduation::enqueue_merge_run(&fx.app, request).unwrap();

    let merge = run.merge.as_ref().unwrap();
    assert_eq!(merge.name, format!("Update {FEATURE} from {default}"));
    assert_eq!(merge.pull.as_ref().unwrap().source, crate::graduation::PullSource::DefaultBranch);
}

// GRD-FR-PLSB: a stored pull subject with no source reads as a pull from the
// upstream.
#[test]
fn a_stored_pull_subject_with_no_source_reads_as_upstream() {
    let stored = r#"{"branch":"f","upstream":"origin/f","worktreePath":"/w","strategy":"merge"}"#;
    let subject: crate::graduation::PullMergeSubject = serde_json::from_str(stored).unwrap();
    assert_eq!(subject.source, crate::graduation::PullSource::Upstream);
}

// WTC-FR-NXPF, WTC-FR-BURL: the listing gives each worktree with a named branch
// and each local branch its gap, and gives none to the default branch.
#[test]
fn the_listing_gives_each_branch_its_default_gap() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let repo = fx.repo();
    let base = head_of(&fx);
    repo.branch("other", &repo.find_commit(base).unwrap(), false).unwrap();
    default_commit(&fx, &default, &[("b.md", "1\n")], "first");
    default_commit(&fx, &default, &[("b.md", "2\n")], "second");

    let context = crate::worktree::context_for(&fx.root()).unwrap();

    let active = context.worktrees.iter().find(|w| w.is_active).unwrap();
    let gap = active.default_gap.as_ref().unwrap();
    assert_eq!(
        (gap.default_branch.as_str(), gap.default_ref.clone(), gap.behind),
        (default.as_str(), format!("origin/{default}"), 2)
    );
    let other = context.branches.iter().find(|b| b.name == "other").unwrap();
    assert_eq!(other.default_gap.as_ref().map(|g| g.behind), Some(2));
    let default_row = context.branches.iter().find(|b| b.name == default).unwrap();
    assert!(default_row.default_gap.is_none());
    for remote in context.branches.iter().filter(|b| b.kind == "remote") {
        assert!(remote.default_gap.is_none(), "{remote:?}");
    }
    let active = crate::worktree::active_entry_for(&fx.root()).unwrap();
    assert_eq!(active.default_gap.map(|g| g.behind), Some(2));
}

// WTC-FR-BURL: no gap is given while the default ref is absent, or for a
// detached HEAD.
#[test]
fn the_listing_gives_no_gap_without_a_default_ref_or_a_branch() {
    let fx = Fixture::new();
    on_feature(&fx);
    let repo = fx.repo();
    repo.set_head_detached(head_of(&fx)).unwrap();
    let detached = crate::worktree::context_for(&fx.root()).unwrap();
    assert!(detached.worktrees.iter().all(|w| w.default_gap.is_none()));

    let fx = Fixture::new();
    local_commit(&fx, &[("a.md", "one\n")], "base");
    let context = crate::worktree::context_for(&fx.root()).unwrap();
    assert!(context.worktrees.iter().all(|w| w.default_gap.is_none()));
}

// WTC-FR-NXPF: the gap reaches the frontend in camelCase.
#[test]
fn the_default_gap_serialises_camel_case() {
    let gap = crate::worktree::DefaultBranchGap {
        default_branch: "main".into(),
        default_ref: "origin/main".into(),
        behind: 3,
    };
    assert_eq!(
        serde_json::to_value(gap).unwrap(),
        serde_json::json!({ "defaultBranch": "main", "defaultRef": "origin/main", "behind": 3 })
    );
}

// GTC-FR-AKAP: a work stream's working copy is refused.
#[test]
fn a_work_streams_copy_is_refused() {
    let fx = Fixture::new();
    on_feature(&fx);
    let stream = fx.create("upd", Some(FEATURE)).unwrap();

    let error = read_default_branch_update(&fx.app, &stream.worktree().to_string_lossy());

    assert_eq!(error.err().as_deref(), Some(crate::git::ERR_BRANCH_BELONGS_TO_WORK_STREAM));
}

// GTC-FR-AKAP: a worktree whose directory is gone is refused.
#[test]
fn a_missing_worktree_is_refused() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let repo = fx.repo();
    repo.set_head(&format!("refs/heads/{default}")).unwrap();
    let linked = canonical(fx.store.path()).join("wt-gone");
    let reference = repo.find_reference(&format!("refs/heads/{FEATURE}")).unwrap();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&reference));
    repo.worktree("wt-gone", &linked, Some(&options)).unwrap();
    std::fs::remove_dir_all(&linked).unwrap();

    let error = read_default_branch_update(&fx.app, &linked.to_string_lossy());

    assert_eq!(error.err().as_deref(), Some(crate::git::ERR_WORKTREE_MISSING));
}

// GTC-FR-ZRIS: an update streams its lines under the operation `pull`, ends
// once, and reports under `kind = "git"` with the update label.
#[test]
fn an_update_streams_its_lines_and_reports_its_label() {
    use tauri::Listener;
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let local = local_commit(&fx, &[("c.md", "local\n")], "local work");
    let tip = default_commit(&fx, &default, &[("b.md", "remote\n")], "upstream");
    let seen: std::sync::Arc<std::sync::Mutex<Vec<(String, serde_json::Value)>>> =
        Default::default();
    for name in [
        crate::git::GIT_OUTPUT_LINE,
        crate::git::GIT_OPERATION_FINISHED,
        crate::progress::OPERATION_PROGRESS,
    ] {
        let seen = seen.clone();
        fx.app.listen_any(name, move |event| {
            let payload = serde_json::from_str(event.payload()).unwrap_or_default();
            seen.lock().unwrap().push((name.to_string(), payload));
        });
    }

    update(&fx, &root_path(&fx), PullStrategy::Merge, local, tip);

    let seen = seen.lock().unwrap();
    let of = |name: &str| -> Vec<serde_json::Value> {
        seen.iter().filter(|(n, _)| n == name).map(|(_, p)| p.clone()).collect()
    };
    assert_eq!(of(crate::git::GIT_OPERATION_FINISHED).len(), 1, "{seen:?}");
    let lines = of(crate::git::GIT_OUTPUT_LINE);
    assert!(lines.iter().all(|p| p["operation"] == serde_json::json!("pull")));
    assert!(lines.iter().any(|p| p["line"]
        .as_str()
        .is_some_and(|l| l.starts_with(&format!("Updating {FEATURE} from origin/{default}")))));
    let label = format!("Updating {FEATURE} from {default}");
    let progress = of(crate::progress::OPERATION_PROGRESS);
    let updates: Vec<_> =
        progress.iter().filter(|op| op["label"] == serde_json::json!(label)).collect();
    assert!(!updates.is_empty(), "{progress:?}");
    assert!(updates
        .iter()
        .all(|op| op["kind"] == serde_json::json!(crate::git::PROGRESS_KIND_GIT)));
}

// WTC-FR-BURL: a work stream's working copy carries no gap, in the listing a
// refresh returns and in the active entry.
#[test]
fn a_work_streams_copy_carries_no_gap() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    default_commit(&fx, &default, &[("b.md", "1\n")], "upstream");
    let stream = fx.create("gapless", Some(FEATURE)).unwrap();
    let copy = canonical(&stream.worktree());

    let mut context = crate::worktree::context_for(&fx.root()).unwrap();
    let raw = context.worktrees.iter().find(|w| canonical(Path::new(&w.path)) == copy).unwrap();
    assert!(raw.default_gap.is_some(), "the listing alone cannot tell a stream");
    crate::worktree::decorate_context(&fx.app, &mut context);
    let copy_entry =
        context.worktrees.iter().find(|w| canonical(Path::new(&w.path)) == copy).unwrap();
    assert!(copy_entry.stream.is_some());
    assert!(copy_entry.default_gap.is_none());
    let primary = context.worktrees.iter().find(|w| w.is_primary).unwrap();
    assert_eq!(primary.default_gap.as_ref().map(|g| g.behind), Some(1));

    let active = crate::worktree::active_entry_decorated(&fx.app, &copy).unwrap();
    assert!(active.default_gap.is_none());
    let active = crate::worktree::active_entry_decorated(&fx.app, &fx.root()).unwrap();
    assert_eq!(active.default_gap.map(|g| g.behind), Some(1));
}

// WTC-FR-BURL: with a primary remote but no remote-tracking ref of the default
// branch, no gap is given.
#[test]
fn the_listing_gives_no_gap_while_the_default_ref_is_absent() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let repo = fx.repo();
    repo.find_reference("refs/remotes/origin/HEAD").unwrap().delete().unwrap();
    repo.find_reference(&format!("refs/remotes/origin/{default}")).unwrap().delete().unwrap();

    let context = crate::worktree::context_for(&fx.root()).unwrap();

    assert!(context.worktrees.iter().all(|w| w.default_gap.is_none()));
    assert!(context.branches.iter().all(|b| b.default_gap.is_none()));
}

// GTC-FR-QXHP: the read writes nothing.
#[test]
fn the_read_writes_nothing() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    local_commit(&fx, &[("c.md", "local\n")], "local work");
    default_commit(&fx, &default, &[("b.md", "1\n")], "upstream");
    let before = refs_of(&fx);

    read_default_branch_update(&fx.app, &root_path(&fx)).unwrap();

    assert_eq!(refs_of(&fx), before);
    assert_eq!(read(&fx, "b.md"), "");
}

// GTC-FR-LLEC: a commit both the upstream and the default ref hold is no own
// commit, so it does not refuse the rebase.
#[test]
fn a_commit_the_default_branch_also_holds_does_not_refuse_the_rebase() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    publish_feature(&fx, head_of(&fx));
    default_commit(&fx, &default, &[("b.md", "1\n")], "upstream");
    local_commit(&fx, &[("c.md", "local\n")], "local work");

    let shown = read_default_branch_update(&fx.app, &root_path(&fx)).unwrap();

    assert!(shown.rebase_allowed);
}

// GTC-FR-AKAP: the update refuses as the read does, and reports no active
// worktree for a path it refused.
#[test]
fn the_update_refuses_a_path_that_is_no_worktree() {
    let fx = Fixture::new();
    let default = on_feature(&fx);
    let local = head_of(&fx);
    let tip = default_commit(&fx, &default, &[("b.md", "1\n")], "upstream");
    let elsewhere = tempfile::TempDir::new().unwrap();

    let (outcome, is_active) =
        update(&fx, &elsewhere.path().to_string_lossy(), PullStrategy::Merge, local, tip);

    assert_eq!(outcome.error.as_deref(), Some(ERR_UNKNOWN_WORKTREE));
    assert!(!is_active);
}

// GRD-FR-PLSB: the source reaches the frontend as `default_branch`.
#[test]
fn the_pull_source_serialises_snake_case() {
    assert_eq!(
        serde_json::to_value(crate::graduation::PullSource::DefaultBranch).unwrap(),
        serde_json::json!("default_branch")
    );
}
