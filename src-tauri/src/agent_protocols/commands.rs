//! The Tauri commands of the protocol agent backends (PAB contract surface).

use tauri::State;

use super::*;
use crate::logging;

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_protocol_backends(
    app: crate::runtime::AppHandle,
    store: State<'_, GlobalSettingsStore>,
    backends: State<'_, ProtocolBackends>,
) -> Result<Vec<ProtocolBackend>, String> {
    let result = list_impl(&store, &backends);
    log_outcome(&app, &logging::BUFFER, "list", LogSubject::default(), &result);
    result
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn verify_protocol_backend(
    id: Option<String>,
    name: Option<String>,
    config: ProtocolBackendConfig,
    app: crate::runtime::AppHandle,
    store: State<'_, GlobalSettingsStore>,
    backends: State<'_, ProtocolBackends>,
) -> Result<ProtocolBackend, String> {
    let result = verify_impl(&store, &backends, id.as_deref(), name.as_deref(), &config);
    let backend_id = match &result {
        Ok(backend) => Some(backend.id.as_str()),
        Err(_) => id.as_deref(),
    };
    let subject = LogSubject {
        backend_id,
        protocol: Some(config.protocol),
        transport: Some(config.transport),
    };
    log_outcome(&app, &logging::BUFFER, "verify", subject, &result);
    result
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn update_protocol_backend_settings(
    id: String,
    settings: ProtocolBackendSettings,
    app: crate::runtime::AppHandle,
    store: State<'_, GlobalSettingsStore>,
    backends: State<'_, ProtocolBackends>,
) -> Result<ProtocolBackend, String> {
    let result = update_settings_impl(&store, &backends, &id, &settings);
    let subject = LogSubject {
        backend_id: Some(&id),
        protocol: result.as_ref().ok().map(|b| b.protocol),
        transport: result.as_ref().ok().map(|b| b.transport),
    };
    log_outcome(&app, &logging::BUFFER, "update_settings", subject, &result);
    result
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn remove_protocol_backend(
    id: String,
    app: crate::runtime::AppHandle,
    store: State<'_, GlobalSettingsStore>,
    backends: State<'_, ProtocolBackends>,
) -> Result<Vec<ProtocolBackend>, String> {
    let result = remove_impl(&store, &backends, &id);
    let subject = LogSubject { backend_id: Some(&id), ..LogSubject::default() };
    log_outcome(&app, &logging::BUFFER, "remove", subject, &result);
    result
}
