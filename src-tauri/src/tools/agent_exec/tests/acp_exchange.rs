//! An ACP turn whose backend exchanges its code through a git branch
//! (`EAP-execute-acp-agent.md` EAP-FR-SKNF, EAP-FR-DOAB;
//! `GBX-git-branch-exchange.md`). The remote is a bare repository on disk.

use std::sync::Arc;

use serde_json::{json, Value};

use super::acp_fake::*;
use super::support::*;
use super::*;
use crate::agent_protocols::{CodeExchange, StageBinding, Transport};
use crate::git_exchange::test_support::{self as git, BareRemote, Fixture};
use crate::git_exchange::{ExchangeEndpoint, ExchangeError, ExchangeRemote};
use crate::implementation_agents::connected::ConnectedTurnError;
use crate::implementation_agents::ExchangeScope;

const RUN_ID: &str = "run-7";
const BRANCH: &str = "synthesis-work/exchange/run-7";

/// A `git_branch` backend that serves the `work` and `review` stages, and
/// file access to the working copy of `f`.
fn exchange_harness(f: &Fixture) -> Harness {
    let mut record = backend(Transport::AcpWebsocket);
    record.code_exchange = CodeExchange::GitBranch;
    record.stages.review = Some(StageBinding { skill_id: None });
    let mut harness = acp_harness(record);
    harness.fs = crate::fs::FsAccess::builder()
        .allow_root(&f.work)
        .allow_root(harness.sessions.path())
        .build()
        .expect("fs");
    harness
        .store
        .save_agentic_stage_override(PROJECT_KEY, "review", Some("protocol:pab-1"))
        .expect("override");
    harness
}

fn scope(remote: Arc<dyn ExchangeRemote>) -> ExchangeScope {
    ExchangeScope { run_id: RUN_ID.into(), remote, ignored: Arc::new(|_: &str| false) }
}

fn bare(f: &Fixture) -> Arc<dyn ExchangeRemote> {
    Arc::new(BareRemote {
        path: f.remote.path.clone(),
        token: None,
        calls: std::sync::Mutex::new(0),
    })
}

/// What the scripted agent saw before it answered.
#[derive(Default)]
struct Seen {
    initialize: Value,
    prompt: Value,
    refusal: Value,
}

