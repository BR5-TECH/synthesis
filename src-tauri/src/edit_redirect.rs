//! The edit redirect of a protected branch (`ERS-edit-redirect-session.md`).
//!
//! The author can edit a file of the code branch while the active branch is a
//! main branch. The application then sends the edit to a work stream. This
//! module keeps the choice of the author in memory for the open project, finds
//! the stream that the choice names, and writes a redirected save into the
//! working copy of that stream and onto the branch of that stream.
//!
//! Nothing here checks out a branch, activates a worktree, or writes the active
//! worktree (ERS-FR-DKRJ). A redirected save runs no main branch write check,
//! because it writes no main branch (ERS-FR-ZQIO).

use crate::project::OpenProject as _;
use crate::project_scope::events::EmitToProject;
use crate::project_scope::ProjectStores;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::artifacts::{ArtifactContents, SaveResult};
use crate::fs;
use crate::log_fields;
use crate::logging::{self, Domain};
use crate::streams::{self, WorkStream};

#[cfg(test)]
pub(crate) mod tests;

/// ERS-FR-NEOA: the path is inside the `.synthesis/` folder, which a redirect
/// never covers.
pub const ERR_EDIT_REDIRECT_NOT_APPLICABLE: &str = "edit_redirect_not_applicable";

/// ERS: the event that tells a reader to ask `get_edit_redirect` again.
pub const EDIT_REDIRECT_CHANGED: &str = "edit-redirect-changed";

/// The folder of the project that holds tasks, notes and configuration.
const SYNTHESIS_FOLDER: &str = ".synthesis";

/// ERS-FR-IABE: the edit redirect of the open project, as the frontend reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum EditRedirect {
    Stream { stream_id: String, stream_name: String, stream_branch: String },
    Direct,
}

/// ERS-FR-QPLG: what the author chose.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum EditRedirectChoice {
    NewStream { name: String },
    Stream { stream_id: String },
    Direct,
}

/// What the state keeps: the id of a stream, or the direct write.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Recorded {
    Stream(String),
    Direct,
}

/// ERS-FR-UTOZ: the choice of one open project. It is in memory only.
#[derive(Default)]
pub struct EditRedirectState {
    choice: Mutex<Option<Recorded>>,
}

impl EditRedirectState {
    fn current(&self) -> Option<Recorded> {
        self.choice.lock().ok().and_then(|guard| guard.clone())
    }

    fn replace(&self, next: Option<Recorded>) {
        if let Ok(mut guard) = self.choice.lock() {
            *guard = next;
        }
    }

    /// Drop the choice when it names `stream_id`. True when it did.
    fn clear_stream(&self, stream_id: &str) -> bool {
        let Ok(mut guard) = self.choice.lock() else {
            return false;
        };
        if *guard == Some(Recorded::Stream(stream_id.to_string())) {
            *guard = None;
            return true;
        }
        false
    }
}

/// The payload of `"edit redirect changed"`: a signal, not a carrier.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct EditRedirectChangedPayload {
    project_key: String,
}

fn announce<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let project_key = app.open_project_state().map(|state| state.slot_key()).unwrap_or_default();
    if let Err(error) =
        app.emit_project(EDIT_REDIRECT_CHANGED, EditRedirectChangedPayload { project_key })
    {
        logging::log_warn(
            app,
            &logging::BUFFER,
            &[Domain::Backend],
            "edit redirect changed event was not delivered",
            log_fields! { "error" => error.to_string() },
        );
    }
}

/// A refusal is a failure path, so it is logged with the stream and the typed
/// error (ERS-FR-HMVT). No path of a file and no content reaches the record.
fn refuse<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    message: &str,
    stream_id: &str,
    reason: &str,
) -> String {
    logging::log_warn(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        message,
        log_fields! { "stream_id" => stream_id.to_string(), "reason" => reason.to_string() },
    );
    reason.to_string()
}

fn summary_of(stream: &WorkStream) -> EditRedirect {
    EditRedirect::Stream {
        stream_id: stream.id.clone(),
        stream_name: stream.name.clone(),
        stream_branch: stream.branch.clone(),
    }
}

/// ERS-FR-QYPZ, ERS-FR-CAOS: the live stream with this id and the content root of
/// its working copy.
///
/// A stream that a run holds is accepted (ERS-FR-LDGX). The working copy is a
/// directory that stands on the disk, or the stream is missing.
pub(crate) fn live_stream_root<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    message: &str,
) -> Result<(WorkStream, fs::RootFs), String> {
    let stream = streams::stream_by_id(app, stream_id)
        .ok_or_else(|| refuse(app, message, stream_id, streams::ERR_UNKNOWN_STREAM))?;
    let access = fs::ide_instance(app)
        .ok_or_else(|| refuse(app, message, stream_id, streams::ERR_NO_PROJECT_OPEN))?;
    if !access.is_dir(stream.worktree()) {
        return Err(refuse(app, message, stream_id, streams::ERR_STREAM_MISSING));
    }
    // An id is relative to the content root, so a co-located project reads and
    // writes under the root offset of the working copy, as an activation does
    // (ERS-FR-DOWW).
    let offset = app.open_project_state().map(|project| project.root_offset()).unwrap_or_default();
    let root =
        fs::RootFs::new(crate::worktree::content_root_in(&stream.worktree(), &offset), access);
    Ok((stream, root))
}

