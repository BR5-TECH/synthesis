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

// POD-FR-LWJV: the step applies to a draft run and an apply run, and not to a
// direct run, a propose run, or a rework run.
#[test]
fn the_step_applies_to_draft_and_apply_runs() {
    let mut run = GraduationRun::new_for_test("g1", "d1", "2026-12-01T09:00:00Z");
    assert!(applies_to(&run));
    run.openspec = Some(RunOpenSpec::of_phase(PHASE_APPLY, "add-panel"));
    assert!(applies_to(&run));
    run.openspec = Some(RunOpenSpec::of_phase(PHASE_REWORK, "add-panel"));
    assert!(!applies_to(&run));
    run.openspec = Some(RunOpenSpec::of_phase("propose", "add-panel"));
    assert!(!applies_to(&run));
    run.openspec = None;
    run.direct_target = Some(DirectTarget {
        worktree_path: "/tmp/w".into(),
        worktree_name: "w".into(),
        branch: "main".into(),
    });
    assert!(!applies_to(&run), "a direct run");
}

// POD-FR-NJGC, POD-FR-DSXH: the output path and the message of a published page.
#[test]
fn the_page_path_and_message_name_the_run() {
    let run = GraduationRun::new_for_test("g9", "Empty state", "2026-12-01T09:00:00Z");
    assert_eq!(proof_path(&run.id), ".synthesis/proofs/g9.html");
    assert_eq!(proof_message(&run), "Proof of delivery: Empty state");
}

// POD-FR-JZRN: each path that the turn changed goes back to the head, and the
// step makes no commit.
#[test]
fn each_change_of_the_turn_is_discarded_and_nothing_is_committed() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let repo = repo_with_seed(&root);
    let seed = repo.head().unwrap().peel_to_commit().unwrap().id();
    std::fs::write(root.join("README.md"), "changed\n").unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/stray.rs"), "x").unwrap();

    assert_eq!(git::discard_except(&root, &Default::default()).unwrap(), 2);

    assert_eq!(std::fs::read_to_string(root.join("README.md")).unwrap(), "seed\n");
    assert!(!root.join("src/stray.rs").exists());
    assert_eq!(repo.head().unwrap().peel_to_commit().unwrap().id(), seed);
    let statuses = repo.statuses(None).unwrap();
    assert!(statuses.iter().all(|e| e.status().is_empty()), "the working copy is clean");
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

// POD-FR-JZRN: the paths that differed before a restarted turn, such as the
// work of the author in the stream, are kept; a staged change of the turn is
// put back in the index too, and a path is never read as a pattern.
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

    assert_eq!(git::discard_except(&root, &before).unwrap(), 2);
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
        stream_branch: "synthesis-work/stream/editor".into(),
        base_branch: "main".into(),
        base_tip: "b".repeat(40),
        stream_tip: "c".repeat(40),
        merge_base: "a".repeat(40),
        snapshot_commit: "d".repeat(40),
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
