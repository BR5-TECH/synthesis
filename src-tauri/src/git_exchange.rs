//! Git branch exchange (`../specifications/core/GBX-git-branch-exchange.md`).
//!
//! A remote agent cannot read the working copy of a run. Before a turn, the
//! executor makes a **snapshot commit** of the execution directory and
//! force-pushes it to the run's exchange branch on the project remote. After a
//! completed work turn, it fetches the branch and writes what the agent added
//! to the execution directory as uncommitted changes. HEAD does not move.
//!
//! Every operation goes through libgit2, so no `git` executable is needed on
//! the host. The remote is behind [`ExchangeRemote`], so the tests use a local
//! bare repository and no GitHub. The secret is given to libgit2 through its
//! credential callback alone: it is in no URL, argument, log record, or error
//! (GBX-FR-LXZE).
//!
//! Two private refs keep the objects of a run reachable and tell the cleanup
//! that a run pushed an exchange branch: the snapshot under
//! `refs/synthesis/exchange/<run_id>`, and the fetched tip under
//! `refs/synthesis/exchange-tip/<run_id>`. A run that never pushed has no
//! snapshot ref, so its cleanup makes no network request.

use std::path::Path;

use crate::agentic::SecretString;
use crate::log_fields;
use crate::logging::{self, Domain, LogBuffer, LogLevel, LogSink};

mod github;
mod snapshot;
mod transfer;

#[cfg(test)]
mod safety_tests;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

pub use github::{github_exchange_url, GithubExchangeRemote};

/// GBX-FR-WTHN: the prefix of every exchange branch.
pub const BRANCH_PREFIX: &str = "synthesis-work/exchange/";

/// GBX-FR-QOAP: the project has no GitHub `origin` remote.
pub const ERR_NO_REMOTE: &str = "exchange_no_remote";
/// GBX-FR-LXZE: no GitHub token resolves for the host of the remote.
pub const ERR_NO_TOKEN: &str = "exchange_no_token";
/// GBX-FR-NOQC: the remote refused the push.
pub const ERR_PUSH_REJECTED: &str = "exchange_push_rejected";
/// GBX-FR-NOQC: the fetch failed.
pub const ERR_FETCH_FAILED: &str = "exchange_fetch_failed";
/// GBX-FR-JTIA: the fetched tip does not descend from the snapshot.
pub const ERR_DIVERGED: &str = "exchange_diverged";
/// GBX-FR-JTIA: the exchange branch is not on the remote.
pub const ERR_BRANCH_MISSING: &str = "exchange_branch_missing";
/// GBX-FR-VKRT: the local repository could not make the snapshot, or could
/// not write the difference to the execution directory.
pub const ERR_LOCAL_FAILED: &str = "exchange_local_failed";
/// GBX-FR-SWQM: a path of the difference is not safe to write.
pub const ERR_UNSAFE_PATH: &str = "exchange_unsafe_path";

/// GBX-FR-NOQC: a remote's message is cut to this many characters.
pub const MESSAGE_LIMIT: usize = 300;

/// The prefix of the private ref that holds the snapshot of a run.
const SNAPSHOT_REF_PREFIX: &str = "refs/synthesis/exchange/";
/// The prefix of the private ref that holds the merged base of an updated run.
const UPDATE_BASE_REF_PREFIX: &str = "refs/synthesis/update/";

/// RBU contract surface: the ref of the merged base of `run_id`.
pub(crate) fn update_base_ref(run_id: &str) -> String {
    format!("{UPDATE_BASE_REF_PREFIX}{run_id}")
}

/// The prefix of the private ref that holds the fetched tip of a run.
const TIP_REF_PREFIX: &str = "refs/synthesis/exchange-tip/";

/// The domains of every record of this module (GBX-FR-FMGL).
const DOMAINS: [Domain; 2] = [Domain::Backend, Domain::Remote];

/// GBX-FR-WTHN: the exchange branch of a run.
pub fn exchange_branch(run_id: &str) -> String {
    format!("{BRANCH_PREFIX}{run_id}")
}

fn snapshot_ref(run_id: &str) -> String {
    format!("{SNAPSHOT_REF_PREFIX}{run_id}")
}

fn tip_ref(run_id: &str) -> String {
    format!("{TIP_REF_PREFIX}{run_id}")
}

/// Why an exchange step did not complete (GBX contract surface).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExchangeError {
    /// One of the `ERR_*` codes of this module.
    pub code: &'static str,
    /// The remote's message, on one line, cut to [`MESSAGE_LIMIT`]
    /// characters, with every secret masked (GBX-FR-NOQC). Never a URL with
    /// user info.
    pub message: Option<String>,
}

