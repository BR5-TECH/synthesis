//! The restart of a merge on the current tips, and the work it carries
//! (`GRD-graduation.md` GRD-FR-KCZW, GRD-FR-BHHZ, GRD-FR-PZPW, GRD-FR-YQXE,
//! GRD-FR-LXXH).

use super::merge_carry::restart_in;
use super::merge_support::*;
use super::*;

const RUN: &str = "gcarry1";

/// A stream in conflict, the merge data of its run, and the run's work.
struct Case {
    stream: WorkStream,
    data: crate::graduation::GraduationMergeData,
}

fn data_of(fx: &Fixture, stream: WorkStream) -> Case {
    let snapshot = capture_snapshot(fx, &stream, RUN);
    let data = merge_data_for(fx, &stream, &snapshot, StreamMergePublication::Uncommitted);
    Case { stream, data }
}

/// `README.md`, `both-new.txt` and `gone.txt` in conflict, each one settled.
fn settled_case(fx: &Fixture) -> (Case, git2::Oid) {
    let case = data_of(fx, stream_with_three_conflicts(fx));
    let tree = work(
        fx,
        &case,
        &[
            ("README.md", Some("settled readme\n")),
            ("both-new.txt", Some("settled new\n")),
            ("gone.txt", None),
        ],
    );
    (case, tree)
}

/// What the merge worktree holds after `edits` over the snapshot of the run.
fn work(fx: &Fixture, case: &Case, edits: &[(&str, Option<&str>)]) -> git2::Oid {
    let snapshot = git2::Oid::from_str(&case.data.snapshot_commit).unwrap();
    settled_tree(&fx.repo(), snapshot, edits)
}

fn carried(fx: &Fixture, case: &Case, settled: git2::Oid) -> CarriedMerge {
    match restart_in(&fx.repo(), RUN, &case.data, settled).expect("the merge restarted") {
        MergeRestarted::Carried(carried) => *carried,
        other => panic!("expected a carried merge, got {other:?}"),
    }
}

fn held(fx: &Fixture, commit: &str, path: &str) -> Option<String> {
    blob_text(&fx.repo(), git2::Oid::from_str(commit).unwrap(), path)
}

const LINES: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\neleven\ntwelve\n";

/// A stream and a base branch that both changed the first line of `long.txt`.
fn long_conflict(fx: &Fixture) -> Case {
    commit_file(&fx.repo(), "long.txt", LINES, "add long");
    let stream = fx.create("long", None).expect("created");
    let stream_side = LINES.replace("one\n", "one by the stream\n");
    commit_file(&stream_repo(&stream), "long.txt", &stream_side, "stream long");
    commit_file(&fx.repo(), "long.txt", &LINES.replace("one\n", "one by the base\n"), "base long");
    data_of(fx, stream)
}

// GRD-FR-KCZW, GRD-FR-BHHZ, GRD-FR-PZPW: the new snapshot is the merge of the
// current tips, the settled paths keep the work of the run, the new commit is
// in the carried tree, and the private ref keeps the old and the new snapshot.
// Neither branch and neither working copy changes.
#[test]
fn a_restart_keeps_the_settled_work_and_takes_the_new_commit() {
    let fx = Fixture::new();
    let (case, settled) = settled_case(&fx);
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");
    let base = tip_text(&fx.repo(), &case.stream.base_branch);
    let before = observe(&fx, &case.stream);

    let carried = carried(&fx, &case, settled);

    assert_eq!(carried.base_tip, base);
    assert_eq!(carried.stream_tip, case.data.stream_tip);
    assert!(carried.redo_paths.is_empty(), "{:?}", carried.redo_paths);
    assert_eq!(carried.unresolved_paths, case.data.unresolved_paths);
    let kept = |path: &str| held(&fx, &carried.carried_commit, path);
    assert_eq!(kept("README.md").as_deref(), Some("settled readme\n"));
    assert_eq!(kept("both-new.txt").as_deref(), Some("settled new\n"));
    assert_eq!(kept("gone.txt"), None);
    assert_eq!(kept("later.txt").as_deref(), Some("later\n"));

    let repo = fx.repo();
    let commit = |id: &str| repo.find_commit(git2::Oid::from_str(id).unwrap()).unwrap();
    let parents = |id: &str| commit(id).parent_ids().map(|p| p.to_string()).collect::<Vec<_>>();
    assert_eq!(parents(&carried.snapshot_commit), vec![base, case.data.stream_tip.clone()]);
    assert_eq!(
        parents(&carried.carried_commit),
        vec![carried.snapshot_commit.clone(), case.data.snapshot_commit.clone()]
    );
    let mut after = observe(&fx, &case.stream);
    let private = merge_snapshot::snapshot_ref(RUN);
    assert_eq!(
        after.refs.insert(private.clone(), before.refs[&private].clone()),
        Some(carried.carried_commit)
    );
    assert_eq!(after, before, "only the private ref changed");
}

