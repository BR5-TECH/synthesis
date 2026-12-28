//! The background commit and push of the `synthesis` branch.
//!
//! A change under the storage root is committed to the branch inside the hidden
//! worktree and then pushed. Both steps wait for a quiet moment, run on one
//! thread of their own, and fail without any effect on the author's action: a
//! failure shows in the status and the step is tried again with a growing wait.
//! The steps never touch the author's index or working tree, never force a push
//! and never choose a side of a conflict.
//!
//! The steps are plain functions over a repository so a test runs them without
//! a thread. [`Worker`] adds the waiting.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use git2::{BranchType, IndexAddOption, Oid, Repository, RepositoryState};

use super::repo::{open_store, signature_of};
use super::shares::{changes_held, commit_shared, Shares};
use super::status::{SyncPhase, SyncState};
use super::BRANCH;
use crate::log_fields;
use crate::logging::{self, Domain};

/// How long each step waits, and how long a failed push waits to be tried
/// again.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// The quiet time before a change is committed.
    pub commit_debounce: Duration,
    /// The quiet time between a commit and its push.
    pub push_debounce: Duration,
    /// The first wait after a failure.
    pub retry_first: Duration,
    /// The longest wait after repeated failures.
    pub retry_max: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            commit_debounce: Duration::from_millis(1500),
            push_debounce: Duration::from_secs(5),
            retry_first: Duration::from_secs(30),
            retry_max: Duration::from_secs(600),
        }
    }
}

impl Timing {
    /// The wait after `failures` failures in a row: doubled each time, capped.
    pub fn backoff(&self, failures: u32) -> Duration {
        let factor = 1u32.checked_shl(failures.saturating_sub(1).min(16)).unwrap_or(u32::MAX);
        self.retry_first.saturating_mul(factor).min(self.retry_max)
    }
}

/// What a commit step did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitOutcome {
    /// Nothing differed from the branch.
    Nothing,
    /// One commit was made.
    Committed,
}

/// The code of a commit step that cannot run because Git holds a merge.
pub const REASON_CONFLICT: &str = "conflict";

/// The reason code of a commit step that cannot run: no authoring identity.
pub const REASON_NO_IDENTITY: &str = "no_identity";

/// Commit every change of the hidden worktree to the branch.
///
/// The index used is the index of the hidden worktree, which no checkout of the
/// author shares. The message holds the count of changed files and nothing
/// else. A repository with no authoring identity commits nothing: every file
/// stays on disk for a later commit.
pub fn commit_all(repo: &Repository) -> Result<CommitOutcome, String> {
    if repo.state() != RepositoryState::Clean {
        return Err(REASON_CONFLICT.to_string());
    }
    let signature = repo.signature().map_err(|_| REASON_NO_IDENTITY.to_string())?;
    let mut index = repo.index().map_err(|e| format!("index: {e}"))?;
    index
        .add_all(["*"].iter(), IndexAddOption::DEFAULT, None)
        .map_err(|e| format!("stage: {e}"))?;
    index.update_all(["*"].iter(), None).map_err(|e| format!("stage: {e}"))?;
    index.write().map_err(|e| format!("index write: {e}"))?;
    let tree_id = index.write_tree().map_err(|e| format!("tree: {e}"))?;
    let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
    if parent.as_ref().is_some_and(|commit| commit.tree_id() == tree_id) {
        return Ok(CommitOutcome::Nothing);
    }
    let tree = repo.find_tree(tree_id).map_err(|e| format!("tree: {e}"))?;
    let parent_tree = parent.as_ref().and_then(|commit| commit.tree().ok());
    let changed = repo
        .diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), None)
        .map(|diff| diff.deltas().len())
        .unwrap_or(0);
    let message = format!("synthesis: update {changed} files");
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repo.commit(Some("HEAD"), &signature, &signature, &message, &tree, &parents)
        .map_err(|e| format!("commit: {e}"))?;
    Ok(CommitOutcome::Committed)
}

/// How many commits of the local branch the remote does not hold.
pub fn pending_commits(repo: &Repository, remote: &str) -> u32 {
    let Some(local) = super::repo::local_tip(repo) else {
        return 0;
    };
    match super::repo::remote_tip(repo, remote) {
        Some(remote_tip) => repo
            .graph_ahead_behind(local, remote_tip)
            .map(|(ahead, _)| u32::try_from(ahead).unwrap_or(u32::MAX))
            .unwrap_or(0),
        None => count_commits(repo, local),
    }
}

