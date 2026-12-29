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

// POD-FR-LWJV: the step applies to a task run and an apply run, and not to a
// direct run, a propose run, or a rework run.
#[test]
fn the_step_applies_to_task_and_apply_runs() {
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

// POD-FR-TZAV: the task starts at the base of the oldest run of the same task
// in the series that ends with the run. Only a run that made a commit counts.
#[test]
fn the_task_starts_at_its_first_run_with_a_commit() {
    // Each run: its stream, its task, its base, and whether it made a commit.
    type Row = (&'static str, &'static str, &'static str, bool);
    let last: Row = ("s1", "t1", "b9", true);
    let cases: [(&str, &[Row], Option<&str>); 6] = [
        ("one run", &[], None),
        ("an earlier stopped run", &[("s1", "t1", "b1", true)], Some("b1")),
        (
            "runs that made no commit",
            &[("s1", "t2", "b0", false), ("s1", "t1", "b1", true), ("s1", "t2", "b2", false)],
            Some("b1"),
        ),
        (
            "another task between",
            &[("s1", "t1", "b1", true), ("s1", "t2", "b2", true), ("s1", "t1", "b3", true)],
            Some("b3"),
        ),
        ("another task just before", &[("s1", "t1", "b1", true), ("s1", "t2", "b2", true)], None),
        ("another stream", &[("s1", "t1", "b1", true), ("s2", "t2", "b2", true)], Some("b1")),
    ];
    for (name, earlier, expected) in cases {
        let runs: Vec<GraduationRun> = earlier
            .iter()
            .chain([&last])
            .enumerate()
            .map(|(at, (stream, task, base, committed))| {
                let id = format!("g{at}");
                let mut run = GraduationRun::new_for_test(&id, task, "2026-12-01T09:00:00Z");
                run.stream_id = stream.to_string();
                run.base_commit = Some(base.to_string());
                run.commits = committed.then(|| "c".to_string()).into_iter().collect();
                run
            })
            .collect();
        let first =
            task_base::first_base(&runs, runs.last().unwrap(), |other| other.input.task_id == "t1");
        assert_eq!(first.as_deref(), expected, "{name}");
    }
}

// POD-FR-TZAV: a start that the branch no longer holds, or that a merge
// separates from the work, is not used.
#[test]
fn only_a_straight_line_to_the_work_gives_the_start_of_the_task() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let repo = repo_with_seed(&root);
    let commit = |path: &str, parents: &[git2::Oid]| -> git2::Oid {
        let parents: Vec<_> = parents.iter().map(|id| repo.find_commit(*id).unwrap()).collect();
        let blob = repo.blob(path.as_bytes()).unwrap();
        let mut tree = git2::build::TreeUpdateBuilder::new();
        tree.upsert(path, blob, git2::FileMode::Blob);
        let tree = tree.create_updated(&repo, &parents[0].tree().unwrap()).unwrap();
        let who = repo.signature().unwrap();
        let parents: Vec<_> = parents.iter().collect();
        repo.commit(None, &who, &who, path, &repo.find_tree(tree).unwrap(), &parents).unwrap()
    };
    let seed = repo.head().unwrap().peel_to_commit().unwrap().id();
    let first = commit("a.txt", &[seed]);
    let second = commit("b.txt", &[first]);
    let beside = commit("c.txt", &[seed]);
    let merged = commit("d.txt", &[second, beside]);
    let gone = "1".repeat(40);
    let paths = |names: &[&str]| Some(names.iter().map(|name| name.to_string()).collect());
    let cases: [(&str, String, git2::Oid, Option<Vec<String>>); 5] = [
        ("a straight line", seed.to_string(), second, paths(&["a.txt", "b.txt"])),
        ("the last part of it", first.to_string(), second, paths(&["b.txt"])),
        ("not an ancestor", beside.to_string(), second, None),
        ("a commit that is gone", gone, second, None),
        ("a merge between", first.to_string(), merged, None),
    ];
    for (name, base, work, expected) in cases {
        let found = git::straight_change(&root, &base, &work.to_string()).unwrap();
        assert_eq!(found, expected, "{name}");
    }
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
    assert!(applies_to(&base), "a task run");
}