// GRD-FR-KCZW: a stream branch that moved is pinned again on the same terms.
#[test]
fn a_restart_takes_a_commit_of_the_stream_branch() {
    let fx = Fixture::new();
    let (case, settled) = settled_case(&fx);
    commit_file(&stream_repo(&case.stream), "stream-later.txt", "more\n", "the stream moves");

    let carried = carried(&fx, &case, settled);

    assert_eq!(carried.stream_tip, tip_text(&fx.repo(), &case.stream.branch));
    assert_eq!(carried.base_tip, case.data.base_tip);
    assert_eq!(held(&fx, &carried.carried_commit, "stream-later.txt").as_deref(), Some("more\n"));
    assert_eq!(
        held(&fx, &carried.carried_commit, "README.md").as_deref(),
        Some("settled readme\n")
    );
}

// GRD-FR-BHHZ: a new commit on other lines of a settled file joins the work.
#[test]
fn a_new_commit_in_another_part_of_a_settled_file_joins_the_work() {
    let fx = Fixture::new();
    let case = long_conflict(&fx);
    let settled = work(&fx, &case, &[("long.txt", Some(&LINES.replace("one\n", "one by both\n")))]);
    let moved = LINES.replace("one\n", "one by the base\n").replace("eleven\n", "eleven anew\n");
    commit_file(&fx.repo(), "long.txt", &moved, "the base moves");

    let carried = carried(&fx, &case, settled);

    assert!(carried.redo_paths.is_empty(), "{:?}", carried.redo_paths);
    let expected = LINES.replace("one\n", "one by both\n").replace("eleven\n", "eleven anew\n");
    assert_eq!(held(&fx, &carried.carried_commit, "long.txt"), Some(expected));
}

// GRD-FR-BHHZ: a new conflict in another part of a settled file is marked, and
// the settled part stays settled.
#[test]
fn a_new_conflict_in_a_settled_file_keeps_the_settled_part() {
    let fx = Fixture::new();
    let case = long_conflict(&fx);
    let settled = work(&fx, &case, &[("long.txt", Some(&LINES.replace("one\n", "one by both\n")))]);
    let stream_side =
        LINES.replace("one\n", "one by the stream\n").replace("eleven\n", "eleven stream\n");
    commit_file(&stream_repo(&case.stream), "long.txt", &stream_side, "the stream moves");
    let base_side =
        LINES.replace("one\n", "one by the base\n").replace("eleven\n", "eleven base\n");
    commit_file(&fx.repo(), "long.txt", &base_side, "the base moves");

    let carried = carried(&fx, &case, settled);

    let text = held(&fx, &carried.carried_commit, "long.txt").expect("long.txt");
    assert!(text.starts_with("one by both\ntwo\n"), "{text}");
    assert_eq!(text.matches("<<<<<<< ").count(), 1, "{text}");
    assert!(text.contains("eleven base\n") && text.contains("eleven stream\n"), "{text}");
    assert_eq!(carried.unresolved_paths, vec!["long.txt".to_string()]);
}

// GRD-FR-BHHZ: a path whose work and whose new commit cannot join is a redo
// path. It stands as the new snapshot holds it, and the other paths keep the
// work.
#[test]
fn a_path_that_cannot_join_is_done_again_and_the_others_keep_the_work() {
    let fx = Fixture::new();
    let (case, settled) = settled_case(&fx);
    commit_file(&fx.repo(), "README.md", "base side, again\n", "the base moves");

    let carried = carried(&fx, &case, settled);

    assert_eq!(carried.redo_paths, vec!["README.md".to_string()]);
    let readme = held(&fx, &carried.carried_commit, "README.md");
    assert_eq!(readme, held(&fx, &carried.snapshot_commit, "README.md"));
    assert!(readme
        .as_deref()
        .is_some_and(|text| text.contains("base side, again\n") && text.contains("<<<<<<< ")));
    assert_eq!(
        held(&fx, &carried.carried_commit, "both-new.txt").as_deref(),
        Some("settled new\n")
    );
}

// GRD-FR-BHHZ: a path outside the conflicts that the run changed and a branch
// deleted is a redo path, and the deletion of the branch stands.
#[test]
fn a_path_the_run_changed_and_a_branch_deleted_is_a_redo_path() {
    let fx = Fixture::new();
    let (case, _) = settled_case(&fx);
    let settled = work(&fx, &case, &[("base-only.txt", Some("changed by the run\n"))]);
    delete_file(&fx.repo(), "base-only.txt", "the base deletes it");

    let carried = carried(&fx, &case, settled);

    assert_eq!(carried.redo_paths, vec!["base-only.txt".to_string()]);
    assert_eq!(held(&fx, &carried.carried_commit, "base-only.txt"), None);
}

