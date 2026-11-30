//! The carry of `.synthesis/library.toml` into a new worktree
//! (`WTC-worktree-context.md` WTC-FR-LBCY, `ASC-artifact-scanning.md`
//! ASC-FR-16).
//!
//! One part of `mod.rs`, which holds the fixture and the helpers these use.

use super::*;
use tauri::Manager;

const LIB: &str = ".synthesis/library.toml";
const COMMITTED: &str = "[assignments.\"a.md\"]\ntype = \"doc\"\nscope = \"file\"\n";
const WORKING: &str = "[assignments.\"misc/thing.md\"]\ntype = \"doc\"\nscope = \"file\"\n";

/// Create a worktree through the command's own path, as the frontend does.
fn create_in(
    app: &tauri::App<tauri::test::MockRuntime>,
    branch: &str,
    target: &Path,
    start: Option<&str>,
) -> Result<WorktreeContext, String> {
    create_worktree_in(
        app.handle(),
        &app.state::<ProjectState>(),
        &app.state::<ProjectWatcher>(),
        &GlobalSettingsStore::in_memory(),
        branch,
        &target.to_string_lossy(),
        start,
    )
}

/// The bytes of `dir`'s `library.toml`, or `None` when it has none.
fn lib(dir: &Path) -> Option<String> {
    fs::read_to_string(dir.join(LIB)).ok()
}

/// A fixture whose last commit holds `COMMITTED`, with `WORKING` written over
/// it and not committed: the state the author is in after a mark.
fn fixture_with_uncommitted_mark() -> Fixture {
    let f = Fixture::new();
    f.write(LIB, COMMITTED);
    f.commit("library");
    f.write(LIB, WORKING);
    f
}

fn head_of(dir: &Path) -> git2::Oid {
    Repository::open(dir).unwrap().head().unwrap().peel_to_commit().unwrap().id()
}

// WTC-FR-LBCY: a new branch from the active HEAD gets the working copy, not
// the commit's, and the application commits nothing for it.
#[test]
fn a_new_branch_from_head_gets_the_uncommitted_library_toml() {
    let f = fixture_with_uncommitted_mark();
    let base = head_of(&f.root());
    let app = mock_app_on(&f.root(), &f.root());
    let target = f.sibling("wt-spike");

    create_in(&app, "spike", &target, None).unwrap();

    let created = canonicalize_lenient(&target);
    assert_eq!(lib(&created).as_deref(), Some(WORKING));
    assert_eq!(app.state::<ProjectState>().root(), Some(created.clone()));
    assert_eq!(head_of(&created), base, "no commit is made for the carry");
    let status = Repository::open(&created).unwrap().status_file(Path::new(LIB)).unwrap();
    assert_eq!(status, git2::Status::WT_MODIFIED, "the carry shows as a change");
    assert_eq!(lib(&f.root()).as_deref(), Some(WORKING), "the source is not changed");
}

// ASC-FR-16, WTC-FR-LBCY: the new root's tree shows a mark the author made
// with the real writer and did not commit. This checks the end state; the
// order of the carry and the re-root is not observed here.
#[test]
fn the_rerooted_project_reads_the_carried_mark() {
    let f = Fixture::new();
    f.write("misc/thing.md", "# Thing\n");
    f.commit("thing");
    let app = mock_app_on(&f.root(), &f.root());
    let source = app.state::<ProjectState>().require_root().unwrap();
    crate::scanning::assign(
        &source,
        "misc/thing.md",
        crate::scanning::ArtifactType::Doc,
        crate::scanning::Scope::File,
    )
    .unwrap();

    create_in(&app, "spike", &f.sibling("wt-spike"), None).unwrap();

    let root = app.state::<ProjectState>().require_root().unwrap();
    assert_eq!(root.path(), canonicalize_lenient(&f.sibling("wt-spike")));
    let stored = crate::scanning::load_assignments(&root);
    assert!(stored.assignments.contains_key("misc/thing.md"), "{stored:?}");
    let index = app.state::<crate::scanning::CandidateStore>().index(&root);
    let node = index.tree_node("misc/thing.md").expect("the file is in the new root's tree");
    assert_eq!(node.artifact_type, Some(crate::scanning::ArtifactType::Doc));
    assert_eq!(node.type_source, Some(crate::scanning::TypeSource::Assigned));
}

