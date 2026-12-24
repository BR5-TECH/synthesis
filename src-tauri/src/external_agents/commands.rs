//! The Tauri commands of `EXA-external-agent-connections.md`.

use tauri::State;

use crate::runtime::AppHandle;

use super::connections::{self, CreatedConnection, ExternalConnections, ERR_NO_PROJECT_OPEN};
use crate::agent_mcp;
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};
use crate::project::ProjectState;
use crate::project_scope::events::EmitToProject as _;

const DOMAINS: [Domain; 2] = [Domain::Ai, Domain::Backend];

/// EXA-FR-WCES.
pub const CHANGED: &str = "external-connections-changed";

fn project_of(project: &ProjectState) -> Result<String, String> {
    project.root().and(project.anchor()).ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())
}

/// EXA-FR-FBSF: a refusal with its code alone.
fn logged<T>(app: &AppHandle, operation: &str, result: Result<T, String>) -> Result<T, String> {
    if let Err(code) = &result {
        logging::log_warn(
            app,
            &BUFFER,
            &DOMAINS,
            "external connection operation refused",
            log_fields! { "operation" => operation, "error" => code },
        );
    }
    result
}

fn endpoint() -> Result<std::sync::Arc<agent_mcp::EndpointHandle>, String> {
    agent_mcp::agent_mcp_endpoint().map_err(|_| connections::ERR_ENDPOINT_UNAVAILABLE.to_string())
}

/// EXA-FR-KSTQ.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn list_external_connections(
    app: AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
    store: State<'_, GlobalSettingsStore>,
) -> Result<ExternalConnections, String> {
    let result = project_of(&project)
        .and_then(|id| connections::list(&store, &id, agent_mcp::running_port()));
    logged(&app, "list", result)
}

/// EXA-FR-LORZ.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn create_external_connection(
    app: AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
    store: State<'_, GlobalSettingsStore>,
    name: String,
) -> Result<CreatedConnection, String> {
    let result = project_of(&project).and_then(|id| {
        let agents = crate::factory::discussions::routing::nicknames(&app);
        connections::create(&store, &*endpoint()?, &id, &agents, name.trim())
    });
    let created = logged(&app, "create", result)?;
    announce(&app, "external connection created", &created.connection.id);
    Ok(created)
}

/// EXA-FR-QSHG.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn remove_external_connection(
    app: AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
    store: State<'_, GlobalSettingsStore>,
    id: String,
) -> Result<(), String> {
    let result = project_of(&project).and_then(|p| connections::remove(&store, &p, &id));
    logged(&app, "remove", result)?;
    announce(&app, "external connection removed", &id);
    Ok(())
}

/// EXA-FR-DONE.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn save_current_external_port(
    app: AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
    store: State<'_, GlobalSettingsStore>,
) -> Result<ExternalConnections, String> {
    let result = project_of(&project).and_then(|id| {
        let port = endpoint()?.port();
        connections::save_port(&store, port)?;
        connections::list(&store, &id, Some(port))
    });
    logged(&app, "save_port", result)
}

/// EXA-FR-WCES, EXA-FR-FBSF: tell the window and the log, with the id alone.
pub(super) fn announce<R: tauri::Runtime>(app: &AppHandle<R>, message: &str, id: &str)
where
    AppHandle<R>: logging::LogSink + Clone + Send + 'static,
{
    logging::log_info(app, &BUFFER, &DOMAINS, message, log_fields! { "connection" => id });
    let _ = app.emit_project(CHANGED, ());
}
