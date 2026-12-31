//! The commands of the delegation card for a remote task: approve, refuse, and
//! save a returned file (`RDG-remote-delegation.md`).

use std::path::PathBuf;
use std::time::Duration;

use super::files;
use super::jobs::{
    Host as _, RemoteJobs, TaskRef, ERR_DELEGATION_NOT_FOUND, ERR_NO_APPROVAL_WAITS,
    ERR_TASK_NOT_FOUND,
};
use super::report::AppHost;
use crate::delegation::record::{self, Delegation};
use crate::fs::{RootFs, UserChosenPath};
use crate::log_fields;
use crate::logging::{log_info, log_warn, Domain, BUFFER};
use crate::project_scope::{ProjectStores, Scoped};
use crate::remote_agents::fetch;
use crate::remote_agents::operations::NoToken;

pub const ERR_FILE_NOT_FOUND: &str = "file_not_found";
pub const ERR_FETCH_FAILED: &str = "fetch_failed";
pub const ERR_WRITE_FAILED: &str = "write_failed";

const FETCH_LIMIT: Duration = Duration::from_secs(300);

fn store_of(project: &crate::project::ProjectState) -> Result<RootFs, String> {
    project.anchor().ok_or_else(|| crate::agents::ERR_NO_PROJECT_OPEN.to_string())?;
    project.require_store()
}

/// The record of `id`, live or stored.
fn record_of(jobs: &RemoteJobs, store: &RootFs, id: &str) -> Result<Delegation, String> {
    if let Some(record) = jobs.get(id) {
        return Ok(record);
    }
    record::load(store, id).ok().flatten().ok_or_else(|| ERR_DELEGATION_NOT_FOUND.to_string())
}

fn decide_impl(
    jobs: &RemoteJobs,
    store: &RootFs,
    at: &TaskRef,
    approve: bool,
) -> Result<Delegation, String> {
    match jobs.decide(at, approve) {
        // A record with no live job has nothing that waits.
        Err(error) if error == ERR_DELEGATION_NOT_FOUND => {
            let stored = record_of(jobs, store, &at.delegation_id)?;
            stored.task(&at.task_id).ok_or_else(|| ERR_TASK_NOT_FOUND.to_string())?;
            Err(ERR_NO_APPROVAL_WAITS.to_string())
        }
        other => other.map(Delegation::public),
    }
}

fn decide<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project: &crate::project::ProjectState,
    delegation_id: &str,
    task_id: &str,
    approve: bool,
) -> Result<Delegation, String> {
    let jobs = app.project_store::<RemoteJobs>();
    let decided = store_of(project).and_then(|store| {
        decide_impl(&jobs, &store, &TaskRef::new(delegation_id, task_id), approve)
    });
    logged(app, delegation_id, "the author answered a remote message", approve, decided)
}

fn logged<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    delegation_id: &str,
    message: &str,
    approve: bool,
    result: Result<T, String>,
) -> Result<T, String> {
    // A rejected id can be any text of the caller, so it is not logged.
    let id = if record::is_valid_id(delegation_id) { delegation_id } else { "invalid" };
    match &result {
        Ok(_) => log_info(
            app,
            &BUFFER,
            &[Domain::Ai],
            message,
            log_fields! { "delegationId" => id, "yes" => approve },
        ),
        Err(error) => log_warn(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "a remote delegation command failed",
            log_fields! {
                "delegationId" => id,
                "error" => crate::remote_agents::commands::code_of(error),
            },
        ),
    }
    result
}

/// `"approve remote message"` (RDG-FR-BIVT).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn approve_remote_message<R: tauri::Runtime>(
    delegation_id: String,
    task_id: String,
    app: tauri::AppHandle<R>,
    project: Scoped<'_, crate::project::ProjectState>,
) -> Result<Delegation, String> {
    decide(&app, &project, &delegation_id, &task_id, true)
}

/// `"refuse remote message"` (RDG-FR-OWRF).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn refuse_remote_message<R: tauri::Runtime>(
    delegation_id: String,
    task_id: String,
    app: tauri::AppHandle<R>,
    project: Scoped<'_, crate::project::ProjectState>,
) -> Result<Delegation, String> {
    decide(&app, &project, &delegation_id, &task_id, false)
}