fn count_commits(repo: &Repository, tip: Oid) -> u32 {
    let Ok(mut walk) = repo.revwalk() else {
        return 0;
    };
    if walk.push(tip).is_err() {
        return 0;
    }
    u32::try_from(walk.count()).unwrap_or(u32::MAX)
}

/// Why a push did not happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PushError {
    /// The remote refused the update because it holds commits the branch lacks.
    Rejected,
    /// The remote could not be reached or refused the credential.
    Failed(String),
}

/// Push the local branch to the remote. Never forces.
pub fn push_branch(
    repo: &Repository,
    remote_name: &str,
    token: Option<&str>,
) -> Result<(), PushError> {
    let mut remote = repo
        .find_remote(remote_name)
        .map_err(|_| PushError::Failed("no_remote_configured".to_string()))?;
    let rejection = std::cell::RefCell::new(None::<String>);
    let mut callbacks = git2::RemoteCallbacks::new();
    crate::git::install_credentials(&mut callbacks, token);
    callbacks.push_update_reference(|_reference, status| {
        if let Some(reason) = status {
            *rejection.borrow_mut() = Some(reason.to_string());
        }
        Ok(())
    });
    let mut options = git2::PushOptions::new();
    options.remote_callbacks(callbacks);
    // No leading plus: the refspec never forces.
    let refspec = format!("refs/heads/{BRANCH}:refs/heads/{BRANCH}");
    remote.push(&[refspec.as_str()], Some(&mut options)).map_err(|e| {
        if e.code() == git2::ErrorCode::NotFastForward
            || e.message().to_lowercase().contains("fast-forward")
        {
            PushError::Rejected
        } else {
            PushError::Failed(crate::git::classify_transfer_error(&e))
        }
    })?;
    drop(options);
    if rejection.borrow().is_some() {
        return Err(PushError::Rejected);
    }
    set_upstream(repo, remote_name);
    Ok(())
}

/// Make the remote branch the upstream of the local one, when it is not.
fn set_upstream(repo: &Repository, remote_name: &str) {
    if let Ok(mut local) = repo.find_branch(BRANCH, BranchType::Local) {
        if local.upstream().is_err() {
            let _ = local.set_upstream(Some(&format!("{remote_name}/{BRANCH}")));
        }
    }
}

/// What joining the remote branch into the local one did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinOutcome {
    /// The local branch already holds everything of the remote branch.
    UpToDate,
    /// The local branch moved to the remote tip.
    FastForwarded,
    /// A merge commit joined the two.
    Merged,
    /// Git could not merge. The merge state stays in the hidden worktree.
    Conflict,
    /// The remote changes a draft that is held here. Nothing moved.
    Waiting,
}

/// Join `refs/remotes/<remote>/synthesis` into the local branch, in the hidden
/// worktree. The caller fetched the remote branch before.
///
/// A write can land in the worktree while the caller waited for the network.
/// The join commits it first, so it is part of the branch and no checkout
/// reaches it. The fast-forward then uses a safe checkout: where a file is
/// dirty and the remote changes it, the join fails, and the next tick commits
/// the file and tries again.
pub fn join_remote(repo: &Repository, remote_name: &str) -> Result<JoinOutcome, String> {
    // The checkout of a joined file and a save of it follow one another.
    let _sequence = crate::git::write_guard::off_main::in_sequence();
    let pass = commit_shared(repo, &Shares::default())?;
    let theirs = repo
        .find_reference(&format!("refs/remotes/{remote_name}/{BRANCH}"))
        .map_err(|e| format!("remote branch: {e}"))?;
    let annotated =
        repo.reference_to_annotated_commit(&theirs).map_err(|e| format!("remote commit: {e}"))?;
    let (analysis, _) = repo.merge_analysis(&[&annotated]).map_err(|e| format!("analysis: {e}"))?;
    if analysis.is_up_to_date() {
        return Ok(JoinOutcome::UpToDate);
    }
    if changes_held(repo, annotated.id(), &pass.held).map_err(|e| format!("held drafts: {e}"))? {
        return Ok(JoinOutcome::Waiting);
    }
    if analysis.is_fast_forward() {
        fast_forward_safely(repo, annotated.id())?;
        return Ok(JoinOutcome::FastForwarded);
    }
    let mut merge_options = git2::MergeOptions::new();
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.safe();
    repo.merge(&[&annotated], Some(&mut merge_options), Some(&mut checkout))
        .map_err(|e| format!("merge: {e}"))?;
    merge_plans(repo, annotated.id()).map_err(|e| format!("plan: {e}"))?;
    let mut index = repo.index().map_err(|e| format!("index: {e}"))?;
    if index.has_conflicts() {
        return Ok(JoinOutcome::Conflict);
    }
    let tree_id = index.write_tree().map_err(|e| format!("tree: {e}"))?;
    let tree = repo.find_tree(tree_id).map_err(|e| format!("tree: {e}"))?;
    let signature = signature_of(repo)?;
    let ours = repo
        .head()
        .and_then(|head| head.peel_to_commit())
        .map_err(|e| format!("local commit: {e}"))?;
    let other = repo.find_commit(annotated.id()).map_err(|e| format!("remote commit: {e}"))?;
    repo.commit(
        Some("HEAD"),
        &signature,
        &signature,
        "synthesis: join the remote branch",
        &tree,
        &[&ours, &other],
    )
    .map_err(|e| format!("merge commit: {e}"))?;
    repo.cleanup_state().map_err(|e| format!("cleanup: {e}"))?;
    Ok(JoinOutcome::Merged)
}

