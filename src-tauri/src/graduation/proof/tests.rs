//! The pure parts of the proof of delivery (`POD-proof-of-delivery.md`).

use super::publish::{page_url, pages_path, source_of, PagesRepository, PagesSource};
use super::*;

fn repo_with_seed(root: &Path) -> git2::Repository {
    let repo = git2::Repository::init(root).unwrap();
    {
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test Author").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();
        config.set_str("core.excludesFile", "").unwrap();
    }
    std::fs::write(root.join("README.md"), "seed\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("README.md")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = repo.signature().unwrap();
    repo.commit(Some("HEAD"), &signature, &signature, "seed", &tree, &[]).unwrap();
    drop(tree);
    repo
}

// POD-FR-IRCO: a page is HTML when it starts with an HTML document type or an
// `html` element, after white space and a byte order mark.
#[test]
fn a_page_starts_with_a_document_type_or_an_html_element() {
    for page in [
        "<!DOCTYPE html><html></html>",
        "<!doctype HTML>\n<p>x</p>",
        "\n\t <html lang=\"en\"></html>",
        "\u{feff}<!DOCTYPE html>",
        "<HTML>",
    ] {
        assert!(is_html(page.as_bytes()), "{page:?}");
    }
    for page in ["", "Hello", "<head></head>", "<htmlx>", "<!DOCTYPE svg>", "# Title\n<html>"] {
        assert!(!is_html(page.as_bytes()), "{page:?}");
    }
}

// POD-FR-LWJV: the step applies to a draft run, a direct run, and an apply
// run, and not to a propose run or a rework run.
#[test]
fn the_step_applies_to_draft_direct_and_apply_runs() {
    let mut run = GraduationRun::new_for_test("g1", "d1", "2026-12-01T09:00:00Z");
    assert!(applies_to(&run));
    run.openspec = Some(RunOpenSpec::of_phase(PHASE_APPLY, "add-panel"));
    assert!(applies_to(&run));
    run.openspec = Some(RunOpenSpec::of_phase(PHASE_REWORK, "add-panel"));
    assert!(!applies_to(&run));
    run.openspec = Some(RunOpenSpec::of_phase("propose", "add-panel"));
    assert!(!applies_to(&run));
}

// POD-FR-NJGC, POD-FR-JZRN: the output path and the commit message.
#[test]
fn the_page_path_and_message_name_the_run() {
    let run = GraduationRun::new_for_test("g9", "Empty state", "2026-12-01T09:00:00Z");
    assert_eq!(proof_path(&run.id), ".synthesis/proofs/g9.html");
    assert_eq!(proof_message(&run), "Proof of delivery: Empty state");
}

// POD-FR-JZRN: the page is committed alone, every other change is put back,
// and the index follows the commit.
#[test]
fn the_page_is_committed_alone_after_the_other_changes_are_discarded() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let repo = repo_with_seed(&root);
    let page = ".synthesis/proofs/g1.html";
    std::fs::create_dir_all(root.join(".synthesis/proofs")).unwrap();
    std::fs::write(root.join(page), "<!DOCTYPE html>").unwrap();
    std::fs::write(root.join("README.md"), "changed\n").unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/stray.rs"), "x").unwrap();

    let discarded = git::discard_except(&root, Some(page), &Default::default()).unwrap();
    assert_eq!(discarded, 2);
    assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), "seed\n");
    assert!(!root.join("src/stray.rs").exists());
    assert!(root.join(page).exists());

    let commit = git::commit_page(&root, page, b"<!DOCTYPE html>", "Proof of delivery: x").unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.id().to_string(), commit);
    assert_eq!(head.message(), Ok("Proof of delivery: x"));
    let statuses = repo.statuses(None).unwrap();
    assert!(statuses.iter().all(|e| e.status().is_empty()), "the working copy is clean");
    assert_eq!(git::read_page(&root, &commit, page).unwrap(), b"<!DOCTYPE html>");

    // The same page again makes no commit.
    let again = git::commit_page(&root, page, b"<!DOCTYPE html>", "Proof of delivery: x").unwrap();
    assert_eq!(again, commit);
    // With nothing to keep, the page goes too.
    std::fs::write(root.join("new.txt"), "n").unwrap();
    assert_eq!(git::discard_except(&root, None, &Default::default()).unwrap(), 1);
    assert!(!root.join("new.txt").exists());
}

