//! The operations behind the four commands (PAB-FR-AXLN, PAB-FR-KXGH,
//! PAB-FR-LPSA, PAB-FR-HRAT). Each takes its collaborators as arguments, so a
//! test drives it without a Tauri runtime.

use super::*;
use crate::agentic::SecretString;
use crate::global_settings::now_iso8601;

/// PAB-FR-HRAT: every backend, ordered by name. No network request and no
/// container; one vault access for every bearer secret.
pub fn list_impl(
    store: &GlobalSettingsStore,
    backends: &ProtocolBackends,
) -> Result<Vec<ProtocolBackend>, String> {
    let records = store.load_protocol_registry()?;
    let presence = bearer_presence(&*backends.secrets, &records);
    Ok(backends_from(&records, &presence))
}

/// PAB-FR-TLAY: the bearer secret a verification sends, settled before any
/// request and before any vault write. `None` for a `none` config.
fn settle_secret(
    backends: &ProtocolBackends,
    connection: &CheckedConnection,
    config: &ProtocolBackendConfig,
    existing: Option<&ProtocolBackendRecord>,
) -> Result<Option<SecretString>, String> {
    if !connection.bearer {
        return Ok(None);
    }
    if let Some(raw) = config.auth.secret.as_deref() {
        return check_secret(raw).map(|secret| Some(SecretString::new(secret)));
    }
    // A `bearer` config without a secret keeps the stored one.
    let Some(record) = existing else {
        return Err(ERR_TOKEN_MISSING.into());
    };
    match backends.secrets.get(&record.id) {
        Ok(Some(secret)) => Ok(Some(SecretString::new(secret))),
        Ok(None) => Err(ERR_TOKEN_MISSING.into()),
        Err(_) => Err(ERR_KEYCHAIN_UNAVAILABLE.into()),
    }
}

/// What a successful verification learned.
enum Verified {
    Card(VerifiedCard),
    Agent(AcpAgentSummary),
}

/// PAB-FR-PEXH / PAB-FR-CNTI / PAB-FR-BIGE: ask the backend what it is.
fn verify_connection(
    store: &GlobalSettingsStore,
    backends: &ProtocolBackends,
    connection: &CheckedConnection,
    bearer: Option<&SecretString>,
) -> Result<Verified, String> {
    match connection.protocol {
        Protocol::A2a => verify_a2a(
            &*backends.fetcher,
            connection.url.as_deref().unwrap_or_default(),
            bearer.map(SecretString::expose),
            backends.remote_timeout,
        )
        .map(Verified::Card),
        Protocol::Acp => {
            let limit = if connection.transport.is_remote() {
                backends.remote_timeout
            } else {
                backends.stdio_timeout
            };
            let connector = (backends.connectors)(store);
            let bearer = bearer.map(|s| SecretString::new(s.expose().to_string()));
            verify_acp(&*connector, &endpoint_of(connection), bearer, limit).map(Verified::Agent)
        }
    }
}

/// PAB-FR-AXLN: verify a config and commit it in one step. A null `id`
/// creates a backend named `name`. Any failure stores nothing.
pub fn verify_impl(
    store: &GlobalSettingsStore,
    backends: &ProtocolBackends,
    id: Option<&str>,
    name: Option<&str>,
    config: &ProtocolBackendConfig,
) -> Result<ProtocolBackend, String> {
    let _guard = backends.write_lock.lock().map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?;
    let mut records = store.load_protocol_registry()?;
    let existing = match id {
        Some(id) => Some(records.iter().find(|r| r.id == id).cloned().ok_or(ERR_NOT_FOUND)?),
        None => None,
    };
    let new_name = match &existing {
        Some(_) => None,
        None => Some(check_name(&records, name.unwrap_or_default(), None)?),
    };
    let connection = check_connection(config)?;
    // A backend keeps its protocol: its stage bindings and its code exchange
    // belong to that protocol (PAB-FR-GKMY, PAB-FR-HBOP).
    if existing.as_ref().is_some_and(|r| r.protocol != connection.protocol) {
        return Err(ERR_WRONG_CONFIG_KIND.into());
    }
    let bearer = settle_secret(backends, &connection, config, existing.as_ref())?;
    let verified = verify_connection(store, backends, &connection, bearer.as_ref())?;

    let mut record = existing.clone().unwrap_or_else(|| ProtocolBackendRecord {
        id: new_backend_id(),
        name: new_name.clone().unwrap_or_default(),
        code_exchange: match connection.protocol {
            Protocol::A2a => CodeExchange::GitBranch,
            Protocol::Acp => CodeExchange::ServedWorkspace,
        },
        ..ProtocolBackendRecord::default()
    });
    record.protocol = connection.protocol;
    record.transport = connection.transport;
    record.url = connection.url.clone();
    record.image = connection.image.clone();
    record.command = connection.command.clone();
    record.env_vars = connection.env_vars.clone();
    record.auth = StoredAuth::of_kind(if connection.bearer { AUTH_BEARER } else { AUTH_NONE });
    // PAB-FR-MYFC: the last four characters of a secret of eight or more.
    record.masked_hint = bearer
        .as_ref()
        .map(SecretString::expose)
        .filter(|s| s.chars().count() >= 8)
        .map(crate::ai_shared::mask_hint);
    record.verified_at = Some(now_iso8601());
    match verified {
        Verified::Card(card) => {
            record.warnings = card.warnings;
            record.card = Some(card.summary);
            record.agent = None;
            // PAB-FR-HBOP: an `a2a` backend exchanges code through a branch.
            record.code_exchange = CodeExchange::GitBranch;
            record.workspace_image = None;
        }
        Verified::Agent(agent) => {
            record.warnings = Vec::new();
            record.agent = Some(agent);
            record.card = None;
            // PAB-FR-JVKC: a stdio backend runs commands in its own image.
            if connection.transport == Transport::AcpStdio {
                record.workspace_image = None;
            }
        }
    }

    // PAB-FR-INUJ: the secret reaches the vault only now, in one write.
    match &bearer {
        Some(secret) => backends
            .secrets
            .set(&record.id, secret.expose())
            .map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?,
        None if existing.as_ref().is_some_and(|r| r.auth.is_bearer()) => {
            backends.secrets.delete(&record.id).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?
        }
        None => {}
    }
    match records.iter_mut().find(|r| r.id == record.id) {
        Some(slot) => *slot = record.clone(),
        None => records.push(record.clone()),
    }
    store.save_protocol_registry(records)?;
    Ok(backend_from(&record, bearer.is_some()))
}

