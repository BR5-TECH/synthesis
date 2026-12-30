//! Where an accepted edit of an agent is written (`EDN-edit-destination.md`).
//!
//! A proposal belongs to the project, and its text belongs to one branch. This
//! module knows the places that an accepted edit can go to: the active worktree,
//! another worktree, a work stream (the branch of a task is one), or the start of
//! a task that has no branch yet. It finds the one that fits, and gives the write
//! path of each. The proposal and its transaction stay with
//! `crate::prompt_proposals`.

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use crate::fs::{FsAccess, RootFs};
use crate::logging::{log_info, log_warn, Domain, LogSink, BUFFER};

mod commands;
mod options;
pub use commands::*;
pub(crate) use options::{content_roots, is_item_open, is_merged, names_of_task, settled};
pub use options::{destinations_of, DestinationOption, DestinationReason, EditDestinations};

/// EDN-FR-TSRK: a choice that names nothing.
pub const ERR_UNKNOWN_DESTINATION: &str = "unknown_destination";
/// EDN-FR-TSRK: a choice whose folder is gone.
pub const ERR_DESTINATION_MISSING: &str = "destination_missing";
/// EDN-FR-FWKY: an accept with no destination.
pub const ERR_DESTINATION_REQUIRED: &str = "destination_required";

/// EDN-FR-FGPQ: a destination of a proposal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum EditDestination {
    /// The active worktree at the moment of the accept.
    Active,
    /// The worktree with this path.
    Worktree {
        path: String,
    },
    Stream {
        stream_id: String,
    },
    /// The branch that this item gets when it starts. A task with no plan item has the
    /// id of [`standalone_id`].
    TaskStart {
        item_id: String,
    },
}

impl EditDestination {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Worktree { .. } => "worktree",
            Self::Stream { .. } => "stream",
            Self::TaskStart { .. } => "task_start",
        }
    }
}

/// EDN-FR-FGPQ: how a `task_start` names a task that is no item of the plan.
pub(crate) fn standalone_id(task_id: &str) -> String {
    format!("task:{task_id}")
}

/// EDN-FR-HICV: where an accepted edit is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LandedAt {
    /// The task, the stream, or the folder of the worktree.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Never `active`.
    pub destination: EditDestination,
}

impl LandedAt {
    /// EDN-FR-KLLN: the sentence of a decision comment about the place. `count` is the
    /// number of the edits there, where others are at another place.
    pub fn sentence(&self, count: Option<usize>) -> String {
        let (edits, are, wait) = match count {
            None => ("The accepted edits".to_string(), "are", "wait"),
            Some(1) => ("1 accepted edit".to_string(), "is", "waits"),
            Some(n) => (format!("{n} accepted edits"), "are", "wait"),
        };
        match (&self.destination, &self.branch) {
            (EditDestination::TaskStart { .. }, _) => format!(
                "{edits} {wait} for the start of the task \"{}\", and then {} to its branch.",
                self.name,
                if count == Some(1) { "goes" } else { "go" }
            ),
            (_, Some(branch)) => format!("{edits} {are} on the branch `{branch}`."),
            (_, None) => format!("{edits} {are} in the worktree {}.", self.name),
        }
    }
}

/// A destination that is ready for a write.
#[derive(Clone, Debug)]
pub struct Target {
    pub landed: LandedAt,
    /// The content root of the destination. `None` for the start of a task, which
    /// has no file yet (EDN-FR-BUCE).
    root: Option<RootFs>,
    /// The root is the one of the active worktree.
    pub is_active: bool,
}

impl Target {
    /// The active worktree at `root`.
    pub fn active(root: &RootFs) -> Target {
        let path = root.path();
        Target {
            landed: LandedAt {
                name: folder_name(path),
                branch: crate::git::write_guard::branch_at(path),
                destination: EditDestination::Worktree { path: path.display().to_string() },
            },
            root: Some(root.clone()),
            is_active: true,
        }
    }

    /// EDN-FR-BUCE: the start of a task.
    pub fn at_start(item_id: &str, name: &str) -> Target {
        Target {
            landed: LandedAt {
                name: name.to_string(),
                branch: None,
                destination: EditDestination::TaskStart { item_id: item_id.to_string() },
            },
            root: None,
            is_active: false,
        }
    }

    pub fn root(&self) -> Option<&RootFs> {
        self.root.as_ref()
    }

