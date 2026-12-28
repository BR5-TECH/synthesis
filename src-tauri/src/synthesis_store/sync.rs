//! The background commit and push of the `synthesis` branch.
//!
//! A change under the storage root is committed to the branch inside the hidden
//! worktree and then pushed. Both steps wait for a quiet moment, run on one
//! thread of their own, and fail without any effect on the author's action: a
//! failure shows in the status and the step is tried again with a growing wait.
//! The steps never touch the author's index or working tree and never force a push.
//! Two versions of one thing stop nothing: the shared one stays in use, and the other
//! one waits in the ledger (`CFR-synthesis-conflicts.md`).
//!
//! The steps are plain functions over a repository so a test runs them without
//! a thread. [`Worker`] adds the waiting.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use git2::{BranchType, IndexAddOption, Oid, Repository, RepositoryState};

use super::conflicts::arrive::{self, Line};
use super::conflicts::disk::Disk;
use super::conflicts::ledger::{kinds_of, Book, Ledger};
use super::conflicts::tree::{join_trees, TreeJoin};
use super::repo::{open_store, signature_of};
use super::shares::{commit_shared, touched, Shares};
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

/// The code of a commit step that cannot run because a person merges in the hidden
/// worktree with Git (SBY-FR-NDLS).
pub const REASON_MERGE: &str = "merge_open";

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
        return Err(REASON_MERGE.to_string());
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
}

/// Join `refs/remotes/<remote>/synthesis` into the local branch, in the hidden
/// worktree. The caller fetched the remote branch before.
///
/// A write can land in the worktree while the caller waited for the network.
/// The join commits it first, so it is part of the branch and no checkout
/// reaches it. The checkout is a safe one: where a file is dirty and the join
/// changes it, the join fails, and the next tick commits the file and tries again.
///
/// CFR-FR-FLBQ: a join always ends. The conflicts are in the ledger before the branch
/// moves, so none is lost where the application stops in between. A second run finds
/// the same ones again and adds nothing.
pub fn join_remote(
    repo: &Repository,
    remote_name: &str,
    book: &Book,
) -> Result<JoinOutcome, String> {
    // The checkout of a joined file and a save of it follow one another.
    let _sequence = crate::git::write_guard::off_main::in_sequence();
    let pass = commit_shared(repo, &Shares::default())?;
    settle_last(repo, book);
    let failed = |step: &'static str| move |e: git2::Error| format!("{step}: {e}");
    let reference = repo
        .find_reference(&format!("refs/remotes/{remote_name}/{BRANCH}"))
        .map_err(failed("remote branch"))?;
    let annotated = repo.reference_to_annotated_commit(&reference).map_err(failed("remote"))?;
    let (analysis, _) = repo.merge_analysis(&[&annotated]).map_err(failed("analysis"))?;
    if analysis.is_up_to_date() {
        return Ok(JoinOutcome::UpToDate);
    }
    let theirs = repo.find_commit(annotated.id()).map_err(failed("remote commit"))?;
    let ours = repo.head().and_then(|h| h.peel_to_commit()).map_err(failed("local commit"))?;
    // Two computers can each start the branch, and then no commit is common.
    let common = match repo.merge_base(ours.id(), theirs.id()) {
        Ok(id) => Some(id),
        Err(e) if e.code() == git2::ErrorCode::NotFound => None,
        Err(e) => return Err(failed("common commit")(e)),
    };
    let (here, there) = (Line { tip: ours.id(), common }, Line { tip: theirs.id(), common });
    let (our_tree, their_tree) =
        (ours.tree().map_err(failed("tree"))?, theirs.tree().map_err(failed("tree"))?);
    let fast = analysis.is_fast_forward();
    let joined = if fast {
        TreeJoin { tree: their_tree.id(), found: Vec::new(), fitted: 0 }
    } else {
        let base =
            common.map(|id| repo.find_commit(id)?.tree()).transpose().map_err(failed("tree"))?;
        let older = |path: &str| common_text(repo, Path::new(path), common, ours.id(), theirs.id());
        join_trees(repo, base.as_ref(), &our_tree, &their_tree, &older).map_err(failed("join"))?
    };
    let tree = repo.find_tree(joined.tree).map_err(failed("tree"))?;
    let changed =
        repo.diff_tree_to_tree(Some(&our_tree), Some(&tree), None).map_err(failed("difference"))?;
    let root = repo.workdir().ok_or("no worktree")?;
    // A computer whose machine store is not available still joins what fits.
    let disk = || Ok::<_, String>(Disk { repo, root: book.reach(root)? });
    let mut arrived = arrive::records(repo, here, there, joined.found);
    // An error of the file system can name a path, so the step alone is told.
    let held_failed = |_| "held task: files".to_string();
    let mut takes = Vec::new();
    for id in touched(&changed, &pass.held) {
        let mut held =
            arrive::into_held(&disk()?, &id, &our_tree, &tree, there).map_err(held_failed)?;
        arrived.append(&mut held.conflicts);
        takes.push(held);
    }
    let notices = match common {
        Some(_) => arrive::notices(repo, there).map_err(failed("notices"))?,
        // Everything is new here, so nothing of this computer was replaced.
        None => Vec::new(),
    };
    let fresh = arrived.len();
    let kinds = kinds_of(arrived.iter());
    if fresh > 0 || !notices.is_empty() {
        let fitted = joined.fitted;
        book.change(|ledger| {
            if fresh > 0 {
                ledger.joined = fitted;
            }
            arrived.into_iter().for_each(|conflict| ledger.arrive(conflict));
            notices.into_iter().for_each(|notice| ledger.tell(notice));
            Ok(())
        })?;
    }
    // The ledger has each waiting version now, so no file loses one.
    for held in &takes {
        held.write(&disk()?).map_err(held_failed)?;
    }
    checkout_joined(repo, &changed, &tree, &pass.held)?;
    if fast {
        let mut local =
            repo.find_reference(&format!("refs/heads/{BRANCH}")).map_err(failed("local branch"))?;
        local.set_target(theirs.id(), "synthesis: fast-forward").map_err(failed("local branch"))?;
    } else {
        let signature = signature_of(repo)?;
        repo.commit(
            Some("HEAD"),
            &signature,
            &signature,
            "synthesis: join the remote branch",
            &tree,
            &[&ours, &theirs],
        )
        .map_err(failed("join commit"))?;
    }
    let mut index = repo.index().map_err(failed("index"))?;
    index.read_tree(&tree).and_then(|()| index.write()).map_err(failed("index"))?;
    // The join can change the value in use of a conflict that waited before.
    let _ = book.change(|ledger| {
        let disk = disk()?;
        arrive::settle(&disk, ledger);
        arrive::refresh(&disk, ledger, Some(there));
        Ok(())
    });
    if fresh > 0 {
        logging::log_info(
            &logging::Unpublished,
            &logging::BUFFER,
            DOMAINS,
            "a join of the synthesis branch found conflicts",
            log_fields! { "conflicts" => fresh, "kinds" => kinds, "fitted" => joined.fitted },
        );
    }
    Ok(if fast { JoinOutcome::FastForwarded } else { JoinOutcome::Merged })
}