/// SBY-FR-HVQI: merge each plan file that both sides changed by its items, in
/// place of what the merge of its text gave. SBY-FR-UVHN: a plan with a conflict
/// keeps the text of this computer on the disk, and the conflict in the index.
fn merge_plans(repo: &Repository, theirs: Oid) -> Result<(), git2::Error> {
    let ours = repo.head()?.peel_to_commit()?;
    // Two computers can each start the branch, and then no commit is common.
    let common = match repo.merge_base(ours.id(), theirs) {
        Ok(id) => Some(id),
        Err(e) if e.code() == git2::ErrorCode::NotFound => None,
        Err(e) => return Err(e),
    };
    let base = common.map(|id| repo.find_commit(id)?.tree()).transpose()?;
    let (our_tree, their_tree) = (ours.tree()?, repo.find_commit(theirs)?.tree()?);
    let changed = repo.diff_tree_to_tree(base.as_ref(), Some(&their_tree), None)?;
    let paths = changed.deltas().filter_map(|d| d.new_file().path().map(Path::to_path_buf));
    for path in paths.filter(|p| p.ends_with(crate::delivery::plan_file::PLAN_FLOW_ID)) {
        let entry = |tree: &git2::Tree<'_>| tree.get_path(&path).ok().map(|e| e.id());
        let (was, here, there) =
            (base.as_ref().and_then(entry), entry(&our_tree), entry(&their_tree));
        let (Some(here), Some(there)) = (here, there) else { continue };
        if was == Some(here) || here == there {
            continue;
        }
        let was = match was {
            Some(was) => Some(was),
            None => common_text(repo, &path, common, ours.id(), theirs)?,
        };
        let text = |id: Option<Oid>| match id {
            None => Ok(String::new()),
            Some(id) => {
                repo.find_blob(id).map(|blob| String::from_utf8_lossy(blob.content()).into_owned())
            }
        };
        let merged = super::plan_merge::merge(&text(was)?, &text(Some(here))?, &text(Some(there))?);
        let mut index = repo.index()?;
        // A clean text merge has no conflict to remove.
        let _ = index.conflict_remove(&path);
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.force().path(&path);
        match merged {
            Ok(text) => {
                index.add(&index_entry(&path, repo.blob(text.as_bytes())?, 0))?;
                index.write()?;
                repo.checkout_index(Some(&mut index), Some(&mut checkout))?;
                logging::log_info(
                    &logging::Unpublished,
                    &logging::BUFFER,
                    DOMAINS,
                    "the plan of two computers was merged",
                    log_fields! { "bytes" => text.len(), "common" => was.is_some() },
                );
            }
            Err(conflicts) => {
                index.add(&index_entry(&path, here, 0))?;
                repo.checkout_index(Some(&mut index), Some(&mut checkout))?;
                // The three sides stand in the index as Git leaves a conflict.
                index.remove(&path, 0)?;
                for (id, stage) in [(was, 1), (Some(here), 2), (Some(there), 3)] {
                    if let Some(id) = id {
                        index.add(&index_entry(&path, id, stage))?;
                    }
                }
                index.write()?;
                logging::log_warn(
                    &logging::Unpublished,
                    &logging::BUFFER,
                    DOMAINS,
                    "the plan has a conflict",
                    log_fields! { "conflicts" => conflicts },
                );
            }
        }
    }
    Ok(())
}

