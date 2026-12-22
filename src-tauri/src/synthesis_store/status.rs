//! What the author is told about the `synthesis` branch: the state of the
//! migration and the state of the push.
//!
//! The status is held per project and sent to the window as one event each time
//! it changes. It carries a fixed code and a sentence in words for each state.
//! It carries no path, no draft name, no credential and no file content.

use std::sync::Mutex;

use serde::Serialize;

/// The step a migration is in, or the result it ended in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationPhase {
    /// No migration is needed or none has started.
    #[default]
    None,
    /// A migration runs now.
    Running,
    /// A migration cannot run. The blocker says why and what to do.
    Blocked,
    /// The content moved to the `synthesis` branch.
    Done,
    /// The remote held the branch and the application took it as it is.
    Adopted,
}

/// Why a migration cannot run, and what the author must do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationBlocker {
    /// A fixed code: `no_commits`, `detached_head`, `merge_in_progress`,
    /// `uncommitted_changes`, `run_active`, `remote_unreachable` or `failed`.
    pub code: String,
    /// What is wrong, in one sentence.
    pub message: String,
    /// What the author must do, in one sentence.
    pub action: String,
}

/// The migration part of the status.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationState {
    pub state: MigrationPhase,
    /// The step that runs now, in words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocker: Option<MigrationBlocker>,
    /// What the code branch still tracks of the moved content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_copies: Option<OldCopies>,
}

/// The old copies on the code branch (SBM-FR-PVQN).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OldCopies {
    /// The short name of the ref that tracks them.
    pub base: String,
    /// How many files it tracks.
    pub count: u32,
    /// The local branch that removes them, when it exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// Where the background commit and push of the branch stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncPhase {
    /// The project has no `synthesis` branch: outside Git, a bare repository,
    /// no commit, or a migration that has not run.
    #[default]
    Unavailable,
    /// The branch exists and the repository has no remote.
    LocalOnly,
    /// Every commit of the branch is on the remote.
    Synced,
    /// A change or a commit waits for its commit or its push.
    Pending,
    /// A push runs now.
    Pushing,
    /// The last commit or push failed. The application retries.
    Failed,
    /// The remote changed a draft that has unshared changes here. Nothing was
    /// merged. A share of the draft lets the merge run.
    Waiting,
    /// The remote branch diverged and Git could not merge it. The conflict
    /// stays in the hidden worktree for ordinary Git handling.
    Conflict,
}

/// The push part of the status.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncState {
    pub state: SyncPhase,
    /// How many commits of the branch are not on the remote.
    pub pending_commits: u32,
    /// How many drafts have content that is only on this machine.
    pub held_drafts: u32,
    /// A fixed code of the last failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// When the last commit or push was tried, as RFC 3339.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_attempt_at: Option<String>,
}

/// The whole status of one project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesisStatus {
    pub migration: MigrationState,
    pub sync: SyncState,
}

impl SynthesisStatus {
    /// The sentence the chrome shows for the sync state, in plain words.
    pub fn sync_words(&self) -> &'static str {
        match self.sync.state {
            SyncPhase::Unavailable => "Drafts are stored in the project folder.",
            SyncPhase::LocalOnly => "Drafts are saved on the synthesis branch. No remote is set.",
            SyncPhase::Synced => "Drafts are pushed.",
            SyncPhase::Pending => "Drafts wait to be pushed.",
            SyncPhase::Pushing => "Drafts are being pushed.",
            SyncPhase::Failed => "The push of drafts failed. It will be tried again.",
            SyncPhase::Waiting => "The remote has a newer version of a draft that you changed.",
            SyncPhase::Conflict => "The synthesis branch has a conflict that Git must settle.",
        }
    }
}

/// What a project's window is told, tagged with the project by the event layer.
pub type StatusPayload = SynthesisStatus;

/// The status of one project, behind a lock.
#[derive(Default)]
pub struct StatusCell {
    inner: Mutex<SynthesisStatus>,
}

impl StatusCell {
    /// A copy of the status.
    pub fn get(&self) -> SynthesisStatus {
        self.inner.lock().map(|guard| guard.clone()).unwrap_or_default()
    }

    /// Change the status and report whether it changed.
    pub fn update(&self, change: impl FnOnce(&mut SynthesisStatus)) -> Option<SynthesisStatus> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let before = guard.clone();
        change(&mut guard);
        (*guard != before).then(|| guard.clone())
    }

    /// Replace the status and report whether it changed.
    pub fn replace(&self, status: SynthesisStatus) -> Option<SynthesisStatus> {
        self.update(|current| *current = status)
    }
}

/// Send the status to the window of the project.
pub fn announce<R: tauri::Runtime>(app: &tauri::AppHandle<R>, status: &SynthesisStatus) {
    use crate::project_scope::events::EmitToProject as _;
    let _ = app.emit_project(super::STATUS_CHANGED, status.clone());
}