impl ExchangeError {
    pub(crate) fn new(code: &'static str) -> Self {
        ExchangeError { code, message: None }
    }

    /// GBX-FR-VKRT: `exchange_local_failed` with the cause on one line: the
    /// class and code of the libgit2 error and the first line of its
    /// message, with every path and secret left out.
    pub(crate) fn local(error: &git2::Error, secrets: &[&str]) -> Self {
        ExchangeError::with_message(ERR_LOCAL_FAILED, &local_cause(error), secrets)
    }

    fn with_message(code: &'static str, message: &str, secrets: &[&str]) -> Self {
        let masked = crate::implementation_agents::protocol::mask_secrets(
            &crate::git::push::redact_credentials(message),
            secrets,
        );
        let line = crate::protocol_exec::acp::one_line(&masked, MESSAGE_LIMIT);
        ExchangeError { code, message: (!line.is_empty()).then_some(line) }
    }
}

/// GBX-FR-VKRT: the cause of a local failure on one line. A word that holds
/// a path separator is a path, and is replaced.
pub(crate) fn local_cause(error: &git2::Error) -> String {
    let first = error.message().lines().next().unwrap_or_default();
    let words: Vec<&str> = first
        .split_whitespace()
        .map(|word| if word.contains(['/', '\\']) { "<path>" } else { word })
        .collect();
    format!("{:?}/{:?}: {}", error.class(), error.code(), words.join(" "))
}

/// Where the exchange branch lives, as one turn reaches it.
pub struct ExchangeEndpoint {
    /// The URL libgit2 transfers to. In production the HTTPS URL of the
    /// GitHub repository; in a test a local bare repository.
    pub transfer_url: String,
    /// GBX-FR-WDNS: the HTTPS URL of the repository with no user info, which
    /// the agent clones.
    pub repository_url: String,
    /// GBX-FR-LXZE: the secret for the remote's host. Given to libgit2 through
    /// its credential callback alone.
    pub token: Option<SecretString>,
}

/// GBX-FR-QOAP, GBX-FR-LXZE: resolves the remote and the secret of one
/// execution directory. A seam, so a test uses a local bare repository.
pub trait ExchangeRemote: Send + Sync {
    /// The endpoint, or `exchange_no_remote` or `exchange_no_token`.
    fn endpoint(&self, directory: &Path) -> Result<ExchangeEndpoint, ExchangeError>;
}

/// GBX-FR-WDNS: what a turn needs to tell the agent where to work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExchangeTicket {
    pub run_id: String,
    pub repository_url: String,
    pub branch: String,
    /// The snapshot commit, in full hex.
    pub base_commit: String,
}

impl ExchangeTicket {
    /// GBX-FR-WDNS: the `exchange` object of the turn's input.
    pub fn input_value(&self) -> serde_json::Value {
        serde_json::json!({
            "repository_url": self.repository_url,
            "branch": self.branch,
            "base_commit": self.base_commit,
        })
    }
}

/// GBX contract surface: what one apply did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExchangeApplied {
    /// The commits the agent added on top of the snapshot.
    pub commits: u32,
    /// The files the difference changed.
    pub files: u32,
    /// The fetched tip, in full hex.
    pub tip: String,
}

/// GBX-FR-YTPA, GBX-FR-EVMK: which kind of turn an apply follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExchangeTurn {
    /// A `work` or `merge_work` turn: its tip is applied.
    Work,
    /// A `review` or `merge_review` turn: nothing is applied.
    Review,
}

/// GBX-FR-AKRE: the short form of a commit id for an activity.
pub fn short_id(oid: &str) -> &str {
    &oid[..oid.len().min(7)]
}

/// GBX-FR-FMGL: one record for one step. It names the run, the step, and the
/// outcome code. It holds no URL and no secret.
fn record<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    run_id: &str,
    step: &str,
    outcome: &Result<impl Sized, ExchangeError>,
    extra: logging::Fields,
) {
    let (level, code, cause) = match outcome {
        Ok(_) => (LogLevel::Info, "ok", None),
        Err(error) => (LogLevel::Warn, error.code, error.message.as_deref()),
    };
    let mut fields = log_fields! { "run_id" => run_id, "step" => step, "outcome" => code };
    // GBX-FR-VKRT, GBX-FR-NOQC: the cause is masked and on one line already.
    if let Some(cause) = cause {
        fields.extend(log_fields! { "cause" => cause });
    }
    fields.extend(extra);
    logging::log(sink, buffer, level, &DOMAINS, "git branch exchange step", fields);
}