// WTC-FR-LBCY, WTC-FR-NQZE: the carry applies only to a branch the creation
// makes from the active HEAD. A blank start is no start.
#[test]
fn from_active_head_is_true_only_for_a_branch_created_from_head() {
    let f = Fixture::new();
    f.branch("top");
    f.branch("existing");
    let cases: [(&str, Option<&str>, bool); 5] = [
        ("fresh-a", None, true),
        ("fresh-b", Some("  "), true),
        ("fresh-c", Some("top"), false),
        ("existing", None, false),
        ("top", Some("existing"), false),
    ];
    for (branch, start, expected) in cases {
        let target = f.sibling(&format!("wt-{branch}"));
        let created = create_worktree_seamed(
            &f.root(),
            branch,
            &target.to_string_lossy(),
            start,
            &NoCreateSeam,
        )
        .unwrap();
        assert_eq!(created.from_active_head, expected, "{branch} from {start:?}");
    }
}

// WTC-FR-LBCY: a branch that existed before the call keeps its commit's copy.
#[test]
fn an_existing_branch_keeps_its_commits_library_toml() {
    let f = fixture_with_uncommitted_mark();
    f.branch("alpha");
    let app = mock_app_on(&f.root(), &f.root());
    let target = f.sibling("wt-alpha");

    create_in(&app, "alpha", &target, None).unwrap();

    assert_eq!(lib(&canonicalize_lenient(&target)).as_deref(), Some(COMMITTED));
}

// WTC-FR-LBCY, WTC-FR-NQZE: a branch with a start keeps the copy of the
// start's commit. A blank start through the command is no start.
#[test]
fn a_branch_with_a_start_keeps_the_starts_library_toml() {
    let f = Fixture::new();
    let main = f.current_branch();
    f.branch("top");
    f.repo().set_head("refs/heads/top").unwrap();
    f.write(LIB, COMMITTED);
    f.commit("top library");
    f.repo().set_head(&format!("refs/heads/{main}")).unwrap();
    f.repo().checkout_head(Some(git2::build::CheckoutBuilder::new().force())).unwrap();
    f.write(LIB, WORKING);
    let app = mock_app_on(&f.root(), &f.root());

    let next = f.sibling("wt-next");
    create_in(&app, "next", &next, Some("top")).unwrap();
    assert_eq!(lib(&canonicalize_lenient(&next)).as_deref(), Some(COMMITTED));

    // Back on the source, then a blank start: the working copy is carried.
    let app = mock_app_on(&f.root(), &f.root());
    let blank = f.sibling("wt-blank");
    create_in(&app, "blank", &blank, Some("  ")).unwrap();
    assert_eq!(lib(&canonicalize_lenient(&blank)).as_deref(), Some(WORKING));
}

// WTC-FR-LBCY: a deletion of the file that is not committed is carried too.
#[test]
fn a_source_without_the_file_removes_the_new_copy() {
    let f = Fixture::new();
    f.write(LIB, COMMITTED);
    f.write(".synthesis/project.toml", "");
    f.commit("library");
    fs::remove_file(f.root().join(LIB)).unwrap();
    let app = mock_app_on(&f.root(), &f.root());
    let target = f.sibling("wt-spike");

    create_in(&app, "spike", &target, None).unwrap();

    let created = canonicalize_lenient(&target);
    assert_eq!(lib(&created), None);
    assert!(created.join(".synthesis/project.toml").exists(), "other files stay");
}

// WTC-FR-LBCY: a co-located project carries under its offset, and the file at
// the top of the worktree is not touched.
#[test]
fn a_co_located_project_carries_under_its_offset() {
    let f = Fixture::new();
    f.write(&format!("docs/{LIB}"), COMMITTED);
    f.write(LIB, "decoy\n");
    f.commit("docs");
    f.write(&format!("docs/{LIB}"), WORKING);
    let nested = f.root().join("docs");
    let app = mock_app_on(&nested, &nested);
    let target = f.sibling("wt-spike");

    create_in(&app, "spike", &target, None).unwrap();

    let created = canonicalize_lenient(&target);
    assert_eq!(lib(&created.join("docs")).as_deref(), Some(WORKING));
    assert_eq!(lib(&created).as_deref(), Some("decoy\n"));
    assert_eq!(
        app.state::<ProjectState>().root().map(|r| canonicalize_lenient(&r)),
        Some(canonicalize_lenient(&created.join("docs"))),
    );
}

// WTC-FR-LBCY: a source copy that cannot be read does not fail the creation,
// and the new worktree keeps its commit's copy. A link is refused by the
// filesystem gate (FSA-FR-17), on every runner and for every user.
#[cfg(unix)]
#[test]
fn a_carry_that_fails_does_not_fail_the_creation() {
    let f = Fixture::new();
    f.write(LIB, COMMITTED);
    f.commit("library");
    f.write("elsewhere.toml", WORKING);
    fs::remove_file(f.root().join(LIB)).unwrap();
    std::os::unix::fs::symlink(f.root().join("elsewhere.toml"), f.root().join(LIB)).unwrap();
    let app = mock_app_on(&f.root(), &f.root());
    let target = f.sibling("wt-spike");

    create_in(&app, "spike", &target, None).expect("the creation does not fail");

    let created = canonicalize_lenient(&target);
    assert_eq!(app.state::<ProjectState>().root(), Some(created.clone()));
    assert_eq!(lib(&created).as_deref(), Some(COMMITTED));
}