    pub fn stream_id(&self) -> Option<&str> {
        match &self.landed.destination {
            EditDestination::Stream { stream_id } => Some(stream_id),
            _ => None,
        }
    }
}

fn folder_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn same_folder(one: &Path, other: &Path) -> bool {
    use crate::changes::canonicalize_lenient as resolved;
    resolved(one) == resolved(other)
}

/// The settings, the types, and the line endings of a project are those of its
/// synthesis root, whatever worktree a file stands in.
fn with_settings_of(active: &RootFs, root: RootFs) -> RootFs {
    root.with_synthesis(Some(active.synthesis_root().path().to_path_buf()))
}

/// EDN-FR-TMEN: the destination, ready for a write. `active` is the root of the
/// active worktree.
pub fn target_of<R: Runtime>(
    app: &AppHandle<R>,
    active: &RootFs,
    destination: &EditDestination,
) -> Result<Target, String> {
    match destination {
        EditDestination::Active => Ok(Target::active(active)),
        EditDestination::Worktree { path } => worktree_target(active, Path::new(path)),
        EditDestination::Stream { stream_id } => {
            let (stream, root) =
                crate::edit_redirect::live_stream_root(app, stream_id, "edit destination refused")
                    .map_err(|code| destination_error(&code))?;
            let is_active = same_folder(root.path(), active.path());
            let name = options::task_name_of_stream(app, stream_id).unwrap_or(stream.name);
            Ok(Target {
                landed: LandedAt {
                    name,
                    branch: Some(stream.branch),
                    destination: destination.clone(),
                },
                root: Some(with_settings_of(active, root)),
                is_active,
            })
        }
        EditDestination::TaskStart { item_id } => {
            let name = options::task_name(app, item_id).ok_or(ERR_UNKNOWN_DESTINATION)?;
            Ok(Target::at_start(item_id, &name))
        }
    }
}

/// The root of a place, for a read. It reads no plan, so a list of many proposals
/// stays cheap.
pub(crate) fn root_of<R: Runtime>(
    app: &AppHandle<R>,
    active: &RootFs,
    destination: &EditDestination,
) -> Option<RootFs> {
    match destination {
        EditDestination::Active => Some(active.clone()),
        EditDestination::Worktree { path } => {
            worktree_target(active, Path::new(path)).ok().and_then(|target| target.root)
        }
        EditDestination::Stream { stream_id } => {
            let stream = crate::streams::stream_by_id(app, stream_id)?;
            let offset = crate::worktree::offset_in_checkout(active.path());
            root_at(active, &crate::worktree::content_root_in(&stream.worktree(), &offset))
        }
        EditDestination::TaskStart { .. } => None,
    }
}

fn destination_error(code: &str) -> String {
    match code {
        crate::streams::ERR_STREAM_MISSING => ERR_DESTINATION_MISSING,
        crate::streams::ERR_UNKNOWN_STREAM => ERR_UNKNOWN_DESTINATION,
        other => other,
    }
    .to_string()
}

/// The content root at `path` with an access of its own, because the access of the
/// project reaches the active worktree and the folders of the application alone.
fn root_at(active: &RootFs, path: &Path) -> Option<RootFs> {
    let settings = active.synthesis_root();
    let access = FsAccess::builder().allow_root(path).allow_root(settings.path()).build().ok()?;
    Some(with_settings_of(active, RootFs::new(path.to_path_buf(), Arc::new(access))))
}

/// The content root of each worktree of the repository of `active`, the active one
/// first.
pub(crate) fn worktree_roots(active: &RootFs) -> Vec<RootFs> {
    let others = content_roots(active).into_iter().skip(1);
    std::iter::once(active.clone()).chain(others.filter_map(|p| root_at(active, &p))).collect()
}

/// A content root of a worktree of the repository of `active`.
fn worktree_target(active: &RootFs, path: &Path) -> Result<Target, String> {
    if same_folder(path, active.path()) {
        return Ok(Target::active(active));
    }
    // Only a worktree that Git lists is a place of the project, so that no call
    // can name an arbitrary folder.
    if !content_roots(active).iter().any(|root| same_folder(root, path)) {
        return Err(ERR_DESTINATION_MISSING.to_string());
    }
    let root = root_at(active, path).ok_or(ERR_DESTINATION_MISSING)?;
    let mut target = Target::active(&root);
    target.is_active = false;
    Ok(target)
}

