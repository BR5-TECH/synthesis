//! The git branch exchange against a local bare repository
//! (`GBX-git-branch-exchange.md`).

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use git2::Repository;
use tempfile::TempDir;

use super::test_support::*;
use super::*;
use crate::logging::{LogFilter, LogSink};

#[derive(Clone, Default)]
struct Silent;

impl LogSink for Silent {
    fn publish(&self, _state: &crate::logging::BufferState) {}
}

/// A remote that refuses with one code.
struct Refusing(&'static str);

impl ExchangeRemote for Refusing {
    fn endpoint(&self, _directory: &Path) -> Result<ExchangeEndpoint, ExchangeError> {
        Err(ExchangeError::new(self.0))
    }
}

fn prepare(f: &Fixture, run_id: &str) -> ExchangeTicket {
    static BUFFER: LogBuffer = LogBuffer::new();
    prepare_exchange(&Silent, &BUFFER, &f.remote, run_id, &f.work, &no_ignore).unwrap()
}

// GBX-FR-MRUE, GBX-FR-WTHN, GBX-FR-WDNS: the snapshot holds the uncommitted
// changes, untracked files included, leaves out ignored paths and the run's
// own folders, has HEAD as its only parent, and is the tip of the run's
// branch. The working copy, the index, and HEAD do not change.
#[test]
fn the_snapshot_holds_the_exact_working_copy_and_moves_nothing() {
    let f = fixture();
    let head = head_of(&f.work);
    write(&f.work, "README.md", "changed\n");
    write(&f.work, "new.txt", "untracked\n");
    write(&f.work, "target/out.bin", "built\n");
    write(&f.work, ".synthesis-checks/report.md", "checks\n");
    std::fs::remove_file(f.work.join("src/lib.rs")).unwrap();
    let index_before = std::fs::read(f.work.join(".git/index")).unwrap();

    static BUFFER: LogBuffer = LogBuffer::new();
    let ignored = |path: &str| path.starts_with(".synthesis-checks");
    let ticket = prepare_exchange(&Silent, &BUFFER, &f.remote, "run-1", &f.work, &ignored).unwrap();

    assert_eq!(ticket.branch, "synthesis-work/exchange/run-1");
    assert_eq!(ticket.repository_url, "https://github.com/acme/widgets.git");
    assert_eq!(
        ticket.input_value(),
        serde_json::json!({
            "repository_url": "https://github.com/acme/widgets.git",
            "branch": "synthesis-work/exchange/run-1",
            "base_commit": ticket.base_commit,
        })
    );
    let tip = remote_branch(&f, &ticket.branch).expect("the branch is pushed");
    assert_eq!(tip.to_string(), ticket.base_commit);

    let repo = Repository::open(&f.work).unwrap();
    let snapshot = repo.find_commit(tip).unwrap();
    assert_eq!(snapshot.parent_ids().collect::<Vec<_>>(), vec![head]);
    let tree = snapshot.tree().unwrap();
    let blob_text = |path: &str| {
        let entry = tree.get_path(Path::new(path)).ok()?;
        let blob = repo.find_blob(entry.id()).ok()?;
        Some(String::from_utf8_lossy(blob.content()).into_owned())
    };
    assert_eq!(blob_text("README.md").as_deref(), Some("changed\n"));
    assert_eq!(blob_text("new.txt").as_deref(), Some("untracked\n"));
    assert_eq!(blob_text("src/lib.rs"), None, "a deleted file is not in the snapshot");
    assert_eq!(blob_text("target/out.bin"), None, "an ignored file is not in the snapshot");
    assert_eq!(blob_text(".synthesis-checks/report.md"), None, "the run's folder is left out");

    assert_eq!(head_of(&f.work), head, "HEAD did not move");
    assert_eq!(std::fs::read(f.work.join(".git/index")).unwrap(), index_before);
    assert_eq!(read(&f.work, "README.md").as_deref(), Some("changed\n"));
}

// GBX-FR-MRUE: a second turn force-pushes a new snapshot over the branch,
// whatever the agent pushed before.
#[test]
fn each_turn_force_pushes_a_new_snapshot() {
    let f = fixture();
    let first = prepare(&f, "run-2");
    agent_pushes(&f, &first, &[("agent.txt", Some("x\n"))]);
    write(&f.work, "README.md", "second turn\n");
    let second = prepare(&f, "run-2");
    assert_ne!(first.base_commit, second.base_commit);
    assert_eq!(remote_branch(&f, &second.branch).unwrap().to_string(), second.base_commit);
}

// RBU-FR-HFYP, GBX-FR-MRUE: the merged base of an updated run travels as the
// second parent, so the remote turn can read it.
#[test]
fn the_snapshot_of_an_updated_run_carries_its_merged_base() {
    let f = fixture();
    let head = head_of(&f.work);
    let repo = Repository::open(&f.work).unwrap();
    let signature = git2::Signature::now("t", "t@localhost").unwrap();
    let parent = repo.find_commit(head).unwrap();
    let base = repo
        .commit(None, &signature, &signature, "base", &parent.tree().unwrap(), &[&parent])
        .unwrap();
    repo.reference(&update_base_ref("run-3"), base, true, "update").unwrap();

    let ticket = prepare(&f, "run-3");

    let tip = git2::Oid::from_str(&ticket.base_commit).unwrap();
    let snapshot = repo.find_commit(tip).unwrap();
    assert_eq!(snapshot.parent_ids().collect::<Vec<_>>(), vec![head, base]);
}

// GBX-FR-YTPA, GBX-FR-AKRE: a tip that descends from the snapshot is written
// to the working copy as uncommitted changes, with the commit and file
// counts. HEAD and the index do not move.
#[test]
fn a_descending_tip_is_applied_as_uncommitted_changes() {
    let f = fixture();
    write(&f.work, "local.txt", "uncommitted before the turn\n");
    let ticket = prepare(&f, "run-3");
    agent_pushes(&f, &ticket, &[("README.md", Some("by the agent\n")), ("added.rs", Some("x\n"))]);
    agent_pushes_more(&f, &ticket, &[("src/lib.rs", None)]);
    let head = head_of(&f.work);
    let index_before = std::fs::read(f.work.join(".git/index")).unwrap();

    static BUFFER: LogBuffer = LogBuffer::new();
    let applied = apply_exchange(
        &Silent,
        &BUFFER,
        &f.remote,
        &ticket,
        &f.work,
        &no_ignore,
        ExchangeTurn::Work,
    )
    .unwrap()
    .unwrap();
    assert_eq!(applied.commits, 2);
    assert_eq!(applied.files, 3);
    assert_eq!(read(&f.work, "README.md").as_deref(), Some("by the agent\n"));
    assert_eq!(read(&f.work, "added.rs").as_deref(), Some("x\n"));
    assert_eq!(read(&f.work, "src/lib.rs"), None);
    assert_eq!(read(&f.work, "local.txt").as_deref(), Some("uncommitted before the turn\n"));
    assert_eq!(head_of(&f.work), head, "HEAD did not move");
    assert_eq!(std::fs::read(f.work.join(".git/index")).unwrap(), index_before);
}

/// The agent pushes one more commit on top of what it pushed.
fn agent_pushes_more(f: &Fixture, ticket: &ExchangeTicket, edits: &[(&str, Option<&str>)]) {
    let clone = Repository::open(&f.agent).unwrap();
    for (path, text) in edits {
        match text {
            Some(text) => write(&f.agent, path, text),
            None => std::fs::remove_file(f.agent.join(path)).unwrap(),
        }
    }
    commit_all(&clone, "more agent work");
    let mut origin = clone.find_remote("origin").unwrap();
    let refspec = format!("refs/heads/{0}:refs/heads/{0}", ticket.branch);
    origin.push(&[refspec.as_str()], None).unwrap();
}

// GBX-FR-YTPA: a tip equal to the snapshot means that the agent changed
// nothing, and nothing is written.
#[test]
fn an_unchanged_tip_applies_nothing() {
    let f = fixture();
    write(&f.work, "README.md", "local\n");
    let ticket = prepare(&f, "run-4");
    static BUFFER: LogBuffer = LogBuffer::new();
    let applied = apply_exchange(
        &Silent,
        &BUFFER,
        &f.remote,
        &ticket,
        &f.work,
        &no_ignore,
        ExchangeTurn::Work,
    )
    .unwrap()
    .unwrap();
    assert_eq!((applied.commits, applied.files), (0, 0));
    assert_eq!(applied.tip, ticket.base_commit);
    assert_eq!(read(&f.work, "README.md").as_deref(), Some("local\n"));
}

// GBX-FR-EVMK: a review turn applies nothing, whatever the agent pushed, and
// contacts no remote.
#[test]
fn a_review_turn_applies_nothing() {
    let f = fixture();
    let ticket = prepare(&f, "run-5");
    agent_pushes(&f, &ticket, &[("README.md", Some("pushed by a reviewer\n"))]);
    let calls = *f.remote.calls.lock().unwrap();
    static BUFFER: LogBuffer = LogBuffer::new();
    let applied = apply_exchange(
        &Silent,
        &BUFFER,
        &f.remote,
        &ticket,
        &f.work,
        &no_ignore,
        ExchangeTurn::Review,
    )
    .unwrap();
    assert_eq!(applied, None);
    assert_eq!(read(&f.work, "README.md").as_deref(), Some("hello\n"));
    assert_eq!(*f.remote.calls.lock().unwrap(), calls);
}

// GBX-FR-JTIA: a tip that does not descend from the snapshot is
// `exchange_diverged`, and nothing is written.
#[test]
fn a_rewritten_branch_is_diverged_and_writes_nothing() {
    let f = fixture();
    let ticket = prepare(&f, "run-6");
    // The agent pushes a history that does not hold the snapshot.
    let other = TempDir::new().unwrap();
    let repo = Repository::init(other.path()).unwrap();
    write(other.path(), "README.md", "rewritten\n");
    commit_all(&repo, "unrelated");
    let mut remote = repo.remote_anonymous(&f.remote.path.to_string_lossy()).unwrap();
    let refspec = format!("+HEAD:refs/heads/{}", ticket.branch);
    remote.push(&[refspec.as_str()], None).unwrap();

    static BUFFER: LogBuffer = LogBuffer::new();
    let error = apply_exchange(
        &Silent,
        &BUFFER,
        &f.remote,
        &ticket,
        &f.work,
        &no_ignore,
        ExchangeTurn::Work,
    )
    .unwrap_err();
    assert_eq!(error.code, ERR_DIVERGED);
    assert_eq!(read(&f.work, "README.md").as_deref(), Some("hello\n"));
}

// GBX-FR-JTIA: a branch that no longer exists is `exchange_branch_missing`.
#[test]
fn a_deleted_branch_is_missing() {
    let f = fixture();
    let ticket = prepare(&f, "run-7");
    let bare = Repository::open_bare(&f.remote.path).unwrap();
    bare.find_reference(&format!("refs/heads/{}", ticket.branch)).unwrap().delete().unwrap();
    static BUFFER: LogBuffer = LogBuffer::new();
    let error = apply_exchange(
        &Silent,
        &BUFFER,
        &f.remote,
        &ticket,
        &f.work,
        &no_ignore,
        ExchangeTurn::Work,
    )
    .unwrap_err();
    assert_eq!(error.code, ERR_BRANCH_MISSING);
}

// GBX-FR-QOAP, GBX-FR-LXZE: the refusals of the remote resolution reach the
// caller unchanged, before any snapshot is pushed.
#[test]
fn a_remote_refusal_stops_the_exchange() {
    let f = fixture();
    static BUFFER: LogBuffer = LogBuffer::new();
    for code in [ERR_NO_REMOTE, ERR_NO_TOKEN] {
        let error =
            prepare_exchange(&Silent, &BUFFER, &Refusing(code), "run-8", &f.work, &no_ignore)
                .unwrap_err();
        assert_eq!(error.code, code);
    }
}

// GBX-FR-NOQC, GBX-FR-LXZE, GBX-FR-FMGL: a push that fails gives
// `exchange_push_rejected` and a fetch that fails `exchange_fetch_failed`.
// No error and no record holds the secret.
#[test]
fn transfer_failures_have_their_codes_and_no_secret() {
    let f = fixture();
    static BUFFER: LogBuffer = LogBuffer::new();
    let secret = "ghp_exchange_secret_value_1234";
    let gone = BareRemote {
        path: f.remote.path.join("does-not-exist"),
        token: Some(secret),
        calls: Mutex::new(0),
    };
    let error =
        prepare_exchange(&Silent, &BUFFER, &gone, "run-9", &f.work, &no_ignore).unwrap_err();
    assert_eq!(error.code, ERR_PUSH_REJECTED);
    let ticket = ExchangeTicket {
        run_id: "run-9".into(),
        repository_url: "https://github.com/acme/widgets.git".into(),
        branch: exchange_branch("run-9"),
        base_commit: head_of(&f.work).to_string(),
    };
    let error =
        apply_exchange(&Silent, &BUFFER, &gone, &ticket, &f.work, &no_ignore, ExchangeTurn::Work)
            .unwrap_err();
    assert_eq!(error.code, ERR_FETCH_FAILED);
    assert!(!format!("{error:?}").contains(secret));

    let _ = BUFFER.take_pending_flush(Instant::now() + Duration::from_secs(1));
    let records = BUFFER.query(&LogFilter::default(), None, 100).unwrap().records;
    assert!(!records.is_empty());
    for record in &records {
        let text = serde_json::to_string(record).unwrap();
        assert!(!text.contains(secret));
        assert_eq!(record.fields.get("run_id").and_then(|v| v.as_str()), Some("run-9"));
        assert!(record.fields.contains_key("step"));
        assert!(record.fields.contains_key("outcome"));
    }
}

// GBX-FR-NOQC: a remote message is masked, on one line, and cut.
#[test]
fn a_remote_message_is_one_masked_line() {
    let secret = "ghp_masked_secret_value_5678";
    let message = format!(
        "rejected\nby https://user:{secret}@github.com/acme/w.git {secret} {}",
        "x".repeat(500)
    );
    let error = ExchangeError::with_message(ERR_PUSH_REJECTED, &message, &[secret]);
    let line = error.message.unwrap();
    assert!(!line.contains(secret));
    assert!(!line.contains('\n'));
    assert!(!line.contains("user:"));
    assert_eq!(line.chars().count(), MESSAGE_LIMIT);
}

// GBX-FR-PZLR, GRD-FR-LCWE: the cleanup deletes the branch and the private
// refs of a run that pushed one, and contacts no remote for a run that did not.
#[test]
fn the_cleanup_deletes_the_branch_of_a_run_that_pushed() {
    let f = fixture();
    static BUFFER: LogBuffer = LogBuffer::new();
    assert!(!delete_exchange_branch(&Silent, &BUFFER, &f.remote, &f.work, "never").unwrap());
    assert_eq!(*f.remote.calls.lock().unwrap(), 0);

    let ticket = prepare(&f, "run-10");
    assert!(remote_branch(&f, &ticket.branch).is_some());
    assert!(delete_exchange_branch(&Silent, &BUFFER, &f.remote, &f.work, "run-10").unwrap());
    assert!(remote_branch(&f, &ticket.branch).is_none());
    let repo = Repository::open(&f.work).unwrap();
    assert!(repo.find_reference("refs/synthesis/exchange/run-10").is_err());
    assert!(!delete_exchange_branch(&Silent, &BUFFER, &f.remote, &f.work, "run-10").unwrap());
}

// GBX-FR-PZLR: a delete that fails is a `WARN` record and an error the
// caller only logs.
#[test]
fn a_failed_delete_is_a_warning() {
    let f = fixture();
    prepare(&f, "run-11");
    static BUFFER: LogBuffer = LogBuffer::new();
    let error =
        delete_exchange_branch(&Silent, &BUFFER, &Refusing(ERR_NO_TOKEN), &f.work, "run-11")
            .unwrap_err();
    assert_eq!(error.code, ERR_NO_TOKEN);
    let _ = BUFFER.take_pending_flush(Instant::now() + Duration::from_secs(1));
    let records = BUFFER.query(&LogFilter::default(), None, 10).unwrap().records;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].level, crate::logging::LogLevel::Warn);
    assert_eq!(records[0].fields.get("step").and_then(|v| v.as_str()), Some("delete_branch"));
}

// GBX-FR-QOAP, GBX-FR-WDNS: a GitHub remote in the HTTPS or the SSH form
// gives the HTTPS URL with no user info; another host gives none.
#[test]
fn the_exchange_url_is_https_with_no_user_info() {
    let known: Vec<String> = vec!["git.corp.example".into()];
    for url in [
        "https://user:secret@github.com/acme/widgets.git",
        "git@github.com:acme/widgets.git",
        "ssh://git@github.com/acme/widgets",
    ] {
        let (host, https) = github_exchange_url(url, &known).unwrap();
        assert_eq!(host, "github.com");
        assert_eq!(https, "https://github.com/acme/widgets.git");
    }
    assert_eq!(
        github_exchange_url("git@git.corp.example:a/b.git", &known).unwrap().1,
        "https://git.corp.example/a/b.git"
    );
    assert_eq!(github_exchange_url("https://gitlab.com/a/b.git", &known), None);
}
