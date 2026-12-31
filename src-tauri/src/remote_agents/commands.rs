//! The Tauri commands of `RMA-remote-agents.md`, and the reads that run in the
//! background: at a project open, and after the author changes an address.

use tauri::{Manager, Runtime};

use super::conversation::{ConversationSetting, Level, Unavailable};
use super::operations::Context;
use super::{Approval, RemoteAgentAddress, RemoteAgents, CHANGED_EVENT, ERR_NO_PROJECT_OPEN};
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{log_info, log_warn, Domain, BUFFER};
use crate::project::OpenProject as _;
use crate::project_scope::events::EmitToProject;
use crate::project_scope::ProjectStores;

/// The context of the open project.
pub fn context<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<Context<'_>, String> {
    let none = || ERR_NO_PROJECT_OPEN.to_string();
    let project = app.open_project_state().ok_or_else(none)?;
    let key = project.anchor().ok_or_else(none)?;
    let root = project.require_root().map_err(|_| none())?;
    let store = project.require_store()?;
    let tokens = (app.try_project_store::<RemoteAgents>().ok_or_else(none)?.tokens)(&key);
    let settings = app.try_state::<GlobalSettingsStore>().ok_or_else(none)?;
    Ok(Context { root, store, key, settings: settings.inner(), tokens })
}

fn announce<R: Runtime>(app: &tauri::AppHandle<R>) {
    let _ = app.emit_project(CHANGED_EVENT, ());
}

/// Read one address now, and log its outcome (RMA-FR-AQHS).
fn read_one<R: Runtime>(app: &tauri::AppHandle<R>, id: &str) {
    let outcome = context(app).and_then(|context| context.read(id));
    match outcome {
        Ok(Some(cached)) => log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "remote agent address read",
            log_fields! {
                "addressId" => id,
                "agents" => cached.agents.len(),
                "error" => cached.error.map_or("none", |e| e.code()),
            },
        ),
        Ok(None) => {}
        Err(error) => log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "remote agent address not read",
            log_fields! { "addressId" => id, "error" => code_of(&error) },
        ),
    }
}

/// A code of this module, or `error` for a text that can hold a path.
pub(crate) fn code_of(error: &str) -> &str {
    let known = error.chars().all(|c| c.is_ascii_lowercase() || c == '_') && error.len() <= 40;
    if known {
        error
    } else {
        "error"
    }
}

/// Read each of `ids` on a thread of its own, so one slow address does not hold
/// another. The answer joins when the caller waits for it.
pub fn read_in_background<R: Runtime>(
    app: &tauri::AppHandle<R>,
    ids: Vec<String>,
) -> Vec<std::thread::JoinHandle<()>> {
    let registry = app.project_store::<RemoteAgents>();
    let ids: Vec<String> = ids.into_iter().filter(|id| registry.claim_read(id)).collect();
    if !ids.is_empty() {
        announce(app);
    }
    ids.into_iter()
        .map(|id| {
            let app = app.clone();
            crate::project_scope::context::thread_spawn(move || {
                let registry = app.project_store::<RemoteAgents>();
                registry.run_read(&id, || read_one(&app, &id));
                announce(&app);
                agents_changed(&app);
            })
        })
        .collect()
}

/// RMA-FR-DKIS: a project opened, so its trusted addresses are read.
pub fn on_content_root_mounted<R: Runtime>(app: &tauri::AppHandle<R>) {
    let Ok(context) = context(app) else { return };
    match context.addresses() {
        Ok(addresses) => {
            drop(read_in_background(app, addresses.into_iter().map(|a| a.id).collect()));
        }
        Err(error) => log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "remote agent addresses not read",
            log_fields! { "error" => code_of(&error) },
        ),
    }
}

/// The list as it stands.
pub fn list<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<Vec<RemoteAgentAddress>, String> {
    let reading = app.project_store::<RemoteAgents>().reading();
    let mut addresses = context(app)?.list(&reading)?;
    // RAC-FR-PPFL: a nickname that a local agent or an earlier remote agent
    // holds shows in the settings too.
    let mut held = local_nicknames(app).unwrap_or_default();
    let conversations = addresses.iter_mut().flat_map(|a| &mut a.conversations);
    for conversation in conversations.filter(|c| c.enabled) {
        match held.iter().any(|n| n.eq_ignore_ascii_case(&conversation.nickname)) {
            true => conversation.reason = Some(Unavailable::NicknameTaken),
            false => held.push(conversation.nickname.clone()),
        }
    }
    Ok(addresses)
}