/// EDN-FR-QCMQ: the main branch write check of a destination. A stream and the
/// start of a task are no main branch.
pub fn require_write<R: Runtime>(
    app: &AppHandle<R>,
    target: &Target,
    operation: &str,
) -> Result<(), String>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    match (&target.landed.destination, target.root()) {
        (EditDestination::Worktree { .. }, Some(root)) => {
            crate::git::write_guard::commands::require_active_branch_write(app, root, operation)
        }
        _ => Ok(()),
    }
}

/// EDN-FR-ZWZC, EDN-FR-JNTL: what follows the write of `path` at a stream: its
/// commit, and the note to a run that works there. `taken_back` says that the
/// write was an undo.
pub fn after_write<R: Runtime>(app: &AppHandle<R>, target: &Target, path: &str, taken_back: bool)
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let (Some(stream_id), Some(root)) = (target.stream_id(), target.root()) else { return };
    if !crate::edit_redirect::commit_saved_path(app, root, stream_id, path) {
        // A recovery comes here again after the commit, and tells nobody twice.
        return;
    }
    let Some(stream) = crate::streams::stream_by_id(app, stream_id) else { return };
    let Some(run_id) = stream.busy_run_id.clone() else {
        return push_to_pull_request(app, target, stream);
    };
    let (app, stream_id) = (app.clone(), stream_id.to_string());
    let note = note_text(path, taken_back);
    // The steering log has the write lock of the runs, and the start of a run that
    // writes the edits that waited for it holds that lock.
    beside(move || tell_run(&app, &run_id, &stream_id, &note));
}

/// Run `work` beside the caller, which does not wait for it.
fn beside(work: impl FnOnce() + Send + 'static) {
    #[cfg(test)]
    work();
    #[cfg(not(test))]
    drop(crate::project_scope::context::thread_spawn(work));
}

/// EDN-FR-JNTL.
fn tell_run<R: Runtime>(app: &AppHandle<R>, run_id: &str, stream_id: &str, text: &str)
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let mode = crate::tools::agent_exec::SteeringMode::AfterStep;
    match crate::graduation::steer_from_author(app, run_id, text, mode) {
        Ok(_) => log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "a run was told about an accepted edit",
            crate::log_fields! { "run_id" => run_id, "stream_id" => stream_id },
        ),
        // The run reads the file in its next turn, so the accept stands.
        Err(code) => log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "a run was not told about an accepted edit",
            crate::log_fields! { "run_id" => run_id, "stream_id" => stream_id, "code" => code },
        ),
    }
}

/// EDN-FR-DZOC: the payload of `"edit push failed"`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EditPushFailed {
    name: String,
    branch: String,
    reason: crate::graduation::PullRequestNote,
}

pub const EDIT_PUSH_FAILED: &str = "edit-push-failed";

/// EDN-FR-DZOC: bring the commit into the open pull request of the stream. It runs
/// beside the accept, which is done.
fn push_to_pull_request<R: Runtime>(
    app: &AppHandle<R>,
    target: &Target,
    stream: crate::streams::WorkStream,
) where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    use crate::graduation::PullRequestState;
    if stream.pull_request.as_ref().is_none_or(|pr| pr.state != PullRequestState::Open) {
        return;
    }
    let (app, name) = (app.clone(), target.landed.name.clone());
    let work = move || {
        let pushed = crate::graduation::push_stream_branch_now(&app, &stream.branch);
        let fields = crate::log_fields! { "stream_id" => &stream.id, "pushed" => pushed.is_ok() };
        log_info(
            &app,
            &BUFFER,
            &[Domain::Remote, Domain::Backend],
            "accepted edit push ended",
            fields,
        );
        if let Err(reason) = pushed {
            use crate::project_scope::events::EmitToProject as _;
            // A dropped event costs a toast. The branch still holds the commit.
            let failed = EditPushFailed { name, branch: stream.branch.clone(), reason };
            let _ = app.emit_project(EDIT_PUSH_FAILED, failed);
        }
    };
    beside(work);
}

/// EDN-FR-JNTL: the note to the agent of the run.
fn note_text(path: &str, taken_back: bool) -> String {
    match taken_back {
        false => format!(
            "I accepted an edit of `{path}`. It is in your working copy and committed. Read the file again before you change it, and keep this text as it is. If you wrote your own version of the same text there, remove yours."
        ),
        true => format!(
            "I took back an edit of `{path}`. The file in your working copy has its earlier text there. Read the file again before you change it."
        ),
    }
}

#[cfg(test)]
mod tests;
