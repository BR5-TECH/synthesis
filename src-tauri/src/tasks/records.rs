//! The wire shapes a task is described by (`DRS-task-storage.md`).

use super::*;

// ---------------------------------------------------------------------------
// Wire shapes
// ---------------------------------------------------------------------------

/// NAW-FR-16 / DRS-FR-10: a task is `active` or `archived`, and moving between
/// them is reversible at any time — archiving retires a task from the Tasks
/// panel's default view and takes nothing off disk.
///
/// DRS-FR-VKQO: `published` is a **legacy** position that no operation sets.
/// A record stored with it reads `published` until the task's next save,
/// rename, or move, which stores `active`, or its next archive, which stores
/// `archived`. It is **not** read-only: such a task edits, renames,
/// graduates, and archives exactly as an active one does (DRS-FR-OGZC).
///
/// DRS-FR-20: `graduated` is a third position and a *terminal* one, reached by
/// exactly one path — `set_task_graduated`, which `GRD-graduation.md` alone
/// calls when a run publishes or is accepted. `set_task_status` cannot reach
/// it, nothing clears it, and it is neither archiving nor deletion: everything
/// the task holds is retained and every read answers as it always did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum TaskStatus {
    #[default]
    Active,
    Archived,
    Graduated,
    Published,
    /// DRS-FR-WFLY: the status of a GitHub-shadow task, set by
    /// `create_github_shadow_task` alone. No caller can set it, and no caller
    /// can move a task out of it.
    GithubShadow,
}

/// Read a record's status, taking anything this enum does not admit as
/// `active`.
///
/// A `draft.toml` written before the two positions were named carries a value
/// serde cannot parse, and a parse failure fails the **whole record**:
/// `read_record` reports it as "task not found", and `list_tasks_impl` — which
/// skips a task it cannot read (DRS-FR-08) — drops it from the panel with no
/// error anywhere. A task that silently vanishes from the list reads as data
/// loss, so an unreadable status is answered with the position every task is
/// created in (DRS-FR-06) rather than with the loss of the task. `active` is
/// also the right answer on the merits: archiving is the only position that
/// hides anything, and nothing in an older record ever meant that.
pub(super) fn status_or_active<'de, D>(de: D) -> Result<TaskStatus, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = String::deserialize(de)?;
    Ok(match raw.as_str() {
        "archived" => TaskStatus::Archived,
        "graduated" => TaskStatus::Graduated,
        // DRS-FR-VKQO: a legacy value. It is read as it stands and is not
        // migrated on load; the next write of the task replaces it.
        "published" => TaskStatus::Published,
        // DRS-FR-WFLY: written by `create_github_shadow_task` alone.
        "github_shadow" => TaskStatus::GithubShadow,
        _ => TaskStatus::Active,
    })
}

/// The persisted record. Serialised as TOML into `<task>/draft.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRecord {
    pub id: String,
    pub name: String,
    /// DRS-FR-25: the task-relative path of the task's one prompt, derived
    /// from the name.
    ///
    /// Optional on the wire and in TOML only so that a record which predates the
    /// single-prompt invariant, or one whose `files/` has been made
    /// inconsistent by hand (DRS-FR-15), still reads back rather than failing
    /// the whole record and dropping the task out of the panel. Every product
    /// operation checks the invariant itself (see [`require_prompt`]), so a
    /// record with no prompt is reported and never acted on.
    ///
    /// The `primaryPath` alias reads a record written before the field was
    /// named for what it holds; nothing writes that spelling.
    #[serde(
        default,
        alias = "primaryPath",
        alias = "primary_path",
        skip_serializing_if = "Option::is_none"
    )]
    pub prompt_path: Option<String>,
    #[serde(default, deserialize_with = "status_or_active")]
    pub status: TaskStatus,
    pub created_at: String,
    pub updated_at: String,
    /// DRS-FR-MUWV: the graduation run this task follows. Written once, by
    /// `create_task`. A plain value, so it stands before every table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows_run_id: Option<String>,
    /// DRS-FR-XDWS: the GitHub issue a GitHub-shadow task was claimed from.
    /// Present on a shadow task alone, and never removed or rewritten.
    ///
    /// The last field on purpose: it serialises as a TOML table, and a table
    /// must follow every plain value of the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_issue: Option<GithubIssueLink>,
    /// DRS-FR-MXQF: the place of this task in a decomposition. Written once,
    /// by `create_task_with_prompt`, and never rewritten. A table, so it
    /// follows every plain value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<TaskSequence>,
    /// DRS-FR-LPCX: the marker of a task whose decomposition the author
    /// confirmed. Written once, by `mark_task_superseded`, and never removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded: Option<SupersededMarker>,
}