/// ERS-FR-NEOA: whether `id` is the `.synthesis/` folder of the project or a path
/// inside it. The path is read as written, with `.` and `..` folded away.
fn is_synthesis_path(id: &str) -> bool {
    let mut parts: Vec<&str> = Vec::new();
    for part in id.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.first().is_some_and(|first| first.eq_ignore_ascii_case(SYNTHESIS_FOLDER))
}

/// The stream and the working copy that a redirected load or save of `id` act on.
fn redirected_target<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    operation: &str,
    stream_id: &str,
    id: &str,
) -> Result<(WorkStream, fs::RootFs), String> {
    let message = format!("redirected {operation} refused");
    if is_synthesis_path(id) {
        return Err(refuse(app, &message, stream_id, ERR_EDIT_REDIRECT_NOT_APPLICABLE));
    }
    let (stream, root) = live_stream_root(app, stream_id, &message)?;
    // The same containment rules as for the active root (PST-FR-26, PST-FR-27).
    crate::library::ensure_inside_root(app, &root, operation, id)?;
    Ok((stream, root))
}

/// ERS-FR-DOWW, ERS-FR-CUIP: the content and the checksum of `id` as the working
/// copy of the stream holds it, an edit that is not committed included.
///
/// A path that the working copy does not hold fails as a load of the active
/// root fails. The content tracker is not touched: it belongs to the active
/// worktree.
pub(crate) fn load_in_stream<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    id: &str,
) -> Result<ArtifactContents, String> {
    let fields = || log_fields! { "stream_id" => stream_id.to_string() };
    logging::log_debug(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        "redirected load started",
        fields(),
    );
    let (_stream, root) = redirected_target(app, "load_artifact_contents_by_id", stream_id, id)?;
    match crate::artifacts::read_contents(&root, id) {
        Ok(contents) => {
            logging::log_debug(
                app,
                &logging::BUFFER,
                &[Domain::Backend],
                "redirected load finished",
                fields(),
            );
            Ok(contents)
        }
        Err(reason) => {
            logging::log_warn(
                app,
                &logging::BUFFER,
                &[Domain::Backend],
                "redirected load failed",
                log_fields! {
                    "stream_id" => stream_id.to_string(),
                    "reason" => reason.lines().next().unwrap_or("").to_string(),
                },
            );
            Err(reason)
        }
    }
}

/// ERS-FR-ZQIO, ERS-FR-FNXP: write `id` in the working copy of the stream, and
/// commit that one path on the branch of the stream.
///
/// The write follows the rules of a save of the active root: containment, the
/// line-ending convention, the Flow schema check. It runs no main branch write
/// check. The commit is best effort: a commit that fails is logged and does not
/// fail the save, and the next redirected save of the file commits it again.
pub(crate) fn save_in_stream<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    id: &str,
    body: &str,
) -> Result<SaveResult, String> {
    logging::log_debug(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        "redirected save started",
        log_fields! { "stream_id" => stream_id.to_string() },
    );
    let (_stream, root) = redirected_target(app, "save_artifact_contents", stream_id, id)?;
    let saved =
        crate::artifacts::save_validated_untracked(&root, id, body).inspect_err(|reason| {
            logging::log_error(
                app,
                &logging::BUFFER,
                &[Domain::Backend],
                "redirected save refused",
                log_fields! {
                    "stream_id" => stream_id.to_string(),
                    "reason" => reason.lines().next().unwrap_or("").to_string(),
                },
            );
        })?;
    commit_saved_path(app, &root, stream_id, id);
    logging::log_debug(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        "redirected save finished",
        log_fields! { "stream_id" => stream_id.to_string() },
    );
    Ok(saved)
}

/// ERS-FR-FNXP: the commit of one path on the stream branch. It never fails the
/// save that called it. False says that the branch holds these bytes already.
pub(crate) fn commit_saved_path<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    stream_id: &str,
    id: &str,
) -> bool {
    let message = format!("Edit {id}");
    let committed = crate::git::commit_exact_paths(root, &message, &[id.to_string()]);
    let changed = !matches!(&committed, Err(reason) if reason == crate::git::ERR_NOTHING_TO_COMMIT);
    match committed {
        Ok(outcome) => logging::log_info(
            app,
            &logging::BUFFER,
            &[Domain::Backend],
            "redirected save committed",
            log_fields! {
                "stream_id" => stream_id.to_string(),
                "commit" => outcome.commit_id,
            },
        ),
        // The bytes that were written equal the bytes the branch holds.
        Err(reason) if reason == crate::git::ERR_NOTHING_TO_COMMIT => logging::log_debug(
            app,
            &logging::BUFFER,
            &[Domain::Backend],
            "redirected save changed nothing to commit",
            log_fields! { "stream_id" => stream_id.to_string() },
        ),
        Err(reason) => logging::log_warn(
            app,
            &logging::BUFFER,
            &[Domain::Backend],
            "redirected save could not be committed",
            log_fields! {
                "stream_id" => stream_id.to_string(),
                "reason" => reason.lines().next().unwrap_or("").to_string(),
            },
        ),
    }
    changed
}

