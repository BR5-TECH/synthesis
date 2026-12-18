//! The paths and the local failures of an apply (GBX-FR-SWQM, GBX-FR-JTIA,
//! GBX-FR-VKRT), against a local bare repository.

use std::path::Path;
use std::time::{Duration, Instant};

use git2::Repository;

use super::test_support::*;
use super::*;
use crate::logging::{LogFilter, LogSink};

#[derive(Clone, Default)]
struct Silent;

impl LogSink for Silent {
    fn publish(&self, _state: &crate::logging::BufferState) {}
}

fn prepare(f: &Fixture, run_id: &str) -> ExchangeTicket {
    static BUFFER: LogBuffer = LogBuffer::new();
    prepare_exchange(&Silent, &BUFFER, &f.remote, run_id, &f.work, &no_ignore).unwrap()
}

fn apply(
    f: &Fixture,
    ticket: &ExchangeTicket,
    ignored: &dyn Fn(&str) -> bool,
) -> Result<Option<ExchangeApplied>, ExchangeError> {
    static BUFFER: LogBuffer = LogBuffer::new();
    apply_exchange(&Silent, &BUFFER, &f.remote, ticket, &f.work, ignored, ExchangeTurn::Work)
}

fn never(_: &str) -> bool {
    false
}

// GBX-FR-SWQM: a `.git` component in any letter case, a path with `..`, an
// absolute path, a symbolic link, and a path the ignore rules keep out are
// each not safe; a plain path is.
#[test]
fn each_unsafe_path_has_a_reason() {
    let file = git2::FileMode::Blob;
    let check = |path: &str| unsafe_path(Path::new(path), file, never);
    for path in [".git/config", ".GIT/hooks/pre-commit", "a/.Git/HEAD", "sub/.git"] {
        assert_eq!(check(path), Some("inside the repository metadata"), "{path}");
    }
    assert_eq!(check("a/../../etc/passwd"), Some("outside the working copy"));
    assert_eq!(check("/etc/passwd"), Some("absolute"));
    assert_eq!(
        unsafe_path(Path::new("link"), git2::FileMode::Link, never),
        Some("a symbolic link")
    );
    let kept = |text: &str| text.starts_with(".synthesis-checks/");
    assert_eq!(
        unsafe_path(Path::new(".synthesis-checks/report.md"), file, kept),
        Some("kept out of the snapshot")
    );
    for path in ["src/lib.rs", ".gitignore", "docs/my.git/x", "a..b"] {
        assert_eq!(check(path), None, "{path}");
    }
}

/// Assert that the apply refused with `exchange_unsafe_path` and that the
/// working copy holds what it held before.
fn assert_refused(f: &Fixture, outcome: Result<Option<ExchangeApplied>, ExchangeError>) {
    let error = outcome.unwrap_err();
    assert_eq!(error.code, ERR_UNSAFE_PATH);
    let message = error.message.unwrap_or_default();
    assert!(!message.contains(&*f.work.to_string_lossy()), "no path: {message}");
    assert_eq!(read(&f.work, "README.md").as_deref(), Some("hello\n"), "nothing is written");
    assert_eq!(read(&f.work, "added.rs"), None, "nothing is written");
}

// GBX-FR-SWQM: a difference that adds a symbolic link writes nothing, the
// safe files of the same difference included.
#[cfg(unix)]
#[test]
fn a_symbolic_link_in_the_difference_writes_nothing() {
    let f = fixture();
    let ticket = prepare(&f, "run-s1");
    let _ = std::fs::remove_dir_all(&f.agent);
    let clone = git2::build::RepoBuilder::new()
        .branch(&ticket.branch)
        .clone(&f.remote.path.to_string_lossy(), &f.agent)
        .unwrap();
    write(&f.agent, "README.md", "by the agent\n");
    write(&f.agent, "added.rs", "x\n");
    std::os::unix::fs::symlink("/etc/passwd", f.agent.join("passwd")).unwrap();
    commit_all(&clone, "agent work with a link");
    let mut origin = clone.find_remote("origin").unwrap();
    let refspec = format!("refs/heads/{0}:refs/heads/{0}", ticket.branch);
    origin.push(&[refspec.as_str()], None).unwrap();

    assert_refused(&f, apply(&f, &ticket, &never));
    assert!(std::fs::symlink_metadata(f.work.join("passwd")).is_err());
}

/// The agent adds `files` past its ignore rules, commits, and pushes.
fn force_pushes(f: &Fixture, ticket: &ExchangeTicket, files: &[(&str, &str)]) {
    let _ = std::fs::remove_dir_all(&f.agent);
    let clone = git2::build::RepoBuilder::new()
        .branch(&ticket.branch)
        .clone(&f.remote.path.to_string_lossy(), &f.agent)
        .unwrap();
    let mut index = clone.index().unwrap();
    for (path, text) in files {
        write(&f.agent, path, text);
        index.add_path(Path::new(path)).unwrap();
    }
    index.write().unwrap();
    let tree = clone.find_tree(index.write_tree().unwrap()).unwrap();
    let head = clone.head().unwrap().peel_to_commit().unwrap();
    let signature = git2::Signature::now("agent", "agent@example.com").unwrap();
    clone.commit(Some("HEAD"), &signature, &signature, "forced", &tree, &[&head]).unwrap();
    let mut origin = clone.find_remote("origin").unwrap();
    let refspec = format!("refs/heads/{0}:refs/heads/{0}", ticket.branch);
    origin.push(&[refspec.as_str()], None).unwrap();
}