/// GBX-FR-MRUE: make the snapshot commit of `directory` and force-push it as
/// the tip of the run's exchange branch.
///
/// The snapshot's tree holds every uncommitted change, leaves out what the
/// repository's ignore rules and `ignored` leave out, and has HEAD as its only
/// parent. The working copy, its index, and HEAD do not change.
pub fn prepare_exchange<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    remote: &dyn ExchangeRemote,
    run_id: &str,
    directory: &Path,
    ignored: &dyn Fn(&str) -> bool,
) -> Result<ExchangeTicket, ExchangeError> {
    let outcome = prepare_inner(remote, run_id, directory, ignored);
    let extra = match &outcome {
        Ok(ticket) => log_fields! { "base_commit" => short_id(&ticket.base_commit) },
        Err(_) => log_fields! {},
    };
    record(sink, buffer, run_id, "push_snapshot", &outcome, extra);
    outcome
}

fn prepare_inner(
    remote: &dyn ExchangeRemote,
    run_id: &str,
    directory: &Path,
    ignored: &dyn Fn(&str) -> bool,
) -> Result<ExchangeTicket, ExchangeError> {
    let endpoint = remote.endpoint(directory)?;
    let token = endpoint.token.as_ref().map(|t| t.expose().to_string());
    let secrets: Vec<&str> = token.iter().map(String::as_str).collect();
    let local = |e: git2::Error| ExchangeError::local(&e, &secrets);
    let repo = git2::Repository::open(directory).map_err(local)?;
    // GBX-FR-MRUE: the merged base of an updated run travels with the snapshot.
    let base = repo.refname_to_id(&update_base_ref(run_id)).ok();
    let commit = snapshot::snapshot_commit(&repo, ignored, base).map_err(local)?;
    repo.reference(&snapshot_ref(run_id), commit, true, "exchange snapshot").map_err(local)?;
    let branch = exchange_branch(run_id);
    transfer::push(&repo, &endpoint, &format!("+{}:refs/heads/{branch}", snapshot_ref(run_id)))?;
    Ok(ExchangeTicket {
        run_id: run_id.to_string(),
        repository_url: endpoint.repository_url,
        branch,
        base_commit: commit.to_string(),
    })
}

/// GBX-FR-YTPA, GBX-FR-JTIA, GBX-FR-EVMK: after a completed turn, fetch the
/// exchange branch and write the difference between the snapshot and the tip
/// to `directory` as uncommitted changes. `None` for a review turn, which
/// applies nothing.
pub fn apply_exchange<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    remote: &dyn ExchangeRemote,
    ticket: &ExchangeTicket,
    directory: &Path,
    ignored: &dyn Fn(&str) -> bool,
    turn: ExchangeTurn,
) -> Result<Option<ExchangeApplied>, ExchangeError> {
    if turn == ExchangeTurn::Review {
        let outcome: Result<(), ExchangeError> = Ok(());
        record(sink, buffer, &ticket.run_id, "apply_skipped", &outcome, log_fields! {});
        return Ok(None);
    }
    let fetched = fetch_tip(remote, ticket, directory);
    let extra = match &fetched {
        Ok((_, commits)) => log_fields! { "commits" => *commits },
        Err(_) => log_fields! {},
    };
    record(sink, buffer, &ticket.run_id, "fetch_tip", &fetched, extra);
    let (tip, commits) = fetched?;
    let applied = write_difference(ticket, directory, ignored, tip, commits);
    let extra = match &applied {
        Ok(applied) => log_fields! { "files" => applied.files, "tip" => short_id(&applied.tip) },
        Err(_) => log_fields! {},
    };
    record(sink, buffer, &ticket.run_id, "apply_tip", &applied, extra);
    applied.map(Some)
}

/// GBX-FR-YTPA, GBX-FR-JTIA: the fetched tip and the number of commits it
/// adds to the snapshot.
fn fetch_tip(
    remote: &dyn ExchangeRemote,
    ticket: &ExchangeTicket,
    directory: &Path,
) -> Result<(git2::Oid, u32), ExchangeError> {
    let endpoint = remote.endpoint(directory)?;
    let repo = git2::Repository::open(directory).map_err(|e| ExchangeError::local(&e, &[]))?;
    let snapshot =
        git2::Oid::from_str(&ticket.base_commit).map_err(|_| ExchangeError::new(ERR_DIVERGED))?;
    let tip = transfer::fetch(&repo, &endpoint, &ticket.branch, &tip_ref(&ticket.run_id))?
        .ok_or_else(|| ExchangeError::new(ERR_BRANCH_MISSING))?;
    if tip == snapshot {
        return Ok((tip, 0));
    }
    if !repo.graph_descendant_of(tip, snapshot).unwrap_or(false) {
        return Err(ExchangeError::new(ERR_DIVERGED));
    }
    let (ahead, _) =
        repo.graph_ahead_behind(tip, snapshot).map_err(|_| ExchangeError::new(ERR_DIVERGED))?;
    Ok((tip, ahead as u32))
}