/// An agent that reads its prompt, asks for a file (which a `git_branch` turn
/// does not serve), runs `work` (the push of its commits), and answers.
fn exchanging_agent(
    seen: Arc<std::sync::Mutex<Seen>>,
    work: impl FnOnce() + Send + 'static,
) -> Arc<FakeAgent> {
    FakeAgent::with(script(move |mut agent| async move {
        let initialize = agent.initialize(json!({})).await;
        agent.new_session("sess-1").await;
        let (id, prompt) = agent.prompt().await;
        let refusal = agent
            .call("fs/read_text_file", json!({ "sessionId": "sess-1", "path": "/etc/hosts" }))
            .await;
        work();
        {
            let mut seen = seen.lock().unwrap();
            seen.initialize = initialize;
            seen.prompt = prompt;
            seen.refusal = refusal;
        }
        agent.say("sess-1", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }))
}

fn exchange_summaries(run: &TurnRun) -> Vec<String> {
    run.activity
        .events()
        .into_iter()
        .filter(|event| event.kind == "exchange")
        .map(|event| event.summary)
        .collect()
}

// EAP-FR-SKNF, EAP-FR-DOAB, GBX-FR-WTHN, GBX-FR-YTPA, GBX-FR-QOAP: a `git_branch`
// turn declares no file or terminal capability, refuses a file call, gives the
// agent the branch in its task document, and writes the agent's pushed work
// to the working copy as uncommitted changes. HEAD does not move.
#[test]
fn a_git_branch_turn_exchanges_its_code_through_the_branch() {
    let f = git::fixture();
    git::write(&f.work, "src/lib.rs", "fn a() { /* local edit */ }\n");
    let head = git::head_of(&f.work);
    let harness = exchange_harness(&f);
    let seen = Arc::new(std::sync::Mutex::new(Seen::default()));
    let (remote_path, scratch) = (f.remote.path.clone(), f.agent.clone());
    let agent = exchanging_agent(seen.clone(), move || {
        git::push_to_branch(
            &remote_path,
            &scratch,
            BRANCH,
            &[("src/new.rs", Some("fn b() {}\n")), ("README.md", None)],
        );
    });
    let work = f.work.clone();
    let remote = bare(&f);
    let run = run_live_turn(&harness, &agent, task("go"), move |request| {
        request.workspace.directory = work;
        request.workspace.exchange = Some(scope(remote));
    });

    let summaries = exchange_summaries(&run);
    let execution = run.result.expect("the turn completes");
    assert_eq!(execution.process_outcome, ProcessOutcome::Completed);
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen.initialize["clientCapabilities"],
        json!({ "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false })
    );
    assert_eq!(seen.refusal["error"]["code"], -32601, "{}", seen.refusal);
    let document = seen.prompt["prompt"][1]["text"].as_str().unwrap();
    let document: Value = serde_json::from_str(document).unwrap();
    assert_eq!(document["input"]["exchange"]["branch"], BRANCH);
    assert_eq!(
        document["input"]["exchange"]["repository_url"],
        "https://github.com/acme/widgets.git"
    );
    assert!(seen.prompt["prompt"][0]["text"].as_str().unwrap().contains("rewrite the history"));

    assert_eq!(git::head_of(&f.work), head, "HEAD does not move");
    assert_eq!(git::read(&f.work, "src/new.rs").as_deref(), Some("fn b() {}\n"));
    assert_eq!(git::read(&f.work, "README.md"), None);
    assert_eq!(git::read(&f.work, "src/lib.rs").as_deref(), Some("fn a() { /* local edit */ }\n"));
    assert_eq!(summaries.len(), 3, "{summaries:?}");
    assert!(summaries[0].starts_with("Pushed snapshot "), "{summaries:?}");
    assert!(summaries[1].starts_with("The agent pushed 1 commit"), "{summaries:?}");
    assert_eq!(summaries[2], format!("Applied 2 files from {BRANCH}"));
}

// GBX-FR-EVMK, EAP-FR-SKNF: a review turn sends the branch, but applies
// nothing that the agent pushed.
#[test]
fn a_git_branch_review_turn_applies_nothing() {
    let f = git::fixture();
    let harness = exchange_harness(&f);
    let seen = Arc::new(std::sync::Mutex::new(Seen::default()));
    let (remote_path, scratch) = (f.remote.path.clone(), f.agent.clone());
    let agent = exchanging_agent(seen, move || {
        git::push_to_branch(&remote_path, &scratch, BRANCH, &[("src/new.rs", Some("x\n"))]);
    });
    let work = f.work.clone();
    let remote = bare(&f);
    let run = run_live_turn(&harness, &agent, task("go"), move |request| {
        request.kind = TurnKind::Review;
        request.workspace.directory = work;
        request.workspace.exchange = Some(scope(remote));
    });

    assert_eq!(exchange_summaries(&run).len(), 1, "only the push");
    assert_eq!(run.result.expect("the turn completes").process_outcome, ProcessOutcome::Completed);
    assert_eq!(git::read(&f.work, "src/new.rs"), None);
}

// GBX-FR-BFVX, GBX-FR-LXZE: an agent that rewrote the branch makes the turn
// fail after it ran with `exchange_failed`, and nothing is written.
#[test]
fn a_rewritten_branch_fails_the_turn_after_it_ran() {
    let f = git::fixture();
    let harness = exchange_harness(&f);
    let seen = Arc::new(std::sync::Mutex::new(Seen::default()));
    let (remote_path, scratch) = (f.remote.path.clone(), f.agent.clone());
    let agent = exchanging_agent(seen, move || {
        // A new root commit, force-pushed: the tip does not descend from the
        // snapshot.
        let _ = std::fs::remove_dir_all(&scratch);
        let repo = git2::Repository::init(&scratch).unwrap();
        git::write(&scratch, "other.txt", "rewritten\n");
        let tip = git::commit_all(&repo, "rewrite");
        let mut remote = repo.remote_anonymous(&remote_path.to_string_lossy()).unwrap();
        let refspec = format!("+{tip}:refs/heads/{BRANCH}");
        remote.push(&[refspec.as_str()], None).unwrap();
    });
    let work = f.work.clone();
    let remote = bare(&f);
    let run = run_live_turn(&harness, &agent, task("go"), move |request| {
        request.workspace.directory = work;
        request.workspace.exchange = Some(scope(remote));
    });

    match run.result.unwrap_err() {
        ConnectedTurnError::ExchangeFailed(failure) => {
            assert_eq!(failure.code, crate::git_exchange::ERR_DIVERGED);
        }
        other => panic!("expected exchange_failed, got {other:?}"),
    }
    assert_eq!(git::read(&f.work, "other.txt"), None);
}

/// A remote that refuses with one code and counts its calls.
struct Refusing(&'static str);

impl ExchangeRemote for Refusing {
    fn endpoint(&self, _directory: &std::path::Path) -> Result<ExchangeEndpoint, ExchangeError> {
        Err(ExchangeError::new(self.0))
    }
}

// GBX-FR-BFVX, GBX-FR-AKRE: an exchange refusal before the turn is a pre-launch
// error, and nothing connects.
#[test]
fn an_exchange_refusal_before_the_turn_is_a_launch_failure() {
    let f = git::fixture();
    let harness = exchange_harness(&f);
    let agent = FakeAgent::with(answering(json!({})));
    let work = f.work.clone();
    let run = run_live_turn(&harness, &agent, task("go"), move |request| {
        request.workspace.directory = work;
        request.workspace.exchange =
            Some(scope(Arc::new(Refusing(crate::git_exchange::ERR_NO_TOKEN))));
    });

    assert_eq!(
        run.result.unwrap_err(),
        ConnectedTurnError::ProtocolLaunchFailed(ProtocolLaunchFailure {
            code: crate::git_exchange::ERR_NO_TOKEN.into(),
            message: None,
        })
    );
    assert_eq!(agent.opens(), 0);
}

/// An agent that pushes one descending commit and then ends its prompt as
/// `end` says: `cancelled` after the author's cancel, or another stop reason.
fn pushing_then_ending(
    f: &Fixture,
    end: &'static str,
    cancel: Option<CancellationToken>,
) -> Arc<FakeAgent> {
    let (remote_path, scratch) = (f.remote.path.clone(), f.agent.clone());
    FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("sess-1").await;
        let (id, _) = agent.prompt().await;
        git::push_to_branch(&remote_path, &scratch, BRANCH, &[("src/new.rs", Some("x\n"))]);
        if let Some(cancel) = cancel {
            cancel.cancel();
            while agent.next().await.expect("open")["method"] != "session/cancel" {}
        }
        agent.say("sess-1", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": end }));
        agent.drain().await;
    }))
}

// GBX-FR-YTPA, EAP-FR-GIDX: a work turn that ends cancelled, or failed
// (`max_tokens` gives a failed answer), after the agent pushed a tip that
// descends from the snapshot applies nothing: only a completed turn writes
// to the working copy.
#[test]
fn a_turn_that_does_not_complete_applies_nothing() {
    for (end, cancelled, outcome) in [
        ("cancelled", true, ProcessOutcome::Cancelled),
        ("max_tokens", false, ProcessOutcome::Completed),
    ] {
        let f = git::fixture();
        let harness = exchange_harness(&f);
        let token = CancellationToken::new();
        let agent = pushing_then_ending(&f, end, cancelled.then(|| token.clone()));
        let (work, remote) = (f.work.clone(), bare(&f));
        let run = run_live_turn(&harness, &agent, task("go"), move |request| {
            request.cancellation = token;
            request.workspace.directory = work;
            request.workspace.exchange = Some(scope(remote));
        });
        let summaries = exchange_summaries(&run);
        let done = run.result.expect("a result");
        assert_eq!(done.process_outcome, outcome, "{end}");
        if !cancelled {
            assert!(done.response.and_then(|r| r.failure).is_some(), "{end}: a failed answer");
        }
        assert!(git::remote_branch(&f, BRANCH).is_some());
        assert_eq!(git::read(&f.work, "src/new.rs"), None, "{end}: nothing is written");
        assert_eq!(summaries.len(), 1, "{end}: only the push: {summaries:?}");
    }
}
