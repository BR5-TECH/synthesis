//! The decision at each project open: use the `synthesis` branch, adopt it,
//! migrate to it, or keep the storage where it is.
//!
//! The decision reads the repository and, when a remote exists, asks the remote
//! whether it holds the branch. That is a network call, so it runs on a thread
//! of its own and never delays the open. Until the decision ends, the content
//! root is the storage root and every draft stays readable.

use std::path::PathBuf;

use tauri::Manager;

use super::conflicts::ledger::Book;
use super::live_work::{live_work, LiveWork};
use super::migration::{self, Input};
use super::repo::{self, Readiness};
use super::state::SynthesisState;
use super::status::{MigrationBlocker, MigrationPhase, SyncPhase, SyncState};
use super::sync::{self, Host, Timing, WorkerConfig};
use super::{journal_path_in, store_dir_in};
use crate::graduation::GraduationState;
use crate::log_fields;
use crate::logging::{self, Domain};
use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores as _;

/// Start the decision on a thread. Called when a content root is mounted.
///
/// A test build does nothing here: a thread that opens repositories and a
/// network connection must not run inside an unrelated test. A test of this
/// module calls [`mount_blocking`].
pub fn on_content_root_mounted<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    #[cfg(test)]
    {
        let _ = app;
    }
    #[cfg(not(test))]
    {
        let app = app.clone();
        let _ = crate::project_scope::context::thread_spawn(move || mount_blocking(&app));
    }
}

/// Everything the decision needs from the application.
struct Mounted<'a, R: tauri::Runtime> {
    app: &'a tauri::AppHandle<R>,
}

/// Decide, then act. Never fails: every failure ends in a status.
pub fn mount_blocking<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    mount_with_base(app, crate::fs::short_data_dir().ok());
}

/// [`mount_blocking`] with the short data root named by the caller. A test
/// names a temporary one.
///
/// One mount runs at a time for one project (SBM-FR-WQNB). A request that comes
/// while a mount runs is kept, and the running mount runs once more when it
/// ends, with the content root of that time.
fn mount_with_base<R: tauri::Runtime>(app: &tauri::AppHandle<R>, base: Option<PathBuf>) {
    let state = app.project_store::<SynthesisState>();
    if !state.begin_mount() {
        return;
    }
    let mut turn = MountTurn { state: &state, ended: false };
    loop {
        mount_once(app, base.clone());
        if !state.finish_mount() {
            turn.ended = true;
            break;
        }
    }
}

/// Frees the gate of a mount that stopped before it ended.
struct MountTurn<'a> {
    state: &'a SynthesisState,
    ended: bool,
}

impl Drop for MountTurn<'_> {
    fn drop(&mut self) {
        if !self.ended {
            self.state.abandon_mount();
        }
    }
}

/// One decision of the mount, read from the content root of this moment.
fn mount_once<R: tauri::Runtime>(app: &tauri::AppHandle<R>, base: Option<PathBuf>) {
    let Some(project) = app.open_project_state() else {
        return;
    };
    let Ok(content) = project.require_root() else {
        return;
    };
    let state = app.project_store::<SynthesisState>();
    let mounted = Mounted { app };
    let primary = match repo::open_primary(content.path()) {
        Ok(primary) => primary,
        Err(_) => {
            mounted.unavailable(&state, &project, "not_git");
            return;
        }
    };
    let author = match git2::Repository::discover(content.path()) {
        Ok(author) => author,
        Err(_) => {
            mounted.unavailable(&state, &project, "not_git");
            return;
        }
    };
    match repo::readiness(&author) {
        Readiness::Ready => {}
        Readiness::NoCommits => {
            mounted.blocked(&state, &project, migration::NO_COMMITS, no_commits_blocker());
            return;
        }
        Readiness::Bare | Readiness::NotARepository => {
            mounted.unavailable(&state, &project, "bare_repository");
            return;
        }
    }
    let Some(anchor) = crate::worktree::primary_worktree_root(&primary) else {
        mounted.unavailable(&state, &project, "not_git");
        return;
    };
    let Some(base) = base else {
        mounted.unavailable(&state, &project, "not_git");
        return;
    };
    let store_dir = store_dir_in(&base, &anchor);
    let offset = project.root_offset();
    let remote = crate::changes::primary_remote_name(&primary);
    let project_key = project.slot_key();

    // An interrupted migration comes first. The local branch may exist while
    // the content is still in the content root, so the branch alone does not
    // show that the move ended. The content root stays the storage root until
    // the migration ends (SBM-FR-XHIC).
    if migration::resumable(&content, &journal_path_in(&base, &anchor)) {
        mounted.migrate(
            &state, &project, &content, &primary, &author, &store_dir, &base, &anchor, &offset,
            remote,
        );
        return;
    }
    if repo::local_tip(&primary).is_some() {
        mounted.use_branch(&state, &project, &content, &primary, &store_dir, &offset, remote);
        return;
    }
    // The branch is not local. Ask the remote before anything is made, so a
    // branch that a colleague pushed is adopted and not made a second time.
    if let Some(remote_name) = remote.as_deref() {
        let token = mounted.token(&primary, remote_name, &project_key);
        match repo::remote_has_branch(&primary, remote_name, token.as_deref()) {
            Ok(true) => {
                mounted.adopt(
                    &state,
                    &project,
                    &content,
                    &primary,
                    &store_dir,
                    &offset,
                    remote_name,
                    token,
                );
                return;
            }
            Ok(false) => {}
            Err(_) => {
                mounted.blocked(&state, &project, migration::REMOTE_UNREACHABLE, remote_blocker());
                return;
            }
        }
    }
    mounted.migrate(
        &state, &project, &content, &primary, &author, &store_dir, &base, &anchor, &offset, remote,
    );
}

