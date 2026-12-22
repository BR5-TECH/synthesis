//! PST-FR-26: `create_file`.
//!
//! One part of `../tests/mod.rs`.

use super::*;

// ------------------------------------------------------------------
// PST-FR-26: create_file
// ------------------------------------------------------------------

#[test]
fn create_file_impl_creates_an_empty_untyped_file_and_returns_its_node() {
    // PST-FR-26 happy path: the file exists and is empty, nothing is recorded
    // in the attribution file, and the returned node names it with no type.
    let dir = tempfile::TempDir::new().unwrap();
    let root = &crate::fs::RootFs::for_root(dir.path());
    std::fs::create_dir_all(root.join("src/hooks")).unwrap();

    let node = create_file_impl(root, Some("src/hooks"), "useProjectFolders.ts").unwrap();

    let created = root.join("src/hooks/useProjectFolders.ts");
    assert!(created.is_file());
    assert_eq!(std::fs::read(&created).unwrap().len(), 0, "PST-FR-26: the created file is empty");
    assert_eq!(node.path, "src/hooks/useProjectFolders.ts");
    assert_eq!(node.node_kind, scanning::NodeKind::File);
    assert!(
        !root.join(".synthesis/library.toml").exists(),
        "create_file records no type assignment at any scope"
    );
    assert_eq!(node.artifact_type, None);
    assert_eq!(node.type_source, None);
}

#[test]
fn create_file_impl_rejects_a_taken_name_and_leaves_the_entry_as_it_is() {
    // PST-FR-26: a file or a folder that has the name is a typed error, and its
    // content stays. The guard has to precede the atomic write, which would
    // otherwise replace the file wholesale.
    let dir = tempfile::TempDir::new().unwrap();
    let root = &crate::fs::RootFs::for_root(dir.path());
    std::fs::write(root.join("notes.txt"), b"existing content").unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::write(root.join("docs/keep.md"), b"keep").unwrap();

    for (name, kept, content) in
        [("notes.txt", "notes.txt", "existing content"), ("docs", "docs/keep.md", "keep")]
    {
        let err = create_file_impl(root, None, name).unwrap_err();

        assert!(err.contains("already exists"), "{name}: unexpected error: {err}");
        assert_eq!(std::fs::read_to_string(root.join(kept)).unwrap(), content, "{name}");
    }
}

#[test]
fn create_file_impl_uses_the_name_verbatim_at_the_project_root() {
    // PST-FR-26 / NFI-FR-05: the name is the complete basename. No extension
    // is required, appended, or privileged. An unset location is the project
    // root.
    let dir = tempfile::TempDir::new().unwrap();
    let root = &crate::fs::RootFs::for_root(dir.path());

    for name in ["Makefile", ".gitignore", "notes.tar.gz", "package.json"] {
        let node = create_file_impl(root, None, name).unwrap();

        assert!(root.join(name).is_file(), "{name}");
        assert_eq!(node.name, name);
        assert_eq!(node.path, name);
        assert!(!root.join(format!("{name}.md")).exists(), "{name}: nothing was appended");
    }
}

#[test]
fn create_file_impl_rejects_a_name_that_is_a_path() {
    // PST-FR-26: a bare basename only, so one call never creates the folders
    // leading to the file.
    let dir = tempfile::TempDir::new().unwrap();
    let root = &crate::fs::RootFs::for_root(dir.path());

    assert!(create_file_impl(root, None, "a/b.ts").is_err());
    assert!(create_file_impl(root, None, "a\\b.ts").is_err());
    assert!(create_file_impl(root, None, "").is_err());
    assert!(create_file_impl(root, None, "   ").is_err());
    assert!(create_file_impl(root, None, "..").is_err());
    assert!(!root.join("a").exists(), "no folder was created on the way");
}

#[test]
fn create_file_impl_rejects_a_location_escaping_the_root() {
    // FSA-FR-10 via `resolve_under`: nothing is written outside the project.
    let dir = tempfile::TempDir::new().unwrap();
    let root = &{
        let p = dir.path().join("project");
        std::fs::create_dir_all(&p).unwrap();
        crate::fs::RootFs::for_root(&p)
    };
    std::fs::create_dir_all(root).unwrap();

    assert!(create_file_impl(root, Some("../evil"), "x.ts").is_err());

    assert!(!dir.path().join("evil").exists());
}