/// End what an earlier join left open: the application stopped, or a step failed.
fn settle_last(repo: &Repository, book: &Book) {
    let Some(root) = repo.workdir() else { return };
    let waits = book.read().is_ok_and(|ledger| ledger.conflicts.iter().any(|c| c.settling));
    if waits {
        // A ledger that cannot be written now is settled by the next join.
        let _ = book.change(|ledger| {
            arrive::settle(&Disk { repo, root: book.reach(root)? }, ledger);
            Ok(())
        });
    }
}

/// Bring the files that the join changed to the disk, before the branch moves. The
/// files of a held task are done already.
fn checkout_joined(
    repo: &Repository,
    changed: &git2::Diff<'_>,
    tree: &git2::Tree<'_>,
    held: &BTreeSet<String>,
) -> Result<(), String> {
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.safe().disable_pathspec_match(true);
    let mut any = false;
    for delta in changed.deltas() {
        for path in [delta.old_file().path(), delta.new_file().path()].into_iter().flatten() {
            if !super::shares::is_held(path, held) {
                checkout.path(path);
                any = true;
            }
        }
    }
    if !any {
        return Ok(());
    }
    repo.checkout_tree(tree.as_object(), Some(&mut checkout)).map_err(|e| format!("checkout: {e}"))
}

/// CFR-FR-ADDC: the newest version of `path` that both sides had since `common`. Two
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

/// What one push step ended in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PushEnd {
    /// The remote holds every commit.
    Synced,
    /// The step failed and is tried again.
    Failed(String),
}