// POD-FR-DSXH, POD-FR-PPPU: the path of the page on the Pages branch, the URL
// of the page, and the source GitHub reports.
#[test]
fn the_pages_path_and_url_follow_the_source() {
    assert_eq!(pages_path("/", "g1"), "proofs/g1.html");
    assert_eq!(pages_path("/docs", "g1"), "docs/proofs/g1.html");
    let target =
        PagesRepository { host: "github.com".into(), owner: "Acme".into(), repo: "tool".into() };
    let source = PagesSource { branch: "gh-pages".into(), folder: "/".into(), html_url: None };
    assert_eq!(page_url(&source, &target, "g1"), "https://acme.github.io/tool/proofs/g1.html");
    let value = serde_json::json!({
        "html_url": "https://docs.acme.dev/",
        "source": { "branch": "main", "path": "/docs" },
    });
    let read = source_of(&value).unwrap();
    assert_eq!(read.branch, "main");
    assert_eq!(read.folder, "/docs");
    assert_eq!(page_url(&read, &target, "g2"), "https://docs.acme.dev/proofs/g2.html");
    assert_eq!(source_of(&serde_json::json!({})), None);
}

// POD-FR-JZRN: the paths that differed before the turn, such as the work of
// the author in a direct run's worktree, are kept; a staged change of the turn
// is put back in the index too, and a path is never read as a pattern.
#[test]
fn the_changes_from_before_the_turn_are_kept() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let repo = repo_with_seed(&root);
    std::fs::write(root.join("author.md"), "mine").unwrap();
    std::fs::write(root.join("README.md"), "the author's edit\n").unwrap();
    let before = git::dirty_paths(&root).unwrap();
    assert_eq!(before.len(), 2);

    std::fs::write(root.join("a[1].txt"), "turn").unwrap();
    std::fs::write(root.join("a1.txt"), "turn").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("a1.txt")).unwrap();
    index.write().unwrap();

    assert_eq!(git::discard_except(&root, None, &before).unwrap(), 2);
    assert_eq!(std::fs::read_to_string(root.join("author.md")).unwrap(), "mine");
    assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), "the author's edit\n");
    assert!(!root.join("a[1].txt").exists() && !root.join("a1.txt").exists());
    let mut index = repo.index().unwrap();
    index.read(true).unwrap();
    assert!(index.get_path(Path::new("a1.txt"), 0).is_none(), "the staged path is unstaged");
}

/// The merge data of a merge run, or of a pull run where `pull` is given.
fn merge_data(pull: Option<PullMergeSubject>) -> GraduationMergeData {
    GraduationMergeData {
        name: "Merge editor".into(),
        stream_branch: "synthesis/stream/editor".into(),
        base_branch: "main".into(),
        base_tip: "b".repeat(40),
        stream_tip: "c".repeat(40),
        merge_base: "a".repeat(40),
        snapshot_commit: "d".repeat(40),
        publication: crate::streams::StreamMergePublication::Uncommitted,
        changed_paths: Vec::new(),
        unresolved_paths: Vec::new(),
        conflicts: Vec::new(),
        restarts: Vec::new(),
        carried_commit: None,
        result: None,
        pull,
        openspec_gate: false,
    }
}

// POD-FR-LWJV: the step does not apply to a merge run, a pull run, or a PR
// summary run, also where the run carries an OpenSpec apply phase.
#[test]
fn the_step_does_not_apply_to_merge_pull_and_pr_summary_runs() {
    let base = GraduationRun::new_for_test("g1", "d1", "2026-12-01T09:00:00Z");

    let mut merge = base.clone();
    merge.merge = Some(merge_data(None));
    assert!(merge.is_merge() && !merge.is_pull());
    assert!(!applies_to(&merge), "a merge run");

    let mut pull = base.clone();
    pull.merge = Some(merge_data(Some(PullMergeSubject {
        branch: "main".into(),
        upstream: "origin/main".into(),
        source: PullSource::Upstream,
        worktree_path: "/tmp/w".into(),
        strategy: crate::git::PullStrategy::Merge,
    })));
    assert!(pull.is_pull());
    assert!(!applies_to(&pull), "a pull run");

    let mut summary = base.clone();
    summary.pr_summary = Some(PrSummaryData {
        name: pr_summary_title("feature"),
        head: "feature".into(),
        base: "main".into(),
        mode: PrSummaryMode::Diff,
        head_tip: None,
        merge_base: None,
        inputs: Vec::new(),
        result: None,
    });
    assert!(summary.is_pr_summary());
    assert!(!applies_to(&summary), "a PR summary run");

    // The kind of the run decides before the OpenSpec phase does.
    for mut run in [merge, pull, summary] {
        run.openspec = Some(RunOpenSpec::of_phase(PHASE_APPLY, "add-panel"));
        assert!(!applies_to(&run), "{:?}", run.merge.is_some());
    }
    assert!(applies_to(&base), "a draft run");
}