/// SBY-FR-HVQI: the newest text of `path` that both sides had since `common`. Two
/// computers that each took over one old plan have it, and no common commit has.
fn common_text(
    repo: &Repository,
    path: &Path,
    common: Option<Oid>,
    ours: Oid,
    theirs: Oid,
) -> Result<Option<Oid>, git2::Error> {
    let texts = |tip: Oid| -> Result<Vec<Oid>, git2::Error> {
        let mut walk = repo.revwalk()?;
        walk.set_sorting(git2::Sort::TOPOLOGICAL)?;
        walk.push(tip)?;
        if let Some(common) = common {
            walk.hide(common)?;
        }
        let mut found = Vec::new();
        for id in walk {
            let tree = repo.find_commit(id?)?.tree()?;
            found.extend(tree.get_path(path).ok().map(|entry| entry.id()));
        }
        Ok(found)
    };
    let there = texts(theirs)?;
    Ok(texts(ours)?.into_iter().find(|text| there.contains(text)))
}

/// An index entry of a file, with the stage of its side.
fn index_entry(path: &Path, id: Oid, stage: u16) -> git2::IndexEntry {
    git2::IndexEntry {
        ctime: git2::IndexTime::new(0, 0),
        mtime: git2::IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode: 0o100_644,
        uid: 0,
        gid: 0,
        file_size: 0,
        id,
        flags: stage << 12,
        flags_extended: 0,
        path: path.to_string_lossy().replace('\\', "/").into_bytes(),
    }
}

/// Move the local branch and the worktree to `target`, which holds the local
/// tip. A file that differs from the local tip and that the move would change
/// stops it with an error, and nothing is overwritten. The files are updated
/// before the branch moves, so a failed checkout leaves the branch where it was.
fn fast_forward_safely(repo: &Repository, target: git2::Oid) -> Result<(), String> {
    let commit = repo.find_commit(target).map_err(|e| format!("remote commit: {e}"))?;
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.safe();
    repo.checkout_tree(commit.as_object(), Some(&mut checkout))
        .map_err(|e| format!("checkout: {e}"))?;
    let mut local = repo
        .find_reference(&format!("refs/heads/{BRANCH}"))
        .map_err(|e| format!("local branch: {e}"))?;
    local.set_target(target, "synthesis: fast-forward").map_err(|e| e.to_string())?;
    Ok(())
}

/// What one push step ended in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PushEnd {
    /// The remote holds every commit.
    Synced,
    /// The step failed and is tried again.
    Failed(String),
    /// Git could not merge the remote branch. The step waits for the author.
    Conflict,
    /// The remote changes a held draft. The step waits for a share.
    Waiting,
}

/// One push step: push, and when the remote refused for a diverged branch, fetch,
/// join and push once more.
pub fn push_step(store_dir: &Path, remote_name: &str, token: Option<&str>) -> PushEnd {
    let end = push_attempt(store_dir, remote_name, token);
    match end {
        PushEnd::Failed(reason) if reason == "remote_rejected" || reason == "other" => {
            let ref_conflict = open_store(store_dir)
                .map(|repo| super::repo::remote_has_legacy_refs(&repo, remote_name, token))
                .unwrap_or(false);
            PushEnd::Failed(
                if ref_conflict { "remote_ref_conflict" } else { reason.as_str() }.into(),
            )
        }
        other => other,
    }
}

/// The reason code of a transfer failure: a fixed word that carries no remote
/// address and no credential.
fn transfer_reason(code: &str) -> String {
    if code == crate::github_tokens::ERR_INVALID_TOKEN || code.contains("token") {
        "auth".to_string()
    } else if code == crate::github_tokens::ERR_GITHUB_UNREACHABLE {
        "network".to_string()
    } else {
        "other".to_string()
    }
}