/// Run one change, announce it, start the reads it needs, and answer the list.
fn changed<R: Runtime>(
    app: &tauri::AppHandle<R>,
    operation: &str,
    result: Result<Vec<String>, String>,
) -> Result<Vec<RemoteAgentAddress>, String> {
    match result {
        Ok(read) => {
            log_info(
                app,
                &BUFFER,
                &[Domain::Backend],
                "remote agents changed",
                log_fields! { "operation" => operation },
            );
            drop(read_in_background(app, read));
            announce(app);
            agents_changed(app);
            list(app)
        }
        Err(error) => {
            log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "remote agent operation refused",
                log_fields! { "operation" => operation, "error" => code_of(&error) },
            );
            Err(error)
        }
    }
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_remote_agent_addresses<R: Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<Vec<RemoteAgentAddress>, String> {
    list(&app)
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn add_remote_agent_address<R: Runtime>(
    app: tauri::AppHandle<R>,
    url: String,
    token: Option<String>,
) -> Result<Vec<RemoteAgentAddress>, String> {
    let result = context(&app).and_then(|c| c.add(&url, token.as_deref())).map(|id| vec![id]);
    changed(&app, "add", result)
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn update_remote_agent_address<R: Runtime>(
    app: tauri::AppHandle<R>,
    address_id: String,
    url: String,
) -> Result<Vec<RemoteAgentAddress>, String> {
    let result = context(&app).and_then(|c| c.update(&address_id, &url));
    changed(&app, "update", result.map(|()| vec![address_id]))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn remove_remote_agent_address<R: Runtime>(
    app: tauri::AppHandle<R>,
    address_id: String,
) -> Result<Vec<RemoteAgentAddress>, String> {
    let result = context(&app).and_then(|c| c.remove(&address_id));
    changed(&app, "remove", result.map(|()| Vec::new()))
}

/// Reads every trusted address, and answers when each one was read.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn refresh_remote_agents<R: Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<Vec<RemoteAgentAddress>, String> {
    let ids = context(&app)?.addresses()?.into_iter().map(|a| a.id).collect();
    for thread in read_in_background(&app, ids) {
        let _ = thread.join();
    }
    list(&app)
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn trust_remote_agent_address<R: Runtime>(
    app: tauri::AppHandle<R>,
    address_id: String,
    url: String,
    origin: Option<String>,
) -> Result<Vec<RemoteAgentAddress>, String> {
    let result = context(&app).and_then(|c| c.trust(&address_id, &url, origin.as_deref()));
    changed(&app, "trust", result.map(|()| vec![address_id]))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_remote_agent_token<R: Runtime>(
    app: tauri::AppHandle<R>,
    address_id: String,
    token: String,
) -> Result<Vec<RemoteAgentAddress>, String> {
    let result = context(&app).and_then(|c| c.set_token(&address_id, &token));
    changed(&app, "set_token", result.map(|()| vec![address_id]))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn clear_remote_agent_token<R: Runtime>(
    app: tauri::AppHandle<R>,
    address_id: String,
) -> Result<Vec<RemoteAgentAddress>, String> {
    let result = context(&app).and_then(|c| c.clear_token(&address_id));
    changed(&app, "clear_token", result.map(|()| vec![address_id]))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_remote_agent_setting<R: Runtime>(
    app: tauri::AppHandle<R>,
    address_id: String,
    key: String,
    enabled: bool,
    approval: Approval,
) -> Result<Vec<RemoteAgentAddress>, String> {
    let setting = super::config::AgentSetting { enabled, approval };
    let result = context(&app).and_then(|c| c.set_setting(&address_id, &key, setting));
    changed(&app, "set_setting", result.map(|()| Vec::new()))
}

/// `"set remote conversation"` (RAC-FR-XDSM).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
#[allow(clippy::too_many_arguments)]
pub fn set_remote_conversation<R: Runtime>(
    app: tauri::AppHandle<R>,
    address_id: String,
    card_key: String,
    enabled: bool,
    nickname: String,
    title: String,
    level: Level,
) -> Result<Vec<RemoteAgentAddress>, String> {
    let setting = ConversationSetting { card_key, enabled, nickname, title, level };
    let result = context(&app)
        .and_then(|c| c.set_conversation(&address_id, setting, &local_nicknames(&app)?));
    let answer = changed(&app, "set_conversation", result.map(|()| Vec::new()));
    agents_changed(&app);
    answer
}

/// `"accept remote conversation level"` (RAC-FR-MVLA).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn accept_remote_conversation_level<R: Runtime>(
    app: tauri::AppHandle<R>,
    address_id: String,
    card_key: String,
    level: Level,
) -> Result<Vec<RemoteAgentAddress>, String> {
    let result = context(&app).and_then(|c| c.accept_level(&address_id, &card_key, level));
    let answer = changed(&app, "accept_level", result.map(|()| Vec::new()));
    agents_changed(&app);
    answer
}

/// The nicknames of the local agents of the open project (RAC-FR-JQZC).
fn local_nicknames<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<Vec<String>, String> {
    let project = app.open_project_state().ok_or(ERR_NO_PROJECT_OPEN)?;
    let key = project.anchor().ok_or(ERR_NO_PROJECT_OPEN)?;
    let worktree = project.require_synthesis_root().map_err(|_| ERR_NO_PROJECT_OPEN)?;
    let settings = app.try_state::<GlobalSettingsStore>().ok_or(ERR_NO_PROJECT_OPEN)?;
    let roster = crate::agents::list_project_agents_impl(&settings, &key, &worktree)?;
    // A Personal agent that a remote agent shadows does not hold its nickname.
    Ok(roster
        .into_iter()
        .filter(|p| p.availability != crate::agents::AgentAvailability::Shadowed)
        .map(|p| p.agent.nickname)
        .collect())
}

/// Each surface that shows agents reads them again (AGR-FR-ZRJD).
fn agents_changed<R: Runtime>(app: &tauri::AppHandle<R>) {
    let _ = app.emit_project(crate::agents::AGENTS_CHANGED, ());
}