/// DRS-FR-MXQF: where an accepted new-task proposal put this task in its
/// decomposition (`DCP-task-change-proposals.md` DCP-FR-KOOA).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSequence {
    pub set_id: String,
    /// N, counted from 1.
    pub position: u32,
    /// M, as the agent gave it.
    pub total: u32,
    #[serde(rename = "originalDraftId")]
    pub original_task_id: String,
    /// The original task's name when this task was created.
    pub original_name: String,
}

/// DRS-FR-LPCX: one accepted task that a superseded marker names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupersedingTask {
    pub id: String,
    pub name: String,
}

/// DRS-FR-LPCX: the fact that a task was decomposed and the author confirmed
/// it (`DCP-task-change-proposals.md` DCP-FR-VLLP).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupersededMarker {
    pub set_id: String,
    /// RFC 3339 UTC.
    pub confirmed_at: String,
    /// The accepted tasks, oldest first (DCP-FR-FAQQ). Last: an array of
    /// tables follows every plain value.
    #[serde(default)]
    #[serde(rename = "drafts")]
    pub tasks: Vec<SupersedingTask>,
}

/// DRS-FR-XDWS: the claim state a [`GithubIssueLink`] records. One value
/// today; carried rather than assumed so a later state does not have to
/// migrate every stored record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GithubClaimState {
    Claimed,
}

/// DRS-FR-INCJ / DRS-FR-XDWS: the link from a GitHub-shadow task to the issue
/// it was claimed from (`GPP-github-polling.md` GPP-FR-XPUO).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubIssueLink {
    /// The normalized host of the repository. Absent in a record stored before
    /// hosts existed, which reads as `github.com` (GTS-FR-VRYL).
    #[serde(default = "crate::github_tokens::default_host")]
    pub repository_host: String,
    pub repository_owner: String,
    pub repository_name: String,
    pub issue_number: u64,
    pub issue_url: String,
    pub project_node_id: String,
    pub claim_state: GithubClaimState,
}

impl GithubIssueLink {
    /// Whether this link names the issue `number` of `owner/name` on `host`.
    /// The host and repository matches are case-insensitive, as GitHub's own
    /// is. The same issue number on another host is another issue.
    pub fn names(&self, host: &str, owner: &str, name: &str, number: u64) -> bool {
        self.issue_number == number
            && self.repository_host.eq_ignore_ascii_case(host)
            && self.repository_owner.eq_ignore_ascii_case(owner)
            && self.repository_name.eq_ignore_ascii_case(name)
    }
}

/// One row of the Tasks panel (DRP-FR-03). Carries no contents at all, so the
/// panel renders from one call and never reads a task's prompt (DRP
/// non-functional requirements).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSummary {
    pub id: String,
    pub name: String,
    pub status: TaskStatus,
    /// DRS-FR-29: the tasks-root-relative path of the folder this task is
    /// filed in, `""` being the implicit root. Not held in the record: it *is*
    /// where the task's directory sits, so there is no second copy of it to
    /// fall out of step with the disk.
    pub folder: String,
    /// DRS-FR-15: the task's `files/` is not the single prompt DRS-FR-11
    /// requires, so it cannot be opened, edited, or graduated.
    ///
    /// Carried on the row rather than discovered by trying to open the task,
    /// because the panel has to render such a task as itself — listed, named,
    /// and offering Delete alone (DRP-FR-33) — rather than dropping it, which
    /// would read as data loss for material that is still on disk.
    pub inconsistent: bool,
    pub updated_at: String,
    /// DRS-FR-41: the filesystem modification time of the task's **one prompt
    /// file**, RFC 3339 UTC — read from disk here rather than held in
    /// `draft.toml`, so a prompt rewritten by an external editor carries exactly
    /// the activity a prompt rewritten through `save_task_file_contents`
    /// carries.
    ///
    /// Separate from `updated_at` (DRS-FR-24) and never a substitute for it: a
    /// rename, a status change, a move between tasks folders, and a write under
    /// `assets/`, `comments/`, `proposals/`, `history/`, or `conversation.jsonl`
    /// each move `updated_at` and leave this exactly where it was. That is the
    /// whole reason it exists: *prompt* activity is what the author was actually
    /// working on.
    ///
    /// `None` for a task that is inconsistent (DRS-FR-15): there is no single
    /// prompt to stat, which is one more thing such a task cannot answer rather
    /// than a case to guess at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_activity_at: Option<String>,
    /// DRS-FR-23: always idle. No operation in this module starts a build, so
    /// the field records that fact rather than reporting one.
    pub build: BuildState,
    /// DRP-FR-19: whether an agent has proposed a change to this task that the
    /// author has not yet decided (DCP-FR-04).
    ///
    /// Carried on the summary rather than fetched per row, because the Tasks
    /// panel's cost claim is **one call** however many tasks the worktree holds
    /// — and this walk already opens each task's folder, so the answer costs a
    /// directory read inside a walk that was happening anyway.
    pub has_pending_proposal: bool,
    /// DRS-FR-18: the graduation run the project's queue holds for this task —
    /// its id, its current state, and whether that state locks the task — or
    /// `None` where the queue holds none.
    ///
    /// Read from `GRD-graduation.md` GRD-FR-LGDV's queue and never cached, so what
    /// the Tasks panel shows is what the queue holds. Filled in by the command
    /// rather than by the walk, because the queue is one read for the whole
    /// list and the walk is per task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graduation: Option<crate::graduation::TaskGraduation>,
    /// DRS-FR-XDWS: the issue link of a GitHub-shadow task, or `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_issue: Option<GithubIssueLink>,
    /// DRS-FR-PXHW: the newest record of the task's publication store, on
    /// every status, or `None` where the history is empty or the store is
    /// absent or unreadable. The Tasks panel shows its publication marker
    /// from this (DRP-FR-TQUB).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publication: Option<TaskListPublication>,
    /// DRS-FR-HIOF: the record's `sequence`, on every status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<TaskSequence>,
    /// DRS-FR-HIOF: the record's `superseded` marker, on every status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded: Option<SupersededMarker>,
    /// DRS-FR-PXHW: the publication store is present but does not parse. The
    /// row then carries no `publication`, and `list_tasks` logs a warning.
    /// Not sent to the frontend.
    #[serde(skip)]
    pub publication_unreadable: bool,
}

