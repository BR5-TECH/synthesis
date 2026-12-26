//! A pull run over conflicts, and what the restart scenarios share: the work
//! that settles the conflicts, a run at rest on its questions, and reads of the
//! live branch.
//!
//! The run is handed off as `reconcile_pull` hands one off (`GTC-git.md`
//! GTC-FR-EGIP), so its local branch is the base and its upstream is the source.

use std::collections::BTreeMap;

use super::git_support::commit_file;
use super::*;
use crate::git::{PullStrategy, RECONCILE_HANDED_TO_RUN};

/// The two sides of the pull.
pub(super) struct Pulled {
    /// The project's own branch, which the pull lands on.
    pub branch: String,
    /// The pinned tip of the upstream.
    pub source_tip: String,
}

/// A local branch and its upstream in conflict over three paths, with one clean
/// change on each side.
///
/// - `README.md`: both sides changed the same line.
/// - `gone.txt`: the upstream deleted it and the local branch changed it.
/// - `both-new.txt`: both sides added it with different content.
/// - `source-only.txt` and `base-only.txt`: Git merges them alone.
fn diverged(fx: &Fixture) -> (Pulled, git2::Oid) {
    commit_file(&fx.repo(), "gone.txt", "to be removed\nline two\n", "add gone");
    let repo = fx.repo();
    let head = repo.head().expect("a branch head");
    let branch = head.shorthand().expect("a branch").to_string();
    let base = head.peel_to_commit().expect("a commit");

    repo.remote("origin", "file:///nowhere/synthesis-restart-test").expect("a remote");
    let mut config = repo.config().expect("config");
    config.set_str(&format!("branch.{branch}.remote"), "origin").expect("remote");
    config.set_str(&format!("branch.{branch}.merge"), &format!("refs/heads/{branch}")).unwrap();

    let mut tree = repo.treebuilder(Some(&base.tree().expect("a tree"))).expect("a builder");
    for (path, content) in [
        ("README.md", "source side\n"),
        ("both-new.txt", "source new\n"),
        ("source-only.txt", "kept\n"),
    ] {
        let blob = repo.blob(content.as_bytes()).expect("a blob");
        tree.insert(path, blob, 0o100644).expect("an entry");
    }
    tree.remove("gone.txt").expect("removed");
    let tree = repo.find_tree(tree.write().expect("a tree")).expect("a tree");
    let signature = repo.signature().expect("signature");
    let source = repo
        .commit(None, &signature, &signature, "upstream work", &tree, &[&base])
        .expect("the upstream commit");
    repo.reference(&format!("refs/remotes/origin/{branch}"), source, true, "fetch")
        .expect("the remote-tracking ref");

    commit_file(&repo, "README.md", "base side\n", "base readme");
    commit_file(&repo, "gone.txt", "changed by the base\nline two\n", "base gone");
    commit_file(&repo, "both-new.txt", "base new\n", "base new");
    commit_file(&repo, "base-only.txt", "from the base\n", "base only");
    let local = repo.head().unwrap().peel_to_commit().unwrap().id();
    (Pulled { branch, source_tip: source.to_string() }, local)
}

/// A queued pull run over the three conflicts. The queue is not offered a start:
/// a test drives the run with the agent scripted.
pub(super) fn merge_run(fx: &Fixture) -> (Pulled, GraduationRun) {
    fx.allow_execution();
    let (pulled, local) = diverged(fx);
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let answer = crate::streams::reconcile_pull_blocking(
        &fx.app,
        PullStrategy::Merge,
        &local.to_string(),
        &pulled.source_tip,
    );
    fx.app.state::<GraduationState>().set_loop_enabled(true);
    assert_eq!(answer.state, RECONCILE_HANDED_TO_RUN, "{answer:?}");
    let run = fx.reload(&answer.run_id.expect("the pull run"));
    (pulled, run)
}

pub(super) fn settling() -> Turn {
    Turn::work()
        .writing("README.md", "settled readme\n")
        .writing("both-new.txt", "settled new\n")
        .writing("gone.txt", "kept\n")
}

/// A run at rest on its questions, with all three conflicts settled.
pub(super) fn resting_with_work(fx: &Fixture) -> (Pulled, GraduationRun) {
    let (pulled, run) = merge_run(fx);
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
    (pulled, paused)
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
        None,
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

/// The parents of the local branch's head.
pub(super) fn head_parents(fx: &Fixture) -> Vec<String> {
    let repo = fx.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    head.parent_ids().map(|id| id.to_string()).collect()
}

/// Every live reference and every file of the project's worktree. The private
/// ref and the scratch branch of the run are its own.
pub(super) fn live(fx: &Fixture) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let repo = fx.repo();
    let mut refs = BTreeMap::new();
    for reference in repo.references().expect("references").flatten() {
        let name = reference.name().unwrap_or_default().to_string();
        if name.starts_with("refs/synthesis/") || name.contains("merge-run") {
            continue;
        }
        let target =
            reference.peel_to_commit().map(|commit| commit.id().to_string()).unwrap_or_default();
        refs.insert(name, target);
    }
    // The store of the fixture stands in the same folder, and the answer of the
    // author is a line of its decision record.
    let mut tree = tree_under(&fx.root());
    tree.retain(|path, _| !path.starts_with("comments/"));
    (refs, tree)
}

/// The run that holds the project's worktree, where one does.
pub(super) fn holder(fx: &Fixture) -> bool {
    let path = crate::worktree::active_entry_for(&fx.root()).expect("the worktree").path;
    crate::graduation::live_run_on_worktree(&fx.app, &path).is_some()
}
