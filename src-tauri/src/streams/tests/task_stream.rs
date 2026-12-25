//! WKS-FR-QJUL, WKS-FR-DVLB, WKS-FR-ZKRD: the base of a task stream of the Factory, against a
//! remote on this disk.

use super::pull_support::{branch_of, commit_on, head_of, local_commit};
use super::*;

/// The fixture with a bare remote that its branch tracks, and the state that a
/// fetch reads, each where the application holds it.
fn with_remote() -> (Fixture, TempDir) {
    let fx = Fixture::scoped();
    fx.app.manage(crate::global_settings::GlobalSettingsStore::default());
    fx.app.manage(crate::github_tokens::GithubTokens::default());
    let remote = TempDir::new().expect("remote dir");
    git2::Repository::init_bare(remote.path()).unwrap();
    let repo = fx.repo();
    let branch = branch_of(&fx);
    let spec = format!("refs/heads/{branch}:refs/heads/{branch}");
    let url = remote.path().to_str().unwrap();
    repo.remote("origin", url).unwrap().push(&[&spec], None).unwrap();
    let tip = head_of(&fx);
    repo.reference(&format!("refs/remotes/origin/{branch}"), tip, true, "test").unwrap();
    let mut config = repo.config().unwrap();
    config.set_str(&format!("branch.{branch}.remote"), "origin").unwrap();
    config.set_str(&format!("branch.{branch}.merge"), &format!("refs/heads/{branch}")).unwrap();
    (fx, remote)
}

/// A commit that merged on the remote after the last fetch.
fn merge_on_remote(fx: &Fixture, remote: &TempDir) -> String {
    let bare = git2::Repository::open_bare(remote.path()).unwrap();
    let name = format!("refs/heads/{}", branch_of(fx));
    let parent = bare.find_reference(&name).unwrap().peel_to_commit().unwrap().id();
    let tip = commit_on(&bare, parent, &[("merged.md", "merged\n")], "merged task");
    bare.reference(&name, tip, true, "test").unwrap();
    tip.to_string()
}

// WKS-FR-QJUL: the stream starts from work that merged on the remote and that
// the author did not pull, and the branch of the author does not move. With nothing new on the remote it
// starts from the local head.
#[test]
fn a_task_stream_starts_from_the_newest_head_of_the_base_branch() {
    for (name, merged, local) in
        [("behind", true, false), ("ahead", false, true), ("equal", false, false)]
    {
        let (fx, remote) = with_remote();
        let upstream = merged.then(|| merge_on_remote(&fx, &remote));
        if local {
            local_commit(&fx, &[("mine.md", "mine\n")], "my commit");
        }
        let head = head_of(&fx).to_string();
        refresh_task_base(&fx.app);
        let stream = create_task_stream(&fx.app, "factory t1".into()).expect(name);
        assert_eq!(stream.base_branch, branch_of(&fx), "{name}");
        assert_eq!(stream.base_revision, upstream.clone().unwrap_or(head.clone()), "{name}");
        assert_eq!(Path::new(&stream.worktree_path).join("merged.md").is_file(), merged, "{name}");
        assert_eq!(head_of(&fx).to_string(), head, "{name}: the author's branch moved");
        assert!(stream.temporary, "{name}");
    }
}

// WKS-FR-DVLB: neither head holds all the work, so nothing is created.
#[test]
fn a_task_stream_of_a_diverged_base_is_refused() {
    let (fx, remote) = with_remote();
    merge_on_remote(&fx, &remote);
    local_commit(&fx, &[("mine.md", "mine\n")], "my commit");
    refresh_task_base(&fx.app);
    let branches = branch_names(&fx.repo());
    let refused = create_task_stream(&fx.app, "factory t1".into()).unwrap_err();
    assert_eq!(refused, "base_diverged");
    assert_eq!(branch_names(&fx.repo()), branches);
}

// WKS-FR-ZKRD: a remote that cannot be read, and a branch with no upstream, do
// not refuse the stream.
#[test]
fn a_task_stream_starts_without_a_remote_that_answers() {
    let (fx, remote) = with_remote();
    drop(remote);
    refresh_task_base(&fx.app);
    let stream = create_task_stream(&fx.app, "factory t1".into()).expect("created");
    assert_eq!(stream.base_revision, head_of(&fx).to_string());

    let alone = Fixture::new();
    refresh_task_base(&alone.app);
    let stream = create_task_stream(&alone.app, "factory t1".into()).expect("created");
    assert_eq!(stream.base_revision, head_of(&alone).to_string());
}