/// The bytes of one returned file, or the URL to fetch them from.
pub(super) enum Source {
    Kept(Vec<u8>),
    Remote { address_id: String, url: String },
}

/// The source of one returned file.
pub(super) fn source_of(
    store: &RootFs,
    record: &Delegation,
    task_id: &str,
    file_id: &str,
) -> Result<Source, String> {
    let missing = || ERR_FILE_NOT_FOUND.to_string();
    let remote = record.task(task_id).and_then(|t| t.remote.as_ref()).ok_or_else(missing)?;
    let file = remote.files.iter().find(|f| f.id == file_id).ok_or_else(missing)?;
    if file.host.is_none() {
        let path = files::kept_path(&record.discussion_id, task_id, &file.id);
        let bytes = store.read_bytes(path).map_err(|_| missing())?;
        return Ok(Source::Kept(bytes));
    }
    let url =
        remote.protocol.as_ref().and_then(|p| p.file_urls.get(file_id)).ok_or_else(missing)?;
    Ok(Source::Remote { address_id: remote.address_id.clone(), url: url.clone() })
}

/// RDG-FR-UVCM: a file behind a URL comes with no token unless its origin is
/// trusted. Over plain HTTP it comes from a trusted origin or a loopback host.
pub(super) fn bytes_of(
    source: Source,
    token: impl Fn(&str, &str) -> Result<Option<String>, NoToken>,
) -> Result<Vec<u8>, String> {
    match source {
        Source::Kept(bytes) => Ok(bytes),
        Source::Remote { address_id, url } => {
            if !crate::remote_agents::operations::allowed_link(&url) {
                return Err(ERR_FETCH_FAILED.to_string());
            }
            let token = match token(&address_id, &url) {
                Ok(token) => token,
                Err(NoToken::Untrusted) if crate::agent_protocols::is_plain_remote(&url) => {
                    return Err(ERR_FETCH_FAILED.to_string());
                }
                Err(NoToken::Untrusted) => None,
                // RDG-FR-OSTJ: no request without the token that can be needed.
                Err(NoToken::Unreadable) => return Err(ERR_FETCH_FAILED.to_string()),
            };
            let limit = files::MAX_RETURNED_BYTES as usize;
            fetch::get(&url, token.as_deref(), FETCH_LIMIT, limit)
                .map_err(|_| ERR_FETCH_FAILED.to_string())
        }
    }
}

/// Write one returned file to `destination`, the place that the author selected
/// in the save dialog (RDG-FR-HSRA).
pub(super) fn save_to(
    store: &RootFs,
    access: &RootFs,
    record: &Delegation,
    task_id: &str,
    file_id: &str,
    destination: &str,
    token: impl Fn(&str, &str) -> Result<Option<String>, NoToken>,
) -> Result<(), String> {
    let chosen = UserChosenPath::from_frontend_response(PathBuf::from(destination))
        .ok_or_else(|| ERR_WRITE_FAILED.to_string())?;
    let source = source_of(store, record, task_id, file_id)?;
    let bytes = bytes_of(source, token)?;
    access
        .access()
        .write_bytes_at_user_choice(&chosen, &bytes)
        .map_err(|_| ERR_WRITE_FAILED.to_string())
}

/// `"save remote file"` (RDG-FR-HSRA).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_remote_file<R: tauri::Runtime>(
    delegation_id: String,
    task_id: String,
    file_id: String,
    destination: String,
    app: tauri::AppHandle<R>,
    project: Scoped<'_, crate::project::ProjectState>,
) -> Result<(), String> {
    let jobs = app.project_store::<RemoteJobs>();
    let saved = store_of(&project).and_then(|store| {
        let record = record_of(&jobs, &store, &delegation_id)?;
        let root = project.require_root()?;
        let host = AppHost::new(&app);
        let token = |address: &str, url: &str| host.token(address, url);
        save_to(&store, &root, &record, &task_id, &file_id, &destination, token)
    });
    logged(&app, &delegation_id, "a returned file was saved", true, saved)
}