// GRD-FR-BHHZ: a file the run changed and a branch replaced with a directory is a
// redo path, and the files of the directory stand in the carried tree.
#[test]
fn a_file_the_run_changed_that_became_a_directory_is_done_again() {
    let fx = Fixture::new();
    let (case, _) = settled_case(&fx);
    let settled = work(&fx, &case, &[("base-only.txt", Some("changed by the run\n"))]);
    delete_file(&fx.repo(), "base-only.txt", "the base deletes the file");
    commit_file(&fx.repo(), "base-only.txt/inner.txt", "inner\n", "the base adds a directory");

    let carried = carried(&fx, &case, settled);

    assert!(carried.redo_paths.iter().any(|path| path.starts_with("base-only.txt")));
    assert_eq!(
        held(&fx, &carried.carried_commit, "base-only.txt/inner.txt").as_deref(),
        Some("inner\n")
    );
}

// GRD-FR-BHHZ: the run and a branch can give one name to a file and to a
// directory. The branch's side stands, and each path that lost work is named.
#[test]
fn a_file_and_a_directory_of_one_name_leave_the_branch_side_and_redo_paths() {
    let fx = Fixture::new();
    let (case, _) = settled_case(&fx);
    let run_file = work(&fx, &case, &[("clash", Some("a file of the run\n"))]);
    commit_file(&fx.repo(), "clash/inner.txt", "of the base\n", "the base adds a directory");
    let first = carried(&fx, &case, run_file);
    assert!(first.redo_paths.iter().any(|path| path.starts_with("clash")), "{first:?}");
    assert_eq!(
        held(&fx, &first.carried_commit, "clash/inner.txt").as_deref(),
        Some("of the base\n")
    );

    let fx = Fixture::new();
    let (case, _) = settled_case(&fx);
    let repo = fx.repo();
    let snapshot = git2::Oid::from_str(&case.data.snapshot_commit).unwrap();
    let base = repo.find_commit(snapshot).unwrap().tree().unwrap();
    let blob = repo.blob(b"of the run\n").unwrap();
    let mut builder = git2::build::TreeUpdateBuilder::new();
    builder.upsert("clash/inner.txt", blob, git2::FileMode::Blob);
    let run_directory = builder.create_updated(&repo, &base).unwrap();
    commit_file(&repo, "clash", "a file of the base\n", "the base adds a file");
    let second = carried(&fx, &case, run_directory);
    assert_eq!(held(&fx, &second.carried_commit, "clash").as_deref(), Some("a file of the base\n"));
    assert!(second.redo_paths.contains(&"clash/inner.txt".to_string()), "{second:?}");
}

// GRD-FR-KCZW, GRD-FR-BHHZ: a branch that is rewritten and not advanced is pinned
// at its new tip. The commit it dropped does not come back.
#[test]
fn a_branch_that_dropped_a_commit_does_not_get_it_back() {
    let fx = Fixture::new();
    let (case, settled) = settled_case(&fx);
    let repo = fx.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    // The last base commit added `base-only.txt`.
    repo.reset(head.parent(0).unwrap().as_object(), git2::ResetType::Hard, None).unwrap();
    commit_file(&repo, "instead.txt", "instead\n", "another commit in its place");

    let carried = carried(&fx, &case, settled);

    assert_eq!(held(&fx, &carried.carried_commit, "base-only.txt"), None);
    assert_eq!(held(&fx, &carried.carried_commit, "instead.txt").as_deref(), Some("instead\n"));
    assert_eq!(
        held(&fx, &carried.carried_commit, "README.md").as_deref(),
        Some("settled readme\n")
    );
}

// GRD-FR-BHHZ: a file the run added stays, and a binary file that both the run
// and a branch changed is a redo path that holds the bytes of the branch.
#[test]
fn an_added_file_stays_and_a_binary_path_is_done_again() {
    let fx = Fixture::new();
    commit_file(&fx.repo(), "image.bin", "\0seed", "add image");
    let (case, _) = settled_case(&fx);
    let settled = work(
        &fx,
        &case,
        &[("image.bin", Some("\0by the run")), ("helper.txt", Some("the run's own\n"))],
    );
    commit_file(&fx.repo(), "image.bin", "\0by the base", "the base moves");

    let carried = carried(&fx, &case, settled);

    assert_eq!(carried.redo_paths, vec!["image.bin".to_string()]);
    assert_eq!(held(&fx, &carried.carried_commit, "image.bin").as_deref(), Some("\0by the base"));
    assert_eq!(
        held(&fx, &carried.carried_commit, "helper.txt").as_deref(),
        Some("the run's own\n")
    );
}

