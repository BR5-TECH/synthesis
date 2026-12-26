//! No write reaches Git metadata of the author (FSA-FR-MJWX).

use super::*;
use crate::fs::FsResult;

fn is_refused<T>(result: FsResult<T>) -> bool {
    matches!(result, Err(FsError::GitMetadata { .. }))
}

/// A repository of the author with one hook folder and one document.
fn repository() -> (TempDir, PathBuf) {
    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap().join("repo");
    fs::create_dir_all(root.join(".git/hooks")).unwrap();
    fs::write(root.join(".git/config"), "x").unwrap();
    fs::write(root.join("a.md"), "x").unwrap();
    (tmp, root)
}

// FSA-FR-MJWX: each operation that writes refuses, and changes nothing.
#[test]
fn every_write_primitive_refuses_git_metadata() {
    let (_tmp, root) = repository();
    let access = FsAccess::builder().allow_root(&root).build().unwrap();
    let hook = root.join(".git/hooks/post-commit");
    let document = root.join("a.md");
    let chosen = UserChosenPath::from_frontend_response(&hook).unwrap();

    assert!(is_refused(access.write_bytes_atomic(&hook, b"x")));
    assert!(is_refused(access.write_toml_atomic(&hook, &vec!["x"])));
    assert!(is_refused(access.create_file(&hook, CreateMode::Exclusive)));
    assert!(is_refused(access.open_file(&hook, OpenMode::Append).map(|_| ())));
    assert!(is_refused(access.append_lines(&hook, &["x".to_string()])));
    assert!(is_refused(access.create_dir(root.join(".git/new"))));
    assert!(is_refused(access.copy_path(&document, &hook)));
    assert!(is_refused(access.move_path(&document, &hook)));
    assert!(is_refused(access.move_path(root.join(".git/config"), root.join("b"))));
    assert!(is_refused(access.rename_path(&document, ".Git")));
    assert!(is_refused(access.rename_path(root.join(".git"), "git")));
    assert!(is_refused(access.delete_path(root.join(".git"), true)));
    assert!(is_refused(access.write_text_at_user_choice(&chosen, "x")));

    assert!(!hook.exists());
    assert_eq!(fs::read_to_string(root.join(".git/config")).unwrap(), "x");
    // A read is not a write.
    assert_eq!(access.read_text(root.join(".git/config")).unwrap(), "x");
}

// FSA-FR-MJWX: each spelling that a file system can take for `.git`, also in a
// nested repository. A name that only looks like it is a name.
#[test]
fn each_spelling_of_the_folder_counts() {
    let (_tmp, root) = repository();
    let access = FsAccess::builder().allow_root(&root).build().unwrap();
    for path in [
        ".git",
        ".GIT/hooks/x",
        ".git./x",
        ".git /x",
        ".git::$INDEX_ALLOCATION/x",
        "GIT~1/x",
        ".g\u{200c}it/x",
        ".git\\hooks\\x",
        "vendor/lib/.Git/config",
        "docs/../.git/config",
    ] {
        assert!(is_refused(access.write_text_atomic(root.join(path), "x")), "{path:?}");
    }
    for path in [".gitignore", ".github/ci.yml", "git/x", "docs/git.md", "x.git/y"] {
        assert!(access.write_text_atomic(root.join(path), "x").is_ok(), "{path:?}");
    }
}

// FSA-FR-MJWX: a checkout in a folder that the application owns, or in its
// session folder, has metadata that the application writes. A link of the author
// does not lead to that of the author.
#[test]
fn only_the_metadata_of_the_author_is_refused() {
    let (tmp, root) = repository();
    let own = fs::canonicalize(tmp.path()).unwrap().join("own");
    fs::create_dir_all(&own).unwrap();
    let access = FsAccess::builder()
        .allow_root(&root)
        .owned_root(&own)
        .session_temp(true)
        .follow_symlinks(true)
        .build()
        .unwrap();
    let scratch = access.session_temp_dir().unwrap().to_path_buf();
    for base in [own, scratch] {
        assert!(access.write_text_atomic(base.join("run/.git/config"), "x").is_ok());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join(".git"), root.join("link")).unwrap();
        assert!(is_refused(access.write_text_atomic(root.join("link/hooks/x"), "x")));
    }
}