/// DRS-FR-PXHW: the newest record of a task's publication store
/// (DRS-FR-EJBM), as one row of `list_tasks` carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskListPublication {
    pub repository_host: String,
    pub repository_owner: String,
    pub repository_name: String,
    pub issue_number: u64,
    pub issue_url: String,
    /// RFC 3339 UTC.
    pub published_at: String,
}

/// One of the author's organising directories under the tasks root
/// (DRS-FR-29).
///
/// It carries no id: a tasks folder's identity **is** its path, because the
/// directory structure is the whole of the organisation and there is nothing
/// beside it to hold an id in. That is also why a rename or a move changes the
/// identity of everything beneath it, and why nothing outside this module
/// addresses one — every consumer addresses a task by the id it keeps through
/// any move (DRS-FR-02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskFolder {
    /// Tasks-root-relative, e.g. `UI/Components`.
    pub path: String,
    /// Tasks-root-relative path of the containing folder; `""` for a top-level
    /// folder.
    pub parent: String,
}

/// DRS-FR-08: the active worktree's whole tasks organisation, from one walk.
///
/// Folders and tasks travel together rather than in two calls because the
/// Tasks panel's cost is one list call however deep the tree runs
/// (`../ui/DRP-tasks-panel.md` DRP-FR-20), and the walk that finds the tasks
/// has already visited every folder on the way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskHierarchy {
    /// Every folder, at every depth, empty ones included.
    pub folders: Vec<TaskFolder>,
    pub tasks: Vec<TaskSummary>,
}

/// DRS-FR-23: whether an agent is working on a task right now, which the Tasks
/// panel renders as a build indicator (DRP-FR-04). Nothing here produces the
/// running position yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BuildState {
    Idle,
    Running { started_at: String },
}

/// DRS-FR-06: what `create_task` hands back — the record, and the task-relative
/// path of the one file it was created holding, which the workspace opens on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskCreated {
    pub task: TaskRecord,
    pub file: String,
}

/// DRS-FR-17: why a task survived the Tasks panel's text filter. The panel
/// annotates a row matched on its contents (DRP-FR-17), so the distinction is
/// carried rather than inferred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskMatchedIn {
    Name,
    Contents,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskMatch {
    pub task_id: String,
    pub matched_in: TaskMatchedIn,
}

/// Body plus checksum, on the same contract `load_artifact_contents_by_id`
/// serves (PST-FR-15), so the editing surface's dirty/baseline handling is the
/// same one it uses for an artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskContents {
    pub body: String,
    pub checksum: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSaveResult {
    pub checksum: String,
    /// DRS-FR-VWNK: the file holds the text of the caller, and a change that something
    /// else made since the caller read it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joined: bool,
}