/// GBX-FR-YTPA, GBX-FR-SWQM: write the difference to the working tree
/// alone. The index and HEAD do not change. A difference with a path that is
/// not safe writes nothing.
fn write_difference(
    ticket: &ExchangeTicket,
    directory: &Path,
    ignored: &dyn Fn(&str) -> bool,
    tip: git2::Oid,
    commits: u32,
) -> Result<ExchangeApplied, ExchangeError> {
    let local = |e: git2::Error| ExchangeError::local(&e, &[]);
    let repo = git2::Repository::open(directory).map_err(local)?;
    let snapshot = git2::Oid::from_str(&ticket.base_commit).map_err(local)?;
    if tip == snapshot {
        return Ok(ExchangeApplied { commits: 0, files: 0, tip: tip.to_string() });
    }
    let from = repo.find_commit(snapshot).and_then(|c| c.tree()).map_err(local)?;
    let to = repo.find_commit(tip).and_then(|c| c.tree()).map_err(local)?;
    let mut options = git2::DiffOptions::new();
    options.show_binary(true);
    let diff = repo.diff_tree_to_tree(Some(&from), Some(&to), Some(&mut options)).map_err(local)?;
    for delta in diff.deltas() {
        for file in [delta.old_file(), delta.new_file()] {
            let Some(path) = file.path() else { continue };
            let kept_out = |text: &str| {
                ignored(text)
                    || (repo.is_path_ignored(path).unwrap_or(false) && from.get_path(path).is_err())
            };
            if let Some(reason) = unsafe_path(path, file.mode(), kept_out) {
                return Err(ExchangeError {
                    code: ERR_UNSAFE_PATH,
                    message: Some(format!("a path of the difference is {reason}")),
                });
            }
        }
    }
    let files = diff.deltas().len() as u32;
    repo.apply(&diff, git2::ApplyLocation::WorkDir, None).map_err(local)?;
    Ok(ExchangeApplied { commits, files, tip: tip.to_string() })
}

/// GBX-FR-SWQM: why a path of the difference is not safe to write, or
/// `None`. The reason names no path. `kept_out` tells whether the run's
/// ignore rules keep the path out of the snapshot.
pub(crate) fn unsafe_path(
    path: &Path,
    mode: git2::FileMode,
    kept_out: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    use std::path::Component;
    let mut text = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                let part = part.to_string_lossy();
                if part.eq_ignore_ascii_case(".git") {
                    return Some("inside the repository metadata");
                }
                text.push(part.into_owned());
            }
            Component::CurDir => {}
            Component::ParentDir => return Some("outside the working copy"),
            Component::RootDir | Component::Prefix(_) => return Some("absolute"),
        }
    }
    if mode == git2::FileMode::Link {
        return Some("a symbolic link");
    }
    if kept_out(&text.join("/")) {
        return Some("kept out of the snapshot");
    }
    None
}

/// GBX-FR-PZLR: delete the exchange branch of `run_id` on the remote, and the
/// private refs of the run. `Ok(false)` where the run never pushed one, which
/// makes no network request. A failed delete is a `WARN` record, and the
/// caller changes nothing of the run for it.
pub fn delete_exchange_branch<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    remote: &dyn ExchangeRemote,
    directory: &Path,
    run_id: &str,
) -> Result<bool, ExchangeError> {
    let Ok(repo) = git2::Repository::open(directory) else {
        return Ok(false);
    };
    if repo.find_reference(&snapshot_ref(run_id)).is_err() {
        return Ok(false);
    }
    let outcome = remote.endpoint(directory).and_then(|endpoint| {
        transfer::push(&repo, &endpoint, &format!(":refs/heads/{}", exchange_branch(run_id)))
    });
    record(sink, buffer, run_id, "delete_branch", &outcome, log_fields! {});
    outcome?;
    for name in [snapshot_ref(run_id), tip_ref(run_id)] {
        if let Ok(mut reference) = repo.find_reference(&name) {
            let _ = reference.delete();
        }
    }
    Ok(true)
}