fn push_attempt(store_dir: &Path, remote_name: &str, token: Option<&str>) -> PushEnd {
    let repo = match open_store(store_dir) {
        Ok(repo) => repo,
        Err(_) => return PushEnd::Failed("other".to_string()),
    };
    if repo.state() != RepositoryState::Clean {
        return PushEnd::Conflict;
    }
    match push_branch(&repo, remote_name, token) {
        Ok(()) => return PushEnd::Synced,
        Err(PushError::Failed(code)) => return PushEnd::Failed(transfer_reason(&code)),
        Err(PushError::Rejected) => {}
    }
    if let Err(code) = super::repo::fetch_branch(&repo, remote_name, token) {
        return PushEnd::Failed(transfer_reason(&code));
    }
    match join_remote(&repo, remote_name) {
        Ok(JoinOutcome::Conflict) => return PushEnd::Conflict,
        Ok(JoinOutcome::Waiting) => return PushEnd::Waiting,
        Ok(_) => {}
        Err(_) => return PushEnd::Failed("other".to_string()),
    }
    match push_branch(&repo, remote_name, token) {
        Ok(()) => PushEnd::Synced,
        Err(PushError::Rejected) => PushEnd::Failed("remote_rejected".to_string()),
        Err(PushError::Failed(code)) => PushEnd::Failed(transfer_reason(&code)),
    }
}

/// A message the worker is told about.
#[derive(Debug)]
pub enum Msg {
    /// A file under the storage root changed.
    Changed,
    /// Share one draft now.
    Share(String),
    /// Share every held draft now.
    ShareAll,
    /// Try the push now.
    Retry,
    /// Commit what waits now, and tell when it is done.
    Flush(Sender<()>),
    /// End the thread.
    Stop,
}

/// How long a caller waits for a commit. Its files are on the disk in any case.
const FLUSH_LIMIT: Duration = Duration::from_secs(20);

/// The handle that sends to the background thread.
#[derive(Clone)]
pub struct Worker {
    sender: Sender<Msg>,
}

impl Worker {
    /// Tell the worker that something changed. Never blocks and never fails.
    pub fn changed(&self) {
        let _ = self.sender.send(Msg::Changed);
    }

    /// Commit one draft now, then push. Never blocks and never fails.
    pub fn share(&self, draft_id: &str) {
        let _ = self.sender.send(Msg::Share(draft_id.to_string()));
    }

    /// Commit every held draft now, then push.
    pub fn share_all(&self) {
        let _ = self.sender.send(Msg::ShareAll);
    }

    /// Ask for a push now.
    pub fn retry(&self) {
        let _ = self.sender.send(Msg::Retry);
    }

    /// PMV-FR-VPTL: commit what waits, and wait for it.
    pub fn flush(&self) {
        let (done, ready) = mpsc::channel();
        if self.sender.send(Msg::Flush(done)).is_ok() {
            let _ = ready.recv_timeout(FLUSH_LIMIT);
        }
    }

    /// End the thread.
    pub fn stop(&self) {
        let _ = self.sender.send(Msg::Stop);
    }
}

#[cfg(test)]
impl Worker {
    /// A handle with no thread, and the messages that it is sent.
    pub(crate) fn recording() -> (Worker, mpsc::Receiver<Msg>) {
        let (sender, receiver) = mpsc::channel();
        (Worker { sender }, receiver)
    }
}

/// Everything the thread reads that does not change while it runs.
pub struct WorkerConfig {
    pub store_dir: PathBuf,
    pub remote_name: Option<String>,
    pub timing: Timing,
}

/// What the thread asks of its owner.
pub trait Host: Send + 'static {
    /// The token for the remote, resolved at the moment of the push.
    fn token(&self) -> Option<String>;
    /// Publish a new sync state.
    fn publish(&self, state: SyncState);
    /// Write a record.
    fn record(&self, level: logging::LogLevel, message: &str, fields: logging::Fields);
}

/// Start the thread.
pub fn spawn(config: WorkerConfig, host: impl Host) -> Worker {
    let (sender, receiver) = mpsc::channel();
    let worker = Worker { sender };
    // Check the branch once at the start: a commit or a push may be owed from a
    // session that ended before it ran.
    worker.changed();
    let _ = std::thread::Builder::new()
        .name("synthesis-sync".to_string())
        .spawn(crate::project_scope::context::wrap_fn(move || run(receiver, config, host)));
    worker
}

