//! The Tauri commands of the memory (MEM contract surface).

use serde::Serialize;
use tauri::{AppHandle, Runtime, State};

use super::core::{AgentMemory, MemoryResult, Remembered, RetireReason, Revision, Writer};
use super::model::{
    AgentIdentity, Draft, Dream, MemoryEntry, MemoryError, MemoryEvent, Recalled, Scope, Status,
};
use super::{authors_memory, default_identity};
use crate::actors::present_person;
use crate::agent_conversations::dreaming::stop_dream;
use crate::agent_conversations::{OwnedRoots, ERR_NO_PROJECT_OPEN};
use crate::global_settings::{GlobalSettingsStore, MemorySettings};
use crate::log_fields;
use crate::logging::{log_debug, log_info, log_warn, Domain, LogSink, BUFFER};
use crate::project::ProjectState;
use crate::project_scope::events::EmitToProject;
use crate::project_scope::Scoped;

/// MEM contract surface: `"agent memory changed"`.
pub const MEMORY_CHANGED: &str = "agent-memory-changed";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Changed {
    owner: AgentIdentity,
    scope: Scope,
    discussion_id: Option<String>,
}

/// MEM-FR-HKGQ.
pub fn emit_changed<R: Runtime>(
    app: &AppHandle<R>,
    owner: &AgentIdentity,
    scope: Scope,
    discussion_id: Option<&str>,
) {
    let discussion_id = discussion_id.map(str::to_string);
    let _ =
        app.emit_project(MEMORY_CHANGED, Changed { owner: owner.clone(), scope, discussion_id });
}

/// ACI-FR-GRYU: the person who works in the project now. No command names a person.
fn author<R: Runtime>(app: &AppHandle<R>) -> Writer {
    Writer::author().by(present_person(app))
}

/// The owner that a command names: the identity of an agent with a memory.
fn known_owner<R: Runtime>(app: &AppHandle<R>, owner: &str) -> MemoryResult<AgentIdentity> {
    let default = default_identity(app).map_err(MemoryError::Unavailable)?;
    match AgentIdentity::parse(owner) {
        Some(owner) if owner == default => Ok(owner),
        _ => Err(MemoryError::UnknownOwner),
    }
}

/// The memory for a command. A command on the `project` scope needs a project.
pub(super) fn memory<R: Runtime>(
    app: &AppHandle<R>,
    project: &ProjectState,
    owner: &str,
    scope: Option<Scope>,
) -> Result<AgentMemory, String>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    let roots = match project.anchor() {
        Some(_) => {
            let root = project.require_root().map_err(|_| ERR_NO_PROJECT_OPEN.to_string())?;
            let store = project.require_store()?;
            let synthesis = project.require_synthesis_root()?;
            Some(OwnedRoots::new(root, store).with_synthesis(synthesis))
        }
        None if scope == Some(Scope::Project) => return Err(ERR_NO_PROJECT_OPEN.to_string()),
        None => None,
    };
    let owner = known_owner(app, owner);
    let owner = if owner.is_ok() {
        owner.map_err(|e| e.code().to_string())
    } else {
        done(app, "open", scope, owner)
    }?;
    Ok(authors_memory(app, &owner, roots.as_ref()))
}