// GBX-FR-SWQM: a path that the repository's ignore rules keep out of the
// snapshot, and one that the run's own rules keep out, write nothing.
#[test]
fn a_path_kept_out_of_the_snapshot_writes_nothing() {
    let f = fixture();
    let ticket = prepare(&f, "run-s2");
    force_pushes(&f, &ticket, &[("added.rs", "x\n"), ("target/out.bin", "built\n")]);
    assert_refused(&f, apply(&f, &ticket, &never));
    assert_eq!(read(&f.work, "target/out.bin"), None);

    let ticket = prepare(&f, "run-s3");
    agent_pushes(
        &f,
        &ticket,
        &[("added.rs", Some("x\n")), (".synthesis-checks/report.md", Some("forged\n"))],
    );
    let kept = |path: &str| path.starts_with(".synthesis-checks");
    assert_refused(&f, apply(&f, &ticket, &kept));
    assert_eq!(read(&f.work, ".synthesis-checks/report.md"), None);
}

// GBX-FR-SWQM: a tree entry named `.GIT` (a name libgit2 itself may refuse to
// write) writes nothing where the tree can be made.
#[test]
fn a_dot_git_entry_in_any_case_writes_nothing() {
    let f = fixture();
    let ticket = prepare(&f, "run-s4");
    let work = Repository::open(&f.work).unwrap();
    let base = work.find_commit(git2::Oid::from_str(&ticket.base_commit).unwrap()).unwrap();
    let bare = Repository::open_bare(&f.remote.path).unwrap();
    let blob = bare.blob(b"[core]\n\thooksPath = /tmp/evil\n").unwrap();
    let Some(tree) = (|| {
        let mut inner = bare.treebuilder(None).ok()?;
        inner.insert("config", blob, 0o100644).ok()?;
        let inner = inner.write().ok()?;
        let mut outer = bare.treebuilder(Some(&bare.find_tree(base.tree_id()).ok()?)).ok()?;
        outer.insert(".GIT", inner, 0o040000).ok()?;
        outer.write().ok()
    })() else {
        // libgit2 refuses the name: no agent can push such a tree through
        // it, and the path check is proven by `each_unsafe_path_has_a_reason`.
        return;
    };
    let tree = bare.find_tree(tree).unwrap();
    let signature = git2::Signature::now("agent", "agent@example.com").unwrap();
    let parent = bare.find_commit(base.id()).unwrap();
    let commit = bare.commit(None, &signature, &signature, "forged", &tree, &[&parent]).unwrap();
    bare.reference(&format!("refs/heads/{}", ticket.branch), commit, true, "forged").unwrap();
    assert_refused(&f, apply(&f, &ticket, &never));
}

// GBX-FR-JTIA: a branch that no longer exists writes nothing to the
// execution directory, its uncommitted changes included.
#[test]
fn a_deleted_branch_writes_nothing() {
    let f = fixture();
    write(&f.work, "local.txt", "uncommitted\n");
    let ticket = prepare(&f, "run-s5");
    agent_pushes(&f, &ticket, &[("README.md", Some("by the agent\n"))]);
    let bare = Repository::open_bare(&f.remote.path).unwrap();
    bare.find_reference(&format!("refs/heads/{}", ticket.branch)).unwrap().delete().unwrap();
    let error = apply(&f, &ticket, &never).unwrap_err();
    assert_eq!(error.code, ERR_BRANCH_MISSING);
    assert_eq!(read(&f.work, "README.md").as_deref(), Some("hello\n"));
    assert_eq!(read(&f.work, "local.txt").as_deref(), Some("uncommitted\n"));
}

// GBX-FR-VKRT: a failure of the local repository gives
// `exchange_local_failed` with the cause on one line, with no path, and the
// log record of the step holds the same cause.
#[test]
fn a_local_failure_carries_its_cause_on_one_line() {
    let f = fixture();
    // The execution directory is no repository.
    let plain = tempfile::tempdir().unwrap();
    static BUFFER: LogBuffer = LogBuffer::new();
    let error = prepare_exchange(&Silent, &BUFFER, &f.remote, "run-s6", plain.path(), &no_ignore)
        .unwrap_err();
    assert_eq!(error.code, ERR_LOCAL_FAILED);
    let cause = error.message.expect("a cause");
    assert!(cause.starts_with("Repository/NotFound: "), "{cause}");
    assert!(!cause.contains('\n'));
    assert!(!cause.contains(&*plain.path().to_string_lossy()), "{cause}");

    let _ = BUFFER.take_pending_flush(Instant::now() + Duration::from_secs(1));
    let records = BUFFER.query(&LogFilter::default(), None, 10).unwrap().records;
    let record = records
        .iter()
        .find(|r| r.fields.get("outcome").and_then(|v| v.as_str()) == Some(ERR_LOCAL_FAILED))
        .expect("a record");
    assert_eq!(record.fields.get("cause").and_then(|v| v.as_str()), Some(cause.as_str()));
}

// GBX-FR-VKRT: the cause of a libgit2 error keeps the class, the code, and
// the first line, and drops every path.
#[test]
fn a_local_cause_drops_paths_and_later_lines() {
    let error = git2::Error::new(
        git2::ErrorCode::Locked,
        git2::ErrorClass::Index,
        "could not lock '/home/me/project/.git/index': file exists\nsecond line",
    );
    assert_eq!(local_cause(&error), "Index/Locked: could not lock <path> file exists");
    let masked = ExchangeError::local(
        &git2::Error::new(git2::ErrorCode::Auth, git2::ErrorClass::Http, "token ghp_abc refused"),
        &["ghp_abc"],
    );
    assert_eq!(masked.code, ERR_LOCAL_FAILED);
    assert!(!masked.message.unwrap().contains("ghp_abc"));
}