// GRD-FR-BHHZ: work that is not finished is carried too, with its markers.
#[test]
fn a_path_that_is_not_settled_yet_keeps_its_markers() {
    let fx = Fixture::new();
    let (case, _) = settled_case(&fx);
    let settled = work(&fx, &case, &[("README.md", Some("settled readme\n"))]);
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");

    let carried = carried(&fx, &case, settled);

    assert_eq!(
        held(&fx, &carried.carried_commit, "README.md").as_deref(),
        Some("settled readme\n")
    );
    let both = held(&fx, &carried.carried_commit, "both-new.txt").expect("both-new.txt");
    assert!(both.contains("<<<<<<< "), "{both}");
    assert!(carried.redo_paths.is_empty());
}

// GRD-FR-YQXE: a base branch that holds the stream tip leaves nothing to merge,
// and no ref changes.
#[test]
fn a_base_that_holds_the_stream_already_has_nothing_to_merge() {
    let fx = Fixture::new();
    let (case, settled) = settled_case(&fx);
    let repo = fx.repo();
    let base = repo.head().unwrap().peel_to_commit().unwrap();
    let stream = repo.find_commit(tip_of(&repo, &case.stream.branch)).unwrap();
    let signature = repo.signature().unwrap();
    repo.commit(
        Some("HEAD"),
        &signature,
        &signature,
        "merged by hand",
        &base.tree().unwrap(),
        &[&base, &stream],
    )
    .unwrap();
    let before = observe(&fx, &case.stream);

    let answer = restart_in(&repo, RUN, &case.data, settled).expect("answered");

    assert_eq!(answer, MergeRestarted::AlreadyMerged);
    assert_eq!(observe(&fx, &case.stream), before);
}

// GRD-FR-LXXH: a branch that is gone, and a conflict that has no text, are each
// told by their own cause, and the ref stays on the old snapshot.
#[test]
fn a_missing_branch_and_a_conflict_without_text_refuse_the_restart() {
    let fx = Fixture::new();
    let (case, settled) = settled_case(&fx);
    let repo = fx.repo();
    let ref_now =
        || repo.find_reference(&merge_snapshot::snapshot_ref(RUN)).unwrap().target().unwrap();
    let kept = ref_now();
    let mut gone = case.data.clone();
    gone.stream_branch = "synthesis/stream/gone".into();
    assert_eq!(restart_in(&repo, RUN, &gone, settled), Err(MergeRestartFailure::BranchUnreadable));

    #[cfg(unix)]
    {
        std::fs::remove_file(fx.root().join("README.md")).unwrap();
        std::os::unix::fs::symlink("base-only.txt", fx.root().join("README.md")).unwrap();
        commit_all(&repo, "the base makes a link");
        assert_eq!(
            restart_in(&repo, RUN, &case.data, settled),
            Err(MergeRestartFailure::UnsupportedConflict)
        );
    }
    assert_eq!(ref_now(), kept);
}

// GRD-FR-LXXH: a tree Git cannot read is a failure that Continue can try again.
#[test]
fn a_tree_that_cannot_be_read_is_a_failure() {
    let fx = Fixture::new();
    let (case, _) = settled_case(&fx);
    commit_file(&fx.repo(), "later.txt", "later\n", "the base moves");
    let missing = git2::Oid::from_str(&"1".repeat(40)).unwrap();

    let refused = restart_in(&fx.repo(), RUN, &case.data, missing);

    assert!(matches!(refused, Err(MergeRestartFailure::Failed(_))), "{refused:?}");
}

// GRD-FR-KCZW, GRD-FR-PLSB: a pull run pins its local branch again and keeps the
// source tip it was started with, which names no local branch.
#[test]
fn a_pull_run_restarts_on_its_local_branch_and_keeps_its_source_tip() {
    let fx = Fixture::new();
    let (mut case, settled) = settled_case(&fx);
    let stream_tip = case.data.stream_tip.clone();
    case.data.pull = Some(crate::graduation::PullMergeSubject {
        branch: case.stream.base_branch.clone(),
        upstream: "origin/main".into(),
        source: crate::graduation::PullSource::Upstream,
        worktree_path: fx.root().to_string_lossy().into_owned(),
        strategy: crate::git::PullStrategy::Merge,
    });
    case.data.stream_branch = "origin/main".into();
    commit_file(&fx.repo(), "later.txt", "later\n", "the local branch moves");

    let carried = carried(&fx, &case, settled);

    assert_eq!(carried.stream_tip, stream_tip);
    assert_eq!(carried.base_tip, tip_text(&fx.repo(), &case.stream.base_branch));
}