#[test]
fn create_file_impl_returns_a_node_inheriting_the_destination_folders_type() {
    // PST-FR-26 tail / NFI-FR-11: no assignment is recorded, yet the returned
    // node resolves through the ASC-FR-06 precedence — here the folder-scope
    // assignment on the destination, reported as `inherited`.
    //
    // The destination is `drafts/`, deliberately: a folder no path convention
    // claims, so the assignment is genuinely what types the file. A folder
    // like `specifications/` would resolve by *inference* instead and prove
    // nothing about inheritance (see the test below).
    let dir = tempfile::TempDir::new().unwrap();
    let root = &crate::fs::RootFs::for_root(dir.path());
    std::fs::create_dir_all(root.join("drafts")).unwrap();
    scanning::assign(root, "drafts", scanning::ArtifactType::Scenario, scanning::Scope::Folder)
        .unwrap();

    let node = create_file_impl(root, Some("drafts"), "login.md").unwrap();

    assert_eq!(node.artifact_type, Some(scanning::ArtifactType::Scenario));
    assert_eq!(node.type_source, Some(scanning::TypeSource::Inherited));
    // The inheritance came from the folder's assignment, not from a new
    // per-file one this call wrote.
    let assignments = scanning::load_assignments(root);
    assert!(
        !assignments.assignments.contains_key("drafts/login.md"),
        "create_file must record no per-file assignment"
    );
}

// PST-FR-26: the create that writes the file is the one that decides. A file
// that appears after the check and before the write (here written straight
// to the target, past the check) is a collision, and its bytes stay.
#[test]
fn the_exclusive_create_refuses_a_file_made_after_the_check() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let target = root.join("late.txt");
    std::fs::write(&target, b"written in between").unwrap();

    let err = create_empty_exclusive(root, &target, "late.txt").unwrap_err();

    assert_eq!(err, "already exists: late.txt");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "written in between");
}

/// Run `create` and an exclusive write of other bytes to the same path at the
/// same time, behind a barrier, for `rounds` fresh names. In each round only
/// one of the two makes the file: where the other write made it, `create` is
/// refused with "already exists" and the bytes stay, and where `create` made
/// it, the other write is refused and the file is empty.
fn race_against_a_late_writer(
    rounds: usize,
    create: impl Fn(&crate::fs::RootFs, &str) -> Result<scanning::TreeNode, String> + Sync,
) {
    let dir = tempfile::TempDir::new().unwrap();
    let root = &crate::fs::RootFs::for_root(dir.path());
    for round in 0..rounds {
        let name = format!("race-{round}.md");
        let target = root.join(&name);
        let barrier = std::sync::Barrier::new(2);
        let (created, written) = std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                use std::io::Write;
                barrier.wait();
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&target)
                    .and_then(|mut file| file.write_all(b"written in between"))
                    .is_ok()
            });
            barrier.wait();
            let created = create(root, &name);
            (created, writer.join().unwrap())
        });
        let bytes = std::fs::read(&target).unwrap();
        match created {
            Ok(_) => {
                assert!(!written, "round {round}: both made the file");
                assert!(bytes.is_empty(), "round {round}: the created file is empty");
            }
            Err(err) => {
                assert_eq!(err, format!("already exists: {name}"), "round {round}");
                assert!(written, "round {round}: refused, but nobody else made the file");
                assert_eq!(bytes, b"written in between", "round {round}: the bytes stay");
            }
        }
    }
}

// PST-FR-26: through `create_file_impl`, a file that another writer makes at
// the same time is never replaced. Each round has one creator.
#[test]
fn create_file_impl_never_replaces_a_file_made_at_the_same_time() {
    race_against_a_late_writer(50, |root, name| create_file_impl(root, None, name));
}

// PST-FR-29, PST-FR-26: through `create_typed_file_impl` the same holds.
#[test]
fn create_typed_file_impl_never_replaces_a_file_made_at_the_same_time() {
    race_against_a_late_writer(50, |root, name| {
        create_typed_file_impl(root, None, name, Some(scanning::ArtifactType::Scenario))
    });
}