/// One push step: push, and when the remote refused for a diverged branch, fetch,
/// join and push once more.
pub fn push_step(store_dir: &Path, remote_name: &str, token: Option<&str>, book: &Book) -> PushEnd {
    let end = push_attempt(store_dir, remote_name, token, book);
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

fn push_attempt(store_dir: &Path, remote_name: &str, token: Option<&str>, book: &Book) -> PushEnd {
    let repo = match open_store(store_dir) {
        Ok(repo) => repo,
        Err(_) => return PushEnd::Failed("other".to_string()),
    };
    if repo.state() != RepositoryState::Clean {
        return PushEnd::Failed("other".to_string());
    }
    match push_branch(&repo, remote_name, token) {
        Ok(()) => return PushEnd::Synced,
        Err(PushError::Failed(code)) => return PushEnd::Failed(transfer_reason(&code)),
        Err(PushError::Rejected) => {}
    }
    if let Err(code) = super::repo::fetch_branch(&repo, remote_name, token) {
        return PushEnd::Failed(transfer_reason(&code));
    }
    if let Err(reason) = join_remote(&repo, remote_name, book) {
        logging::log_warn(
            &logging::Unpublished,
            &logging::BUFFER,
            DOMAINS,
            "the remote synthesis branch was not joined",
            log_fields! { "step" => reason.split(':').next().unwrap_or_default().to_string() },
        );
        return PushEnd::Failed("other".to_string());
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
    /// Share one task now.
    Share(String),
    /// Share every held task now.
    ShareAll,
    /// Commit and push what the author decided about conflicts (CFR-FR-QECI).
    Decided(Vec<String>),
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

    /// Commit one task now, then push. Never blocks and never fails.
    pub fn share(&self, task_id: &str) {
        let _ = self.sender.send(Msg::Share(task_id.to_string()));
    }

    /// Commit every held task now, then push.
    pub fn share_all(&self) {
        let _ = self.sender.send(Msg::ShareAll);
    }

    /// Commit the decisions of the author now, with the tasks that they changed, then
    /// push. Never blocks and never fails.
    pub fn decided(&self, tasks: Vec<String>) {
        let _ = self.sender.send(Msg::Decided(tasks));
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
    /// Where the conflicts of the repository wait.
    pub book: Book,
    /// The folder of the project in the repository, empty or with `/` at its end.
    pub offset: String,
}

/// What the thread asks of its owner.
pub trait Host: Send + 'static {
    /// The token for the remote, resolved at the moment of the push.
    fn token(&self) -> Option<String>;
    /// Publish a new sync state.
    fn publish(&self, state: SyncState);
    /// The list of the conflicts changed. `new` counts those that a join brought.
    fn conflicts_changed(&self, new: usize);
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

/// The state that the thread published last, with the count of held tasks.
struct Board<H: Host> {
    host: H,
    last: SyncState,
    held: u32,
    book: Book,
    offset: String,
    ledger: Ledger,
}

impl<H: Host> Board<H> {
    fn publish(&mut self, state: SyncState) {
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let conflicts = count(self.ledger.open_in(&self.offset));
        let notices = count(self.ledger.notices_in(&self.offset));
        self.last = SyncState { held_tasks: self.held, conflicts, notices, ..state };
        self.host.publish(self.last.clone());
    }

    /// CFR-FR-NZAS: read the ledger again after a step that can change it.
    fn look_at_conflicts(&mut self) {
        let Ok(ledger) = self.book.read() else { return };
        if ledger == self.ledger {
            return;
        }
        let known = |id: &str| self.ledger.conflicts.iter().any(|c| c.id == id && !c.settling);
        let is_new = |c: &&super::conflicts::ledger::Conflict| {
            c.is_open() && c.is_in(&self.offset) && !known(&c.id)
        };
        let new = ledger.conflicts.iter().filter(is_new).count();
        self.ledger = ledger;
        self.host.conflicts_changed(new);
    }

    /// Whether the last state stands until an attempt succeeds (SBY-FR-FBSE).
    fn waits(&self) -> bool {
        self.last.state == SyncPhase::Failed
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
    let WorkerConfig { store_dir, remote_name, timing, book, offset } = config;
    // CFR-FR-DCEB. The ledger of an earlier session is known already.
    let _ = open_store(&store_dir).and_then(|repo| end_open_merge(&repo, &book));
    let ledger = book.read().unwrap_or_default();
    let mut board = Board { host, last: SyncState::default(), held: 0, book, offset, ledger };
    let mut shares = Shares::default();
    let mut commit_at: Option<Instant> = None;
    let mut push_at: Option<Instant> = None;
    let mut failures: u32 = 0;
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
                    let _ = open_store(&store_dir)
                        .and_then(|repo| commit_pass(&repo, &shares, &board.book));
                }
                return;
            }
            // PMV-FR-VPTL.
            Ok(Msg::Flush(done)) => {
                // The next pass sees the commit and owes its push, as for each other one.
                let pass = open_store(&store_dir)
                    .and_then(|repo| commit_pass(&repo, &shares, &board.book));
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
            Ok(Msg::Decided(tasks)) => {
                tasks.into_iter().for_each(|id| shares.add(id));
                commit_at = Some(Instant::now());
                // An answer goes out at once, also while a failed push waits.
                push_at = Some(Instant::now());
            }
            Ok(Msg::Retry) => {
                failures = 0;
                push_at = Some(Instant::now());
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        if commit_at.is_some_and(|at| at <= now) {
            commit_at = None;
            match open_store(&store_dir).and_then(|repo| commit_pass(&repo, &shares, &board.book)) {
                Ok(pass) => {
                    shares = Shares::default();
                    board.held = u32::try_from(pass.held.len()).unwrap_or(u32::MAX);
                    board.look_at_conflicts();
                    let committed = pass.outcome == CommitOutcome::Committed;
                    if committed {
                        board.host.record(
                            logging::LogLevel::Info,
                            "synthesis branch committed",
                            log_fields! { "held_tasks" => board.held },
                        );
                    }
                    if let Some(remote) = remote_name.as_deref() {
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
        if push_at.is_some_and(|at| at <= Instant::now()) {
            push_at = None;
            board.publish(SyncState {
                pending_commits: pending_of(&store_dir, remote),
                ..state_of(SyncPhase::Pushing, Some(now_rfc3339()))
            });
            let token = board.host.token();
            let end = push_step(&store_dir, remote, token.as_deref(), &board.book);
            board.look_at_conflicts();
            match end {
                PushEnd::Synced => {
                    failures = 0;
                    board.publish(state_of(SyncPhase::Synced, Some(now_rfc3339())));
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

/// Commit what is due. CFR-FR-DZHJ: a task that the author shares gives way to the
/// remote in each piece that waits for a decision.
pub fn commit_pass(
    repo: &Repository,
    shares: &Shares,
    book: &Book,
) -> Result<super::shares::Pass, String> {
    // No answer and no save writes between the look at the files and the commit.
    let _sequence = crate::git::write_guard::off_main::in_sequence();
    // A list that cannot be read stops the share: the version of the remote could be lost.
    let waits = || match book.is_there() {
        true => book.read().map(|mut ledger| ledger.unshared().next().is_some()),
        false => Ok(false),
    };
    // A task whose conflict cannot give way stays here, and stops no other work.
    let mut stuck = BTreeSet::new();
    if shares.any_task() && waits()? {
        let disk = Disk { repo, root: book.reach(repo.workdir().ok_or("no worktree")?)? };
        book.change(|ledger| {
            ledger.conflicts.retain(|c| c.shared || !c.is_open() || !disk.is_gone(c));
            for conflict in ledger.unshared() {
                let id = conflict.unit.id.clone().unwrap_or_default();
                if shares.holds(&id, &conflict.unit.path)
                    && arrive::give_way(&disk, conflict).is_err()
                {
                    stuck.insert(id);
                }
            }
            Ok(())
        })?;
    }
    if !stuck.is_empty() {
        logging::log_warn(
            &logging::Unpublished,
            &logging::BUFFER,
            DOMAINS,
            "a task with a conflict could not be shared",
            log_fields! { "tasks" => stuck.len() },
        );
    }
    commit_shared(repo, &shares.clone().without(stuck))
}

/// CFR-FR-DCEB: end the merge that an older build left open. A file with conflict
/// markers takes the version of this computer. A file that the author repaired stays
/// as it is, and the next join takes it as the version of this computer.
pub fn end_open_merge(repo: &Repository, book: &Book) -> Result<(), String> {
    if repo.state() != RepositoryState::Merge {
        return Ok(());
    }
    let failed = |e: git2::Error| format!("open merge: {e}");
    let mut index = repo.index().map_err(failed)?;
    let root = book.reach(repo.workdir().ok_or("no worktree")?)?;
    let mut marked = Vec::new();
    for conflict in index.conflicts().map_err(failed)? {
        let conflict = conflict.map_err(failed)?;
        let side = conflict.our.as_ref().or(conflict.their.as_ref());
        let Some(path) = side.and_then(|entry| String::from_utf8(entry.path.clone()).ok()) else {
            continue;
        };
        let text = root.read_text(&path).unwrap_or_default();
        if text.contains("<<<<<<< ") && text.contains(">>>>>>> ") {
            marked.push(path);
        }
    }
    let head = repo.head().and_then(|head| head.peel_to_tree()).map_err(failed)?;
    repo.cleanup_state().map_err(failed)?;
    index.read_tree(&head).and_then(|()| index.write()).map_err(failed)?;
    if !marked.is_empty() {
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.force().disable_pathspec_match(true);
        marked.iter().for_each(|path| {
            checkout.path(path);
        });
        repo.checkout_tree(head.as_object(), Some(&mut checkout)).map_err(failed)?;
    }
    logging::log_info(
        &logging::Unpublished,
        &logging::BUFFER,
        DOMAINS,
        "an open merge of the synthesis branch was ended",
        log_fields! { "files" => marked.len() },
    );
    Ok(())
}

/// The domain a record of this module carries.
pub const DOMAINS: &[Domain] = &[Domain::Backend, Domain::Remote];

#[cfg(test)]
pub(crate) mod tests;