// WTC-FR-LBCY: the same bytes leave the new worktree with no change.
#[test]
fn the_same_bytes_leave_the_new_worktree_clean() {
    let f = Fixture::new();
    f.write(LIB, COMMITTED);
    f.commit("library");
    let app = mock_app_on(&f.root(), &f.root());
    let target = f.sibling("wt-spike");

    create_in(&app, "spike", &target, None).unwrap();

    let repo = Repository::open(canonicalize_lenient(&target)).unwrap();
    let status = repo.status_file(Path::new(LIB)).unwrap();
    assert!(status.is_empty(), "{status:?}");
}

// WTC-FR-LBCY: when a linked worktree is active, its working copy is carried,
// not the primary worktree's.
#[test]
fn a_linked_active_worktree_is_the_source() {
    let f = fixture_with_uncommitted_mark();
    let linked = f.add_worktree("wt-feature", "feature");
    fs::write(linked.join(LIB), "linked\n").unwrap();
    let app = mock_app_on(&linked, &f.root());
    let target = f.sibling("wt-next");

    create_in(&app, "next", &target, None).unwrap();

    assert_eq!(lib(&canonicalize_lenient(&target)).as_deref(), Some("linked\n"));
}

// WTC-FR-LBCY: a copy in the new worktree that cannot be written does not
// fail the creation, and the copy of the commit stays.
#[cfg(unix)]
#[test]
fn a_target_that_cannot_be_written_does_not_fail_the_creation() {
    let f = Fixture::new();
    f.write("elsewhere.toml", COMMITTED);
    fs::create_dir_all(f.root().join(".synthesis")).unwrap();
    std::os::unix::fs::symlink("../elsewhere.toml", f.root().join(LIB)).unwrap();
    f.commit("library as a link");
    fs::remove_file(f.root().join(LIB)).unwrap();
    f.write(LIB, WORKING);
    let app = mock_app_on(&f.root(), &f.root());
    let target = f.sibling("wt-spike");

    create_in(&app, "spike", &target, None).expect("the creation does not fail");

    let created = canonicalize_lenient(&target);
    assert_eq!(app.state::<ProjectState>().root(), Some(created.clone()));
    let kept = fs::symlink_metadata(created.join(LIB)).unwrap();
    assert!(kept.file_type().is_symlink(), "the commit's copy stays");
}

// WTC-FR-LBCY: the outcome reaches the log after the re-root, which clears
// the buffer (LGC-FR-15), for a carry that works and for one that fails.
#[cfg(unix)]
#[test]
fn the_carry_outcome_is_logged_after_the_reroot() {
    let f = fixture_with_uncommitted_mark();
    let app = mock_app_on(&f.root(), &f.root());
    let buffer = own_buffer();
    let create = |app: &tauri::App<tauri::test::MockRuntime>, branch: &str| {
        create_worktree_logged(
            app.handle(),
            buffer,
            &app.state::<ProjectState>(),
            &app.state::<ProjectWatcher>(),
            &GlobalSettingsStore::in_memory(),
            branch,
            &f.sibling(&format!("wt-{branch}")).to_string_lossy(),
            None,
        )
    };

    create(&app, "spike").unwrap();
    let messages = messages_in(buffer);
    assert!(
        messages.iter().any(|m| m == "library assignments carried into new worktree"),
        "{messages:?}"
    );

    let g = Fixture::new();
    g.write(LIB, COMMITTED);
    g.commit("library");
    g.write("elsewhere.toml", WORKING);
    fs::remove_file(g.root().join(LIB)).unwrap();
    std::os::unix::fs::symlink(g.root().join("elsewhere.toml"), g.root().join(LIB)).unwrap();
    let app = mock_app_on(&g.root(), &g.root());
    create_worktree_logged(
        app.handle(),
        buffer,
        &app.state::<ProjectState>(),
        &app.state::<ProjectWatcher>(),
        &GlobalSettingsStore::in_memory(),
        "spike",
        &g.sibling("wt-spike").to_string_lossy(),
        None,
    )
    .unwrap();
    let messages = messages_in(buffer);
    assert!(
        messages.iter().any(|m| m == "library assignments not carried into new worktree"),
        "{messages:?}"
    );
}