fn no_commits_blocker() -> MigrationBlocker {
    MigrationBlocker {
        code: migration::NO_COMMITS.into(),
        message: "The repository has no commit yet, so the synthesis branch cannot start.".into(),
        action: "Make the first commit, then open the project again.".into(),
    }
}

fn remote_blocker() -> MigrationBlocker {
    MigrationBlocker {
        code: migration::REMOTE_UNREACHABLE.into(),
        message: "The remote could not be asked whether it holds the synthesis branch.".into(),
        action: "Connect to the network and check the credential, then open the project again."
            .into(),
    }
}

impl<R: tauri::Runtime> Mounted<'_, R> {
    fn record(&self, level: logging::LogLevel, message: &str, fields: logging::Fields) {
        logging::log(self.app, &logging::BUFFER, level, &[Domain::Backend], message, fields);
    }

    /// The token for the remote, or none.
    fn token(
        &self,
        primary: &git2::Repository,
        remote_name: &str,
        project_key: &str,
    ) -> Option<String> {
        let url = primary.find_remote(remote_name).ok()?.url().ok()?.to_string();
        let store = self.app.try_state::<crate::global_settings::GlobalSettingsStore>()?;
        let tokens = self.app.try_state::<crate::github_tokens::GithubTokens>()?;
        crate::github_tokens::resolve_remote_token(&store, &tokens, project_key, &url)
            .ok()
            .flatten()
    }

    /// DSR-FR-WTTJ: take the plan of an older version into the storage root. Another
    /// computer can have done it, and can have changed the settings after that, so the
    /// remote branch is joined first. The commit follows at once: the text that both
    /// computers started from is then in the history, and a later join finds it.
    fn settle_plan(
        &self,
        project: &crate::project::ProjectState,
        store_dir: &std::path::Path,
        offset: &std::path::Path,
        remote: Option<&str>,
    ) {
        use crate::delivery::plan_file::{on_store_settled, took_over, waits, PLAN_FLOW_ID};
        let Ok(root) = project.require_root() else { return };
        let store = repo::open_store(store_dir);
        let mut there = None;
        if let (Some(from), Some(remote_name), Ok(store)) = (waits(&root), remote, &store) {
            let token = self.token(store, remote_name, &project.slot_key());
            let tip = repo::fetch_branch(store, remote_name, token.as_deref()).ok().flatten();
            let clean = store.state() == git2::RepositoryState::Clean;
            let joined = tip.filter(|_| clean).map(|_| {
                let book = Book::new(project.require_store().ok());
                sync::join_remote(store, remote_name, &book)
            });
            self.record(
                logging::LogLevel::Info,
                "the remote branch was asked for the plan",
                log_fields! {
                    "found" => tip.is_some(),
                    "joined" => joined.is_some_and(|end| end.is_ok()),
                },
            );
            if waits(&root).is_none() {
                took_over(self.app, project, from);
                crate::delivery::source::announce(self.app);
                return;
            }
            // A join that failed leaves the plan of the remote unused.
            there = tip.and_then(|tip| {
                let tree = store.find_commit(tip).ok()?.tree().ok()?;
                let entry = tree.get_path(&offset.join(PLAN_FLOW_ID)).ok()?;
                let blob = store.find_blob(entry.id()).ok()?;
                String::from_utf8(blob.content().to_vec()).ok()
            });
        }
        if on_store_settled(self.app, project, there) {
            let committed =
                store.and_then(|store| super::shares::commit_shared(&store, &Default::default()));
            if let Err(reason) = committed {
                self.record(
                    logging::LogLevel::Warn,
                    "the plan of an older version was not committed yet",
                    log_fields! { "reason" => reason },
                );
            }
        }
    }

    /// Clear the store root. A store root that was set takes the modules that
    /// kept a root back to the content root (SBM-FR-DPJE).
    fn clear_store_root(&self, project: &crate::project::ProjectState) {
        let had_store = project.store_root().is_some();
        project.set_store_root(None);
        if had_store {
            super::consumers::remount(self.app, project);
        }
    }

    /// The project keeps its storage in the content root.
    fn unavailable(
        &self,
        state: &SynthesisState,
        project: &crate::project::ProjectState,
        reason: &str,
    ) {
        self.clear_store_root(project);
        // DSR-FR-WTTJ: a project with no Git keeps its storage in its own folder. In
        // each other case that folder is a checkout of the author.
        let no_git = project.require_root().is_ok_and(|root| {
            git2::Repository::discover(root.path())
                .is_err_and(|e| e.code() == git2::ErrorCode::NotFound)
        });
        if no_git {
            crate::delivery::plan_file::on_store_settled(self.app, project, None);
        }
        state.install_worker(None);
        state.install_watch(None);
        state.set(self.app, |status| {
            status.migration.state = MigrationPhase::None;
            status.migration.blocker = None;
            status.migration.old_copies = None;
            status.sync = SyncState {
                state: SyncPhase::Unavailable,
                reason: Some(reason.to_string()),
                ..SyncState::default()
            };
        });
    }

    fn blocked(
        &self,
        state: &SynthesisState,
        project: &crate::project::ProjectState,
        code: &str,
        blocker: MigrationBlocker,
    ) {
        self.blocked_with(state, project, code, blocker, log_fields! { "blocker" => code });
    }

    /// SBM-FR-VKTD: the blocker `run_active`, with the live work in its record.
    fn blocked_by(
        &self,
        state: &SynthesisState,
        project: &crate::project::ProjectState,
        work: &LiveWork,
    ) {
        let code = migration::RUN_ACTIVE;
        let blocker = migration::run_active_blocker();
        self.blocked_with(state, project, code, blocker, work.fields(code));
    }

    fn blocked_with(
        &self,
        state: &SynthesisState,
        project: &crate::project::ProjectState,
        code: &str,
        blocker: MigrationBlocker,
        fields: logging::Fields,
    ) {
        self.clear_store_root(project);
        state.install_worker(None);
        self.record(logging::LogLevel::Warn, "the synthesis branch migration cannot run", fields);
        state.set(self.app, |status| {
            status.migration.state = MigrationPhase::Blocked;
            status.migration.step = None;
            status.migration.blocker = Some(blocker);
            status.migration.old_copies = None;
            status.sync = SyncState {
                state: SyncPhase::Unavailable,
                reason: Some(
                    if code == migration::NO_COMMITS { "no_commits" } else { "migration_blocked" }
                        .to_string(),
                ),
                ..SyncState::default()
            };
        });
    }

    /// The branch exists locally: mount its worktree.
    #[allow(clippy::too_many_arguments)]
    fn use_branch(
        &self,
        state: &SynthesisState,
        project: &crate::project::ProjectState,
        content: &crate::fs::RootFs,
        primary: &git2::Repository,
        store_dir: &std::path::Path,
        offset: &std::path::Path,
        remote: Option<String>,
    ) {
        if let Err(reason) = repo::ensure_worktree(content.access(), primary, store_dir) {
            self.record(
                logging::LogLevel::Warn,
                "the synthesis worktree could not be prepared",
                log_fields! { "reason" => reason },
            );
            self.unavailable(state, project, "other");
            return;
        }
        self.install(state, project, content, store_dir, offset, remote, false);
    }

    /// The remote holds the branch: take it as it is.
    #[allow(clippy::too_many_arguments)]
    fn adopt(
        &self,
        state: &SynthesisState,
        project: &crate::project::ProjectState,
        content: &crate::fs::RootFs,
        primary: &git2::Repository,
        store_dir: &std::path::Path,
        offset: &std::path::Path,
        remote_name: &str,
        token: Option<String>,
    ) {
        // A stream branch under `synthesis/` blocks the ref `synthesis`, so the
        // rename of migration step 1 runs before the fetch (SBM-FR-RPHN).
        let renamed = {
            // SBM-FR-NCWY: no run starts between the check and the rename. The
            // fetch below does not need this hold.
            let runs = self.app.try_project_store::<GraduationState>();
            let _still = runs.as_ref().map(|runs| runs.hold_still());
            match live_work(self.app).filter(|_| migration::has_legacy_refs(primary)) {
                Some(work) => Err(work),
                None => Ok(migration::rename_legacy_refs(primary, &|names| self.renamed(names))),
            }
        };
        let renamed = match renamed {
            Ok(renamed) => renamed,
            Err(work) => {
                self.blocked_by(state, project, &work);
                return;
            }
        };
        let adopted = renamed
            .and_then(|()| repo::fetch_branch(primary, remote_name, token.as_deref()))
            .and_then(|tip| tip.ok_or_else(|| "no_branch".to_string()))
            .and_then(|tip| repo::create_branch_at(primary, tip))
            .and_then(|()| repo::ensure_worktree(content.access(), primary, store_dir));
        match adopted {
            Ok(()) => {
                self.record(
                    logging::LogLevel::Info,
                    "the synthesis branch was adopted from the remote",
                    log_fields! {},
                );
                self.install(
                    state,
                    project,
                    content,
                    store_dir,
                    offset,
                    Some(remote_name.into()),
                    true,
                );
            }
            Err(reason) => {
                self.record(
                    logging::LogLevel::Warn,
                    "the synthesis branch could not be adopted",
                    log_fields! { "reason" => reason },
                );
                self.blocked(state, project, migration::FAILED, migration::failed(""));
            }
        }
    }

    /// Run the migration, then mount the branch.
    #[allow(clippy::too_many_arguments)]
    fn migrate(
        &self,
        state: &SynthesisState,
        project: &crate::project::ProjectState,
        content: &crate::fs::RootFs,
        primary: &git2::Repository,
        author: &git2::Repository,
        store_dir: &std::path::Path,
        base: &std::path::Path,
        anchor: &std::path::Path,
        offset: &std::path::Path,
        remote: Option<String>,
    ) {
        let journal = journal_path_in(base, anchor);
        state.set(self.app, |status| {
            status.migration.state = MigrationPhase::Running;
            status.migration.step = Some("Checking the repository".into());
            status.migration.blocker = None;
            status.sync = SyncState {
                state: SyncPhase::Unavailable,
                reason: Some("migration_pending".to_string()),
                ..SyncState::default()
            };
        });
        let progress = |words: &str| {
            let words = words.to_string();
            state.set(self.app, |status| status.migration.step = Some(words));
        };
        let on_renamed = |names: &[(String, String)]| self.renamed(names);
        // SBM-FR-NCWY: no run starts between the check and the end of the steps.
        // The hold ends before the mount, which starts other modules again.
        let runs = self.app.try_project_store::<GraduationState>();
        let still = runs.as_ref().map(|runs| runs.hold_still());
        let work = live_work(self.app);
        let input = Input {
            content,
            offset,
            primary,
            author,
            store_dir,
            journal: &journal,
            run_active: work.is_some(),
            progress: &progress,
            on_renamed: &on_renamed,
        };
        let outcome = migration::migrate(&input);
        drop(still);
        match outcome {
            Ok(()) => {
                self.record(
                    logging::LogLevel::Info,
                    "the content moved to the synthesis branch",
                    log_fields! {},
                );
                self.install(state, project, content, store_dir, offset, remote, false);
                state.set(self.app, |status| {
                    status.migration.state = MigrationPhase::Done;
                    status.migration.step = None;
                });
            }
            Err(blocker) => {
                let code = blocker.code.clone();
                match work.filter(|_| code == migration::RUN_ACTIVE) {
                    Some(work) => self.blocked_by(state, project, &work),
                    None => self.blocked(state, project, &code, blocker),
                }
            }
        }
    }

    /// SBM-FR-PMZL: bring the records of streams and runs to the new names.
    fn renamed(&self, names: &[(String, String)]) {
        crate::streams::on_branches_renamed(self.app, names);
        crate::graduation::on_branches_renamed(self.app, names);
    }

    /// Make the storage root the hidden worktree and start the background
    /// thread.
    #[allow(clippy::too_many_arguments)]
    fn install(
        &self,
        state: &SynthesisState,
        project: &crate::project::ProjectState,
        content: &crate::fs::RootFs,
        store_dir: &std::path::Path,
        offset: &std::path::Path,
        remote: Option<String>,
        adopted: bool,
    ) {
        let store_root = super::store_root_in(store_dir, offset);
        let store = content.rerooted(store_root.clone());
        let prepared = repo::ensure_dir(content.access(), store.path())
            .and_then(|()| {
                let author =
                    git2::Repository::discover(content.path()).map_err(|e| repo::git_code(&e))?;
                repo::settle_local_files(content, &author, offset, repo::Settle::Replace)
            })
            .and_then(|()| crate::drafts::git_storage::ensure_git_files(&store));
        if let Err(reason) = prepared {
            self.record(
                logging::LogLevel::Warn,
                "the synthesis storage root could not be prepared",
                log_fields! { "reason" => reason },
            );
        }
        let store_root_for_watch = store_root.clone();
        let moved = project.store_root().as_deref() != Some(store_root.as_path());
        project.set_store_root(Some(store_root));
        if moved {
            // The modules that took a root before this point hold the content
            // root, so they take the new one (SBM-FR-DPJE).
            super::consumers::remount(self.app, project);
        } else {
            crate::project::remount_drafts_watcher(self.app, project);
        }
        self.settle_plan(project, store_dir, offset, remote.as_deref());
        let host = AppHost {
            app: self.app.clone(),
            project_key: project.slot_key(),
            remote: remote.clone(),
        };
        let worker = sync::spawn(
            WorkerConfig {
                store_dir: store_dir.to_path_buf(),
                remote_name: remote.clone(),
                timing: Timing::default(),
                book: Book::new(project.require_store().ok()),
                offset: offset_text(offset),
            },
            host,
        );
        state.install_watch(super::watch::start(&store_root_for_watch, worker.clone()));
        state.install_worker(Some(worker));
        state.set(self.app, |status| {
            if adopted {
                status.migration.state = MigrationPhase::Adopted;
            }
            status.migration.blocker = None;
            status.migration.step = None;
            status.sync = SyncState {
                state: if remote.is_some() { SyncPhase::Pending } else { SyncPhase::LocalOnly },
                ..SyncState::default()
            };
        });
        super::old_copies::refresh(self.app);
    }
}

