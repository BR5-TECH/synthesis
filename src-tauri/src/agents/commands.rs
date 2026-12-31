//! The Tauri commands of `AGR-agent-registry.md`.

use tauri::State;

use crate::logging::{log_warn, Domain, BUFFER};

use super::*;
use crate::project_scope::context::JoinLogged as _;

/// Record the outcome of a write. Only the operation, the scope, the agent's id,
/// and a typed error code are logged — never a nickname, a title, or the
/// instructions, which are the author's own content.
fn log_write<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    operation: &str,
    scope: AgentScope,
    id: &str,
    outcome: &Result<(), &str>,
) {
    use crate::logging::{log_info, log_warn, Domain, BUFFER};
    let scope = match scope {
        AgentScope::Project => "project",
        AgentScope::Personal => "personal",
        AgentScope::Builtin => "builtin",
        AgentScope::Remote => "remote",
    };
    match outcome {
        Ok(()) => log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "agent written",
            crate::log_fields! { "operation" => operation, "scope" => scope, "agentId" => id },
        ),
        Err(code) => log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "agent write refused",
            crate::log_fields! { "operation" => operation, "scope" => scope, "reason" => *code },
        ),
    }
}

/// The open project's worktree, or `None` when no project is open.
fn open_worktree(project: &ProjectState) -> Option<RootFs> {
    project.require_synthesis_root().ok()
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_personal_agents(
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<ProjectAgent>, String> {
    list_personal_agents_impl(&store, &project.slot_key(), open_worktree(&project).as_ref())
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_project_agents<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<ProjectAgent>, String> {
    let key = require_project(&project)?;
    let worktree = open_worktree(&project).ok_or(ERR_NO_PROJECT_OPEN)?;
    let (roster, skipped) = roster_of(&store, &key, &worktree)?;
    // PSS-FR-AGRD: a skipped file is handled, so it is invisible unless it is
    // recorded. Only the file names are logged, never their content.
    for name in skipped {
        crate::logging::log_warn(
            &app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "a project agent file was skipped",
            crate::log_fields! { "file" => name },
        );
    }
    // RAC-FR-LPIS: this read alone also holds the remote agents. No other reader
    // of the roster sees them.
    let mut roster = roster;
    let remote = crate::remote_agents::conversation_roster::entries(&app, &roster);
    roster.extend(remote);
    Ok(roster)
}

/// `"load default agent"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_default_agent<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<default_agent::DefaultAgent, String> {
    let key = project.slot_key();
    let mut loaded =
        default_agent::load_default_agent_impl(&store, &key, open_worktree(&project).as_ref())?;
    // AGR-FR-KILA: the first reader makes the identity. Without one, the memory
    // can not be read now (AGR-FR-EIQA).
    let identity = crate::agent_memory::default_identity(&app);
    if let Err(reason) = &identity {
        log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "the default agent has no identity now, so its memory can not be read",
            crate::log_fields! { "reason" => reason },
        );
    }
    loaded.agent.identity = identity.ok();
    Ok(loaded)
}

/// `"save project default model"` (AGR-FR-HTPR).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_project_default_model<R: tauri::Runtime>(
    choice: Option<default_agent::ProjectModel>,
    app: tauri::AppHandle<R>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<default_agent::DefaultAgent, String> {
    let key = require_project(&project)?;
    let result = default_agent::save_project_model_impl(&store, &key, choice);
    log_write(
        &app,
        "choose_model",
        AgentScope::Builtin,
        DEFAULT_AGENT_ID,
        &result.as_ref().map(|_| ()).map_err(String::as_str),
    );
    result?;
    let _ = app.emit_project(AGENTS_CHANGED, ());
    default_agent::load_default_agent_impl(&store, &key, open_worktree(&project).as_ref())
}

/// `"save default background model"` (AGR-FR-DRVN).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_default_background_model<R: tauri::Runtime>(
    choice: Option<default_agent::ProjectModel>,
    app: tauri::AppHandle<R>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<default_agent::DefaultAgent, String> {
    let key = project.slot_key();
    let result = default_agent::save_background_model_impl(&store, &key, choice);
    log_write(
        &app,
        "choose_background_model",
        AgentScope::Builtin,
        DEFAULT_AGENT_ID,
        &result.as_ref().map(|_| ()).map_err(String::as_str),
    );
    result?;
    let _ = app.emit_project(AGENTS_CHANGED, ());
    default_agent::load_default_agent_impl(&store, &key, open_worktree(&project).as_ref())
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn create_agent<R: tauri::Runtime>(
    scope: AgentScope,
    draft: AgentDraft,
    app: tauri::AppHandle<R>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Agent, String> {
    let result = create_agent_impl(
        &store,
        &project.slot_key(),
        open_worktree(&project).as_ref(),
        scope,
        &draft,
    );
    let id = result.as_ref().map(|a| a.id.as_str()).unwrap_or("");
    log_write(&app, "create", scope, id, &result.as_ref().map(|_| ()).map_err(String::as_str));
    let agent = result?;
    let _ = app.emit_project(AGENTS_CHANGED, ());
    owe_card(&app, &project, scope, &agent);
    Ok(agent)
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn update_agent<R: tauri::Runtime>(
    scope: AgentScope,
    id: String,
    draft: AgentDraft,
    app: tauri::AppHandle<R>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Agent, String> {
    let result = update_agent_impl(
        &store,
        &project.slot_key(),
        open_worktree(&project).as_ref(),
        scope,
        &id,
        &draft,
    );
    log_write(&app, "update", scope, &id, &result.as_ref().map(|_| ()).map_err(String::as_str));
    let agent = result?;
    let _ = app.emit_project(AGENTS_CHANGED, ());
    owe_card(&app, &project, scope, &agent);
    Ok(agent)
}

/// AGR-FR-WDMA: start the generation of a card that a save still owes.
fn owe_card<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project: &ProjectState,
    scope: AgentScope,
    agent: &Agent,
) {
    if scope != AgentScope::Builtin && wants_generated_card(agent) {
        crate::agent_conversations::generate_card_in_background(
            app.clone(),
            project.slot_key(),
            open_worktree(project),
            scope,
            agent.clone(),
        );
    }
}

/// AGR-FR-NBRZ: `"regenerate agent card"`. Async, because it waits for a model.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn regenerate_agent_card<R: tauri::Runtime>(
    scope: AgentScope,
    id: String,
    app: tauri::AppHandle<R>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Agent, String> {
    let key = project.slot_key();
    let worktree = open_worktree(&project);
    let log_sink = app.clone();
    let result = crate::project_scope::context::spawn_blocking(move || {
        let outcome =
            crate::agent_conversations::regenerate_card(&app, &key, worktree.as_ref(), scope, &id);
        if outcome.is_ok() {
            let _ = app.emit_project(AGENTS_CHANGED, ());
        }
        outcome
    })
    .await
    .join_logged(&log_sink, "agents::regenerate_agent_card")
    .map_err(|_| crate::agent_conversations::ERR_CARD_GENERATION_FAILED.to_string())?;
    result
}

/// AGR-FR-11: deleting an agent also cancels every turn in flight for it
/// (AGC-FR-20) — an agent that no longer exists should not go on answering. A
/// Project agent's turns are cancelled in the open project; a Personal agent's
/// in every project.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn delete_agent<R: tauri::Runtime>(
    scope: AgentScope,
    id: String,
    app: tauri::AppHandle<R>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
    turns: crate::project_scope::Scoped<'_, crate::agent_conversations::TurnRegistry>,
    progress: crate::project_scope::Scoped<'_, crate::progress::ProgressRegistry>,
) -> Result<Vec<ProjectAgent>, String> {
    let key = project.slot_key();
    let result = delete_agent_impl(&store, &key, open_worktree(&project).as_ref(), scope, &id);
    log_write(&app, "delete", scope, &id, &result.as_ref().map(|_| ()).map_err(String::as_str));
    let agents = result?;
    let cancel_in = match scope {
        AgentScope::Project => Some(key.as_str()),
        AgentScope::Personal | AgentScope::Builtin | AgentScope::Remote => None,
    };
    crate::agent_conversations::cancel_turns_for_agent(&app, &turns, &progress, &id, cancel_in);
    let _ = app.emit_project(AGENTS_CHANGED, ());
    Ok(agents)
}

/// AGR-FR-22: the roster answers only while a project is open.
fn require_project(project: &ProjectState) -> Result<String, String> {
    project.anchor().ok_or_else(|| ERR_NO_PROJECT_OPEN.into())
}