/// MEM-FR-VXCR: the name and the outcome of an operation, with no text.
fn done<R: Runtime, T>(
    app: &AppHandle<R>,
    operation: &'static str,
    scope: Option<Scope>,
    outcome: MemoryResult<T>,
) -> Result<T, String>
where
    AppHandle<R>: LogSink,
{
    match &outcome {
        Ok(_) => log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "agent memory operation",
            log_fields! { "operation" => operation, "scope" => scope.map(Scope::as_str) },
        ),
        Err(error) => log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "agent memory operation refused",
            log_fields! {
                "operation" => operation, "scope" => scope.map(Scope::as_str),
                "code" => error.code(), "reason" => error.reason(),
            },
        ),
    }
    outcome.map_err(|error| error.code().to_string())
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_agent_memory<R: Runtime>(
    owner: String,
    scope: Scope,
    status: Option<Status>,
    query: Option<String>,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<Vec<Recalled>, String> {
    let entries =
        memory(&app, &project, &owner, Some(scope))?.list(scope, status, query.as_deref());
    if entries.is_err() {
        return done(&app, "list", Some(scope), entries);
    }
    if let Ok(entries) = &entries {
        log_debug(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "agent memory listed",
            log_fields! { "scope" => scope.as_str(), "entries" => entries.len() },
        );
    }
    entries.map_err(|error| error.code().to_string())
}

/// With an id, the entry of that id is revised. With no id, the entry is new,
/// and a similar one does not stop it: the author sees the list and decides.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_agent_memory_entry<R: Runtime>(
    owner: String,
    scope: Scope,
    draft: Draft,
    id: Option<String>,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<MemoryEntry, String> {
    stop_dream(&app);
    let memory = memory(&app, &project, &owner, Some(scope))?;
    let saved = match id {
        Some(id) => memory.revise(
            &id,
            Revision {
                kind: Some(draft.kind),
                title: Some(draft.title),
                body: Some(draft.body),
                sources: None,
                expires_at: Some(draft.expires_at),
                tags: Some(draft.tags),
                check_at: Some(draft.check_at),
            },
            &author(&app),
        ),
        None => save_new(&memory, scope, draft, &author(&app)),
    };
    let saved = done(&app, "save", Some(scope), saved)?;
    emit_changed(&app, memory.owner(), scope, None);
    Ok(saved)
}

fn save_new(
    memory: &AgentMemory,
    scope: Scope,
    draft: Draft,
    writer: &Writer,
) -> MemoryResult<MemoryEntry> {
    let mut keeps = Vec::new();
    loop {
        match memory.remember(scope, draft.clone(), &[], &keeps, writer)? {
            Remembered::Added(entry) | Remembered::Already(entry) => return Ok(entry),
            Remembered::SimilarExists(similar) => keeps.extend(similar.into_iter().map(|e| e.id)),
        }
    }
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn pin_agent_memory_entry<R: Runtime>(
    owner: String,
    scope: Scope,
    id: String,
    pinned: bool,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<MemoryEntry, String> {
    stop_dream(&app);
    let memory = memory(&app, &project, &owner, Some(scope))?;
    let entry = done(&app, "pin", Some(scope), memory.pin(&id, pinned))?;
    emit_changed(&app, memory.owner(), scope, None);
    Ok(entry)
}

/// MEM-FR-UNID: the person read the entry, and it is true.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn confirm_agent_memory_entry<R: Runtime>(
    owner: String,
    scope: Scope,
    id: String,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<MemoryEntry, String> {
    stop_dream(&app);
    let memory = memory(&app, &project, &owner, Some(scope))?;
    let confirmed = match present_person(&app) {
        Some(person) => memory.confirm(&id, None, &Writer::author().by(Some(person))),
        None => Err(MemoryError::UnknownPerson),
    };
    let entry = done(&app, "confirm", Some(scope), confirmed)?;
    emit_changed(&app, memory.owner(), scope, None);
    Ok(entry)
}

/// MMU-FR-XWVQ: the agent uses the entry no more. It stays with the forgotten ones.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn retire_agent_memory_entry<R: Runtime>(
    owner: String,
    scope: Scope,
    id: String,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<MemoryEntry, String> {
    stop_dream(&app);
    let memory = memory(&app, &project, &owner, Some(scope))?;
    let retired = memory.retire(&id, RetireReason::Wrong, &author(&app));
    let entry = done(&app, "retire", Some(scope), retired)?;
    emit_changed(&app, memory.owner(), scope, None);
    Ok(entry)
}

/// With no id, the whole scope goes.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn erase_agent_memory<R: Runtime>(
    owner: String,
    scope: Scope,
    id: Option<String>,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<(), String> {
    stop_dream(&app);
    let memory = memory(&app, &project, &owner, Some(scope))?;
    let erased = match id {
        Some(id) => memory.erase(&id, &author(&app)),
        None => memory.erase_scope(scope, &author(&app)).map(|()| scope),
    };
    let scope = done(&app, "erase", Some(scope), erased)?;
    emit_changed(&app, memory.owner(), scope, None);
    Ok(())
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_agent_memory_events<R: Runtime>(
    owner: String,
    discussion_id: String,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<Vec<MemoryEvent>, String> {
    let memory = memory(&app, &project, &owner, Some(Scope::Project))?;
    match memory.events(&discussion_id) {
        // A discussion shows no line for a memory that can not be read; the
        // reason is in the log already.
        Err(MemoryError::Unavailable(_)) => Ok(Vec::new()),
        events => events.map_err(|error| error.code().to_string()),
    }
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn undo_agent_memory_change<R: Runtime>(
    owner: String,
    event_id: String,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<(), String> {
    stop_dream(&app);
    let memory = memory(&app, &project, &owner, None)?;
    let scope = done(&app, "undo", None, memory.undo(&event_id, present_person(&app)))?;
    emit_changed(&app, memory.owner(), scope, None);
    Ok(())
}

/// DRM contract surface.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_agent_dreams<R: Runtime>(
    owner: String,
    limit: Option<usize>,
    app: AppHandle<R>,
    project: Scoped<'_, ProjectState>,
) -> Result<Vec<Dream>, String> {
    const USUAL: usize = 20;
    let memory = memory(&app, &project, &owner, Some(Scope::Project))?;
    match memory.dreams(limit.unwrap_or(USUAL)) {
        // As for the lines of a discussion: the reason is in the log already.
        Err(MemoryError::Unavailable(_)) => Ok(Vec::new()),
        dreams => dreams.map_err(|error| error.code().to_string()),
    }
}

#[project_scope_macros::blocking_command]
pub fn load_agent_memory_settings(
    store: State<'_, GlobalSettingsStore>,
) -> Result<MemorySettings, String> {
    store.load_memory_settings()
}

#[project_scope_macros::blocking_command]
pub fn save_agent_memory_settings<R: Runtime>(
    settings: MemorySettings,
    app: AppHandle<R>,
    store: State<'_, GlobalSettingsStore>,
) -> Result<MemorySettings, String> {
    store.save_memory_settings(settings)?;
    log_info(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "agent memory settings saved",
        log_fields! { "enabled" => settings.enabled, "review" => settings.review },
    );
    Ok(settings)
}