/// PAB-FR-KXGH: change the settings of a backend without a verification. A
/// refused value stores nothing.
pub fn update_settings_impl(
    store: &GlobalSettingsStore,
    backends: &ProtocolBackends,
    id: &str,
    settings: &ProtocolBackendSettings,
) -> Result<ProtocolBackend, String> {
    let _guard = backends.write_lock.lock().map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?;
    let mut records = store.load_protocol_registry()?;
    let index = records.iter().position(|r| r.id == id).ok_or(ERR_NOT_FOUND)?;
    let mut record = records[index].clone();
    if let Some(name) = settings.name.as_deref() {
        record.name = check_name(&records, name, Some(id))?;
    }
    if let Some(stages) = &settings.stages {
        record.stages = check_stages(&record, stages)?;
    }
    if let Some(policy) = settings.permission_policy {
        record.permission_policy = policy;
    }
    if let Some(exchange) = settings.code_exchange {
        // PAB-FR-HBOP.
        if record.protocol == Protocol::A2a && exchange != CodeExchange::GitBranch {
            return Err(ERR_WRONG_CONFIG_KIND.into());
        }
        record.code_exchange = exchange;
    }
    if let Some(image) = settings.workspace_image.as_deref() {
        let image = image.trim();
        if image.is_empty() {
            record.workspace_image = None;
        } else if record.protocol == Protocol::A2a || record.transport == Transport::AcpStdio {
            // PAB-FR-JVKC: only a remote `acp` backend holds one.
            return Err(ERR_WRONG_CONFIG_KIND.into());
        } else {
            record.workspace_image = Some(image.to_string());
        }
    }
    records[index] = record.clone();
    store.save_protocol_registry(records.clone())?;
    let presence = bearer_presence(&*backends.secrets, std::slice::from_ref(&record));
    Ok(backend_from(&record, presence.has(&record.id)))
}

/// PAB-FR-LPSA: delete the backend and its vault path. Idempotent. A vault
/// that cannot answer keeps the record, so no secret is left without one.
pub fn remove_impl(
    store: &GlobalSettingsStore,
    backends: &ProtocolBackends,
    id: &str,
) -> Result<Vec<ProtocolBackend>, String> {
    {
        let _guard =
            backends.write_lock.lock().map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?;
        let mut records = store.load_protocol_registry()?;
        if let Some(index) = records.iter().position(|r| r.id == id) {
            backends.secrets.delete(id).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?;
            records.remove(index);
            store.save_protocol_registry(records)?;
        }
    }
    list_impl(store, backends)
}

/// AIC-FR-TYCZ: the outbound records, for the stage overrides of
/// `crate::agentic`. A vault that cannot answer reads as no secret.
pub fn load_backends(
    store: &GlobalSettingsStore,
    secrets: &dyn SecretStore,
) -> Result<Vec<ProtocolBackend>, String> {
    let records = store.load_protocol_registry()?;
    let presence = bearer_presence(secrets, &records);
    Ok(backends_from(&records, &presence))
}