/// What the background thread uses of the application.
struct AppHost<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    project_key: String,
    remote: Option<String>,
}

impl<R: tauri::Runtime> Host for AppHost<R> {
    fn token(&self) -> Option<String> {
        let remote_name = self.remote.as_deref()?;
        let project = self.app.open_project_state()?;
        let root = project.require_root().ok()?;
        let repo = repo::open_primary(root.path()).ok()?;
        let url = repo.find_remote(remote_name).ok()?.url().ok()?.to_string();
        let store = self.app.try_state::<crate::global_settings::GlobalSettingsStore>()?;
        let tokens = self.app.try_state::<crate::github_tokens::GithubTokens>()?;
        crate::github_tokens::resolve_remote_token(&store, &tokens, &self.project_key, &url)
            .ok()
            .flatten()
    }

    fn publish(&self, sync_state: SyncState) {
        let state = self.app.project_store::<SynthesisState>();
        state.set(&self.app, |status| status.sync = sync_state);
    }

    fn conflicts_changed(&self, new: usize) {
        super::conflicts::desk::on_join(&self.app, new);
    }

    fn record(&self, level: logging::LogLevel, message: &str, fields: logging::Fields) {
        logging::log(
            &self.app,
            &logging::BUFFER,
            level,
            &[Domain::Backend, Domain::Remote],
            message,
            fields,
        );
    }
}

/// The folder of a project in its repository, as the start of a path of the branch.
pub fn offset_text(offset: &std::path::Path) -> String {
    let text = offset.to_string_lossy().replace('\\', "/");
    if text.is_empty() {
        text
    } else {
        format!("{}/", text.trim_end_matches('/'))
    }
}

/// The directory of the hidden worktree of the open project, when it has one.
pub fn open_store_dir<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<PathBuf> {
    let project = app.open_project_state()?;
    let root = project.require_root().ok()?;
    let primary = repo::open_primary(root.path()).ok()?;
    let anchor = crate::worktree::primary_worktree_root(&primary)?;
    let dir = super::store_dir(&anchor).ok()?;
    repo::local_tip(&primary).map(|_| dir)
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod live_work_tests;
