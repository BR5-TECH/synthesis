//! An update from the default branch that Git cannot settle, from the hand-off
//! to its apply (`../../../../../specifications/core/GTC-git.md` GTC-FR-JVJT,
//! GTC-FR-USMQ, and `GRD-graduation.md` GRD-FR-PLSB, GRD-FR-VCTH).
//!
//! The project's primary worktree holds `feature`, which rewrote `pull.md`. The
//! remote default branch rewrote it too, so `update_from_default_branch` hands
//! the conflict to a pull run whose source is the default branch.

use tauri::Manager;

use super::merge_arrange::commit_file;
use super::pull_journeys::{a_pull, settling};
use super::scenario::{Outcome, TurnScript as Script};
use crate::git::{PullStrategy, RECONCILE_HANDED_TO_RUN};
use crate::graduation::{GraduationRunState, PullSource};

const FEATURE: &str = "feature";

impl Outcome {
    /// GTC-FR-USMQ / GTC-FR-JVJT: `feature` and the remote default branch both
    /// rewrote `pull.md`, and the author asks for an update by `strategy`.
    pub(crate) fn updating_a_conflict_from_main(mut self, strategy: PullStrategy) -> Self {
        let repo = self.fx.repo();
        let default = repo.head().unwrap().shorthand().unwrap().to_string();
        let base = commit_file(&repo, "pull.md", "base\n");
        repo.remote("origin", "file:///nowhere/synthesis-update-e2e").expect("a remote");
        let parent = repo.find_commit(base).expect("the base commit");
        let mut builder =
            repo.treebuilder(Some(&parent.tree().expect("a tree"))).expect("a builder");
        let blob = repo.blob(b"main side\n").expect("a blob");
        builder.insert("pull.md", blob, 0o100644).expect("an entry");
        let tree = repo.find_tree(builder.write().expect("a tree")).expect("a tree");
        let signature = git2::Signature::now("Main", "main@example.com").expect("a signature");
        let remote = repo
            .commit(None, &signature, &signature, "Main work", &tree, &[&parent])
            .expect("the default branch commit");
        let default_ref = format!("refs/remotes/origin/{default}");
        repo.reference(&default_ref, remote, true, "fetch").expect("the default ref");
        repo.reference_symbolic("refs/remotes/origin/HEAD", &default_ref, true, "fetch")
            .expect("the remote HEAD");
        repo.branch(FEATURE, &parent, false).expect("the feature branch");
        repo.set_head(&format!("refs/heads/{FEATURE}")).expect("feature is out");
        let local = commit_file(&repo, "pull.md", "feature side\n");

        let root = self.fx.root();
        let (answer, is_active) = crate::streams::update_from_default_branch_blocking(
            &self.fx.app,
            &root.to_string_lossy(),
            strategy,
            &local.to_string(),
            &remote.to_string(),
        );
        self.offered =
            self.fx.app.state::<crate::graduation::driver::drive::SpawnTripwire>().take();
        assert!(is_active);
        assert_eq!(answer.state, RECONCILE_HANDED_TO_RUN, "[{}] {answer:?}", self.name);
        assert_eq!(
            answer.run_title.as_deref(),
            Some(format!("Update {FEATURE} from {default}").as_str())
        );
        let run_id = answer.run_id.expect("the pull run");
        self.ctx = self.ctx.for_run(&run_id, "", &root);
        self.run = self.fx.reload(&run_id);
        self.tips_before = Some((Some(remote.to_string()), local.to_string()));

        // GRD-FR-PLSB: the run records its source, and nothing was written.
        let merge = self.run.merge.as_ref().expect("merge data");
        let pull = merge.pull.as_ref().expect("a pull subject");
        assert_eq!(pull.source, PullSource::DefaultBranch);
        assert_eq!(pull.upstream, format!("origin/{default}"));
        assert_eq!(pull.branch, FEATURE);
        assert_eq!(merge.stream_branch, format!("origin/{default}"));
        assert_eq!(self.run.state, GraduationRunState::Queued);
        let repo = self.fx.repo();
        let head = repo.head().and_then(|h| h.peel_to_commit()).expect("a head");
        assert_eq!(head.id(), local, "[{}] nothing reached the branch", self.name);
        self
    }
}

// GTC-FR-JVJT, GTC-FR-USMQ, GRD-FR-PLSB, GRD-FR-VCTH: a conflict with the
// default branch becomes a queued pull run titled as an update, and nothing is
// written until it applies.
#[test]
fn an_update_git_cannot_settle_is_handed_to_a_queued_update_run() {
    a_pull("update hand-off")
        .run()
        .updating_a_conflict_from_main(PullStrategy::Merge)
        .expect_project_file("pull.md", "feature side\n");
}

// GTC-FR-JVJT, GRD-FR-PAPX: the update run settles the conflict and lands one
// merge commit of the default ref into the branch.
#[test]
fn an_update_run_lands_one_merge_commit_from_the_default_branch() {
    a_pull("update run, merge")
        .run()
        .updating_a_conflict_from_main(PullStrategy::Merge)
        .driving_the_merge(vec![settling(), Script::answers_ready("Both sides stand.")])
        .expect_state(GraduationRunState::Completed)
        .expect_merge_result("commit", true, &["pull.md"])
        .expect_the_pull_merged()
        .expect_project_file("pull.md", "both sides\n");
}