/// Commit `content` at `path` on top of the head of `repo`.
fn commit_file(repo: &git2::Repository, path: &str, content: &str) {
    let root = repo.workdir().unwrap().to_path_buf();
    std::fs::write(root.join(path), content).unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new(path)).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = repo.signature().unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    repo.commit(Some("HEAD"), &signature, &signature, "add", &tree, &[&head]).unwrap();
}

// POD-FR-JZRN, GRD-FR-VAUE, GRD-FR-RFRU: in a direct run the worktree is the
// author's. The commit of the page holds the page alone, and the commit
// leaves each change that the author staged staged, and each change that the
// author did not stage unstaged. Regression: the commit put the whole index
// back to the head, so every staged change of the author was unstaged.
#[test]
fn the_commit_of_the_page_keeps_the_staged_work_of_the_author() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let repo = repo_with_seed(&root);
    commit_file(&repo, "notes.txt", "notes\n");
    let seed = repo.head().unwrap().peel_to_commit().unwrap().id();
    // The author stages an edit of README.md, and edits notes.txt unstaged.
    std::fs::write(root.join("README.md"), "the author's staged edit\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("README.md")).unwrap();
    index.write().unwrap();
    std::fs::write(root.join("notes.txt"), "the author's unstaged edit\n").unwrap();
    let staged_blob = repo.blob(b"the author's staged edit\n").unwrap();
    let page = ".synthesis/proofs/g1.html";
    std::fs::create_dir_all(root.join(".synthesis/proofs")).unwrap();
    std::fs::write(root.join(page), "<!DOCTYPE html>").unwrap();

    let commit = git::commit_page(&root, page, b"<!DOCTYPE html>", "Proof of delivery: x").unwrap();

    // The commit holds the page alone, on top of the seed.
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.id().to_string(), commit);
    assert_eq!(head.parent_id(0).unwrap(), seed);
    let parent_tree = head.parent(0).unwrap().tree().unwrap();
    let diff =
        repo.diff_tree_to_tree(Some(&parent_tree), Some(&head.tree().unwrap()), None).unwrap();
    let paths: Vec<String> = diff
        .deltas()
        .filter_map(|d| d.new_file().path().map(|p| p.to_string_lossy().into_owned()))
        .collect();
    assert_eq!(paths, vec![page.to_string()]);
    assert_eq!(git::read_page(&root, &commit, "README.md").unwrap(), b"seed\n");

    // The staged edit of the author is still staged, with the author's text.
    let mut index = repo.index().unwrap();
    index.read(true).unwrap();
    let readme = index.get_path(Path::new("README.md"), 0).expect("README.md in the index");
    assert_eq!(readme.id, staged_blob);
    let head_readme = head.tree().unwrap().get_path(Path::new("README.md")).unwrap().id();
    assert_ne!(readme.id, head_readme);
    let status = |path: &str| repo.status_file(Path::new(path)).unwrap();
    assert_eq!(status("README.md"), git2::Status::INDEX_MODIFIED);
    assert_eq!(
        std::fs::read_to_string(root.join("README.md")).unwrap(),
        "the author's staged edit\n"
    );
    // The unstaged edit of the author is still unstaged.
    assert_eq!(status("notes.txt"), git2::Status::WT_MODIFIED);
    assert_eq!(
        std::fs::read_to_string(root.join("notes.txt")).unwrap(),
        "the author's unstaged edit\n"
    );
    // The page is neither staged nor changed.
    assert_eq!(status(page), git2::Status::CURRENT);
    let page_entry = index.get_path(Path::new(page), 0).expect("the page in the index");
    assert_eq!(page_entry.id, head.tree().unwrap().get_path(Path::new(page)).unwrap().id());
}