/// ERS-FR-IABE: the redirect of the open project. It reads memory and the record
/// of the stream, and writes nothing to the disk.
///
/// A choice that names a stream that is gone reads as no choice.
pub(crate) fn get_in<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<EditRedirect> {
    let state = app.try_project_store::<EditRedirectState>()?;
    match state.current()? {
        Recorded::Direct => Some(EditRedirect::Direct),
        Recorded::Stream(stream_id) => match streams::stream_by_id(app, &stream_id) {
            Some(stream) => Some(summary_of(&stream)),
            None => {
                state.clear_stream(&stream_id);
                None
            }
        },
    }
}

/// EDN-FR-NTFF: the stream of the choice of the session, where it is one.
pub(crate) fn chosen_stream<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<String> {
    match get_in(app)? {
        EditRedirect::Stream { stream_id, .. } => Some(stream_id),
        EditRedirect::Direct => None,
    }
}

/// ERS-FR-QPLG, ERS-FR-IWPO, ERS-FR-QYPZ: record a choice and return it.
pub(crate) fn set_in<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    choice: EditRedirectChoice,
) -> Result<EditRedirect, String> {
    let state = app
        .try_project_store::<EditRedirectState>()
        .ok_or_else(|| streams::ERR_NO_PROJECT_OPEN.to_string())?;
    let (next, redirect) = match choice {
        EditRedirectChoice::Direct => (Recorded::Direct, EditRedirect::Direct),
        EditRedirectChoice::Stream { stream_id } => {
            let (stream, _root) = live_stream_root(app, &stream_id, "edit redirect refused")?;
            (Recorded::Stream(stream.id.clone()), summary_of(&stream))
        }
        EditRedirectChoice::NewStream { name } => {
            let stream = create_stream_on_active_branch(app, name)?;
            (Recorded::Stream(stream.id.clone()), summary_of(&stream))
        }
    };
    let (kind, stream_id) = match &next {
        Recorded::Direct => ("direct", String::new()),
        Recorded::Stream(id) => ("stream", id.clone()),
    };
    state.replace(Some(next));
    logging::log_info(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        "edit redirect set",
        log_fields! { "kind" => kind, "stream_id" => stream_id },
    );
    announce(app);
    Ok(redirect)
}

/// ERS-FR-IWPO: a stream whose base branch is the branch checked out in the
/// active worktree. A detached head names no branch, so it refuses. The
/// refusals of the stream creation return unchanged.
pub(crate) fn create_stream_on_active_branch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    name: String,
) -> Result<WorkStream, String> {
    let root = app
        .open_project_state()
        .ok_or_else(|| streams::ERR_NO_PROJECT_OPEN.to_string())?
        .require_root()?;
    let repository = git2::Repository::discover(&*root)
        .map_err(|_| refuse(app, "edit redirect refused", "", streams::ERR_NOT_A_GIT_REPOSITORY))?;
    let base = crate::git::current_branch(&repository).ok_or_else(|| {
        refuse(app, "edit redirect refused", "", streams::ERR_BASE_BRANCH_REQUIRED)
    })?;
    let key = crate::project_scope::ProjectKey(
        crate::project_scope::context::current().unwrap_or_default(),
    );
    streams::create_work_stream(app.clone(), name, Some(base), None, key)
}

/// ERS-FR-NRVB: drop the choice. A project with no choice answers without error.
pub(crate) fn clear_in<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(state) = app.try_project_store::<EditRedirectState>() {
        state.replace(None);
    }
    logging::log_info(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        "edit redirect cleared",
        log_fields! {},
    );
    announce(app);
}

/// ERS-FR-JKOZ: the work streams of the project changed. A choice that names a
/// stream that is gone is cleared, and readers are told. The removal is never
/// refused because of the choice.
pub fn on_work_streams_changed<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Some(state) = app.try_project_store::<EditRedirectState>() else {
        return;
    };
    let Some(Recorded::Stream(stream_id)) = state.current() else {
        return;
    };
    if streams::stream_by_id(app, &stream_id).is_some() {
        return;
    }
    if state.clear_stream(&stream_id) {
        logging::log_info(
            app,
            &logging::BUFFER,
            &[Domain::Backend],
            "edit redirect cleared: its stream was removed",
            log_fields! { "stream_id" => stream_id },
        );
        announce(app);
    }
}

/// ERS-FR-IABE: the edit redirect of the open project, or null.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_edit_redirect<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<Option<EditRedirect>, String> {
    Ok(get_in(&app))
}

/// ERS-FR-QPLG: record the choice of the author.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_edit_redirect<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    choice: EditRedirectChoice,
) -> Result<EditRedirect, String> {
    set_in(&app, choice)
}

/// ERS-FR-NRVB: drop the choice of the author.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn clear_edit_redirect<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    clear_in(&app);
    Ok(())
}