fn now_rfc3339() -> String {
    crate::notes::timestamps::now_rfc3339()
}

/// The state that the thread published last, with the count of held drafts.
struct Board<H: Host> {
    host: H,
    last: SyncState,
    held: u32,
}

impl<H: Host> Board<H> {
    fn publish(&mut self, state: SyncState) {
        self.last = SyncState { held_drafts: self.held, ..state };
        self.host.publish(self.last.clone());
    }

    /// Whether the last state stands until an attempt succeeds (SBY-FR-FBSE).
    fn waits(&self) -> bool {
        matches!(self.last.state, SyncPhase::Failed | SyncPhase::Conflict | SyncPhase::Waiting)
    }

    /// Publish after a pass that owes no push. A state that waits for something
    /// else stays, and every other state is `synced`.
    fn publish_idle(&mut self) {
        let last = self.last.clone();
        self.publish(if self.waits() {
            last
        } else {
            state_of(SyncPhase::Synced, last.last_attempt_at)
        });
    }
}

fn state_of(state: SyncPhase, last_attempt_at: Option<String>) -> SyncState {
    SyncState { state, last_attempt_at, ..SyncState::default() }
}

fn run(receiver: mpsc::Receiver<Msg>, config: WorkerConfig, host: impl Host) {
    let WorkerConfig { store_dir, remote_name, timing } = config;
    let mut board = Board { host, last: SyncState::default(), held: 0 };
    let mut shares = Shares::default();
    let mut commit_at: Option<Instant> = None;
    let mut push_at: Option<Instant> = None;
    let mut failures: u32 = 0;
    let mut halted_by_conflict = false;
    // The first pass always pushes: that step also fetches what the remote
    // holds (SBY-FR-BGEY).
    let mut first = true;
    loop {
        let deadline = [commit_at, push_at].into_iter().flatten().min();
        let received = match deadline {
            Some(at) => receiver.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match received {
            // SBY-FR-MLQN: a change that waits for its commit does not wait for the
            // next open. The push is tried again then.
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => {
                if commit_at.is_some() {
                    let _ = open_store(&store_dir).and_then(|repo| commit_shared(&repo, &shares));
                }
                return;
            }
            // PMV-FR-VPTL.
            Ok(Msg::Flush(done)) => {
                // The next pass sees the commit and owes its push, as for each other one.
                let pass = open_store(&store_dir).and_then(|repo| commit_shared(&repo, &shares));
                if let Ok(pass) = pass {
                    shares = Shares::default();
                    if pass.outcome == CommitOutcome::Committed {
                        commit_at = commit_at.or(Some(Instant::now() + timing.commit_debounce));
                    }
                }
                let _ = done.send(());
            }
            Ok(Msg::Changed) => {
                commit_at = Some(Instant::now() + timing.commit_debounce);
            }
            Ok(Msg::Share(id)) => {
                shares.add(id);
                commit_at = Some(Instant::now());
            }
            Ok(Msg::ShareAll) => {
                shares.add_all();
                commit_at = Some(Instant::now());
            }
            Ok(Msg::Retry) => {
                halted_by_conflict = false;
                failures = 0;
                push_at = Some(Instant::now());
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        if commit_at.is_some_and(|at| at <= now) {
            commit_at = None;
            match open_store(&store_dir).and_then(|repo| commit_shared(&repo, &shares)) {
                Ok(pass) => {
                    shares = Shares::default();
                    // A pass that commits shows that the merge state ended
                    // (SBY-FR-NDLS), so the push that it stopped is owed.
                    if std::mem::take(&mut halted_by_conflict) {
                        first = true;
                        board.last = SyncState::default();
                    }
                    board.held = u32::try_from(pass.held.len()).unwrap_or(u32::MAX);
                    let committed = pass.outcome == CommitOutcome::Committed;
                    if committed {
                        board.host.record(
                            logging::LogLevel::Info,
                            "synthesis branch committed",
                            log_fields! { "held_drafts" => board.held },
                        );
                    }
                    if let Some(remote) = remote_name.as_deref().filter(|_| !halted_by_conflict) {
                        let owed =
                            push_at.is_none() && (first || pending_of(&store_dir, remote) > 0);
                        if committed || owed {
                            push_at = Some(Instant::now() + timing.push_debounce);
                        }
                        first = false;
                        if push_at.is_none() || board.waits() {
                            board.publish_idle();
                        }
                    }
                }
                Err(reason) if reason == REASON_CONFLICT => {
                    halted_by_conflict = true;
                    board.publish(conflict_state(&store_dir, remote_name.as_deref()));
                    continue;
                }
                Err(reason) if reason == REASON_NO_IDENTITY => {
                    board.publish(SyncState {
                        reason: Some(REASON_NO_IDENTITY.to_string()),
                        ..state_of(SyncPhase::Unavailable, Some(now_rfc3339()))
                    });
                    continue;
                }
                Err(_) => {
                    failures += 1;
                    commit_at = Some(Instant::now() + timing.backoff(failures));
                    board.publish(failed_state(&store_dir, remote_name.as_deref(), "other"));
                    board.host.record(
                        logging::LogLevel::Warn,
                        "synthesis branch commit failed",
                        log_fields! { "failures" => failures },
                    );
                    continue;
                }
            }
        }
        let Some(remote) = remote_name.as_deref() else {
            board.publish(SyncState {
                reason: Some("no_remote".to_string()),
                ..state_of(SyncPhase::LocalOnly, Some(now_rfc3339()))
            });
            push_at = None;
            continue;
        };
        if halted_by_conflict {
            push_at = None;
            continue;
        }
        if push_at.is_some_and(|at| at <= Instant::now()) {
            push_at = None;
            board.publish(SyncState {
                pending_commits: pending_of(&store_dir, remote),
                ..state_of(SyncPhase::Pushing, Some(now_rfc3339()))
            });
            let token = board.host.token();
            match push_step(&store_dir, remote, token.as_deref()) {
                PushEnd::Synced => {
                    failures = 0;
                    board.publish(state_of(SyncPhase::Synced, Some(now_rfc3339())));
                }
                PushEnd::Conflict => {
                    halted_by_conflict = true;
                    board.publish(conflict_state(&store_dir, Some(remote)));
                    board.host.record(
                        logging::LogLevel::Warn,
                        "synthesis branch has a conflict",
                        log_fields! {},
                    );
                }
                PushEnd::Waiting => {
                    failures = 0;
                    push_at = Some(Instant::now() + timing.retry_max);
                    board.publish(SyncState {
                        pending_commits: pending_of(&store_dir, remote),
                        ..state_of(SyncPhase::Waiting, Some(now_rfc3339()))
                    });
                    board.host.record(
                        logging::LogLevel::Info,
                        "synthesis branch waits for a share of a held draft",
                        log_fields! {},
                    );
                }
                PushEnd::Failed(reason) => {
                    failures += 1;
                    push_at = Some(Instant::now() + timing.backoff(failures));
                    board.publish(failed_state(&store_dir, Some(remote), &reason));
                    board.host.record(
                        logging::LogLevel::Warn,
                        "synthesis branch push failed",
                        log_fields! { "reason" => reason, "failures" => failures },
                    );
                }
            }
        } else if push_at.is_some() && !board.waits() {
            let pending_commits = pending_of(&store_dir, remote);
            if pending_commits > 0 {
                board.publish(SyncState { pending_commits, ..state_of(SyncPhase::Pending, None) });
            }
        }
    }
}

fn pending_of(store_dir: &Path, remote: &str) -> u32 {
    open_store(store_dir).map(|repo| pending_commits(&repo, remote)).unwrap_or(0)
}

fn failed_state(store_dir: &Path, remote: Option<&str>, reason: &str) -> SyncState {
    SyncState {
        pending_commits: remote.map(|name| pending_of(store_dir, name)).unwrap_or(0),
        reason: Some(reason.to_string()),
        ..state_of(SyncPhase::Failed, Some(now_rfc3339()))
    }
}

fn conflict_state(store_dir: &Path, remote: Option<&str>) -> SyncState {
    SyncState {
        pending_commits: remote.map(|name| pending_of(store_dir, name)).unwrap_or(0),
        reason: Some(REASON_CONFLICT.to_string()),
        ..state_of(SyncPhase::Conflict, Some(now_rfc3339()))
    }
}

/// The domain a record of this module carries.
pub const DOMAINS: &[Domain] = &[Domain::Backend, Domain::Remote];

#[cfg(test)]
pub(crate) mod tests;
