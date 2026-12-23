//! The connection records and their operations (EXA-FR-BGPG to EXA-FR-DONE).

use serde::{Deserialize, Serialize};

use crate::agent_mcp::{self, EndpointHandle};
use crate::global_settings::GlobalSettingsStore;

pub const ERR_NO_PROJECT_OPEN: &str = "no_project_open";
pub const ERR_INVALID_NAME: &str = "invalid_name";
pub const ERR_DUPLICATE_NAME: &str = "duplicate_name";
pub const ERR_UNKNOWN_CONNECTION: &str = "unknown_connection";
pub const ERR_ENDPOINT_UNAVAILABLE: &str = "endpoint_unavailable";
pub const ERR_STORE_FAILED: &str = "store_failed";

/// EXA-FR-RNRX.
const MAX_NAME: usize = 40;
/// EXA-FR-RLPK: the least time between two writes of the last use.
const USED_EVERY_SECS: i64 = 60;

/// EXA-FR-BGPG: one connection, as the user-global store holds it. It holds the
/// SHA-256 of the token and never the token.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionRecord {
    pub id: String,
    pub name: String,
    pub project_id: String,
    pub token_sha256: String,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<String>,
}

/// GSS-FR-KIXN: the connections of every project, and the saved port.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedConnections {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<ConnectionRecord>,
}

impl SavedConnections {
    pub fn is_empty(&self) -> bool {
        *self == SavedConnections::default()
    }
}

/// EXA contract surface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalConnection {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
}

impl From<&ConnectionRecord> for ExternalConnection {
    fn from(record: &ConnectionRecord) -> Self {
        ExternalConnection {
            id: record.id.clone(),
            name: record.name.clone(),
            created_at: record.created_at.clone(),
            last_used_at: record.last_used_at.clone(),
        }
    }
}

/// EXA contract surface: whether a harness reaches the endpoint at the port of
/// its configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PortState {
    Ok,
    InUse,
    Unavailable,
}

/// EXA contract surface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalConnections {
    pub url: Option<String>,
    pub port_state: PortState,
    pub saved_port: Option<u16>,
    pub connections: Vec<ExternalConnection>,
}

/// EXA contract surface. The one payload that holds a token.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedConnection {
    pub connection: ExternalConnection,
    pub token: String,
    pub url: String,
}

/// The URL of the endpoint for a program on this machine.
fn url_of(port: u16) -> String {
    format!("http://127.0.0.1:{port}{}", agent_mcp::MCP_PATH)
}

/// EXA-FR-KSTQ, EXA-FR-HMHO: the connections of one project. `running` is the
/// port of the endpoint, where it runs.
pub fn list(
    store: &GlobalSettingsStore,
    project_id: &str,
    running: Option<u16>,
) -> Result<ExternalConnections, String> {
    let saved = store.load_external_connections().map_err(|_| ERR_STORE_FAILED.to_string())?;
    let port_state = match (saved.port, running) {
        (Some(saved), Some(running)) if saved != running => PortState::InUse,
        // Nothing starts the endpoint while no connection exists.
        (_, None) if !saved.connections.is_empty() => PortState::Unavailable,
        _ => PortState::Ok,
    };
    Ok(ExternalConnections {
        url: running.map(url_of),
        port_state,
        saved_port: saved.port,
        connections: saved
            .connections
            .iter()
            .filter(|c| c.project_id == project_id)
            .map(ExternalConnection::from)
            .collect(),
    })
}

/// EXA-FR-RNRX, EXA-FR-JAJM. `agents` are the nicknames of the project.
fn check_name(
    saved: &SavedConnections,
    project_id: &str,
    agents: &[String],
    name: &str,
) -> Result<(), &'static str> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if name.is_empty() || name.len() > MAX_NAME || !name.chars().all(allowed) {
        return Err(ERR_INVALID_NAME);
    }
    let taken = saved
        .connections
        .iter()
        .filter(|c| c.project_id == project_id)
        .map(|c| &c.name)
        .chain(agents)
        .any(|other| other.eq_ignore_ascii_case(name));
    if taken {
        return Err(ERR_DUPLICATE_NAME);
    }
    Ok(())
}

/// EXA-FR-LORZ, EXA-FR-DRNT: make a connection with a new token.
pub fn create(
    store: &GlobalSettingsStore,
    endpoint: &EndpointHandle,
    project_id: &str,
    agents: &[String],
    name: &str,
) -> Result<CreatedConnection, String> {
    let token = agent_mcp::new_token().map_err(|_| ERR_ENDPOINT_UNAVAILABLE.to_string())?;
    let record = ConnectionRecord {
        id: crate::notes::new_note_id(),
        name: name.to_string(),
        project_id: project_id.to_string(),
        token_sha256: hex(&agent_mcp::token_key(&token)),
        created_at: crate::notes::now_rfc3339(),
        last_used_at: None,
    };
    store
        .update_external_connections(|saved| {
            check_name(saved, project_id, agents, name).map_err(str::to_string)?;
            if saved.connections.is_empty() {
                saved.port = Some(endpoint.port());
            }
            saved.connections.push(record.clone());
            Ok::<_, String>(())
        })
        .map_err(|_| ERR_STORE_FAILED.to_string())??;
    Ok(CreatedConnection {
        connection: ExternalConnection::from(&record),
        token,
        url: url_of(endpoint.port()),
    })
}

/// EXA-FR-QSHG.
pub fn remove(store: &GlobalSettingsStore, project_id: &str, id: &str) -> Result<(), String> {
    store
        .update_external_connections(|saved| {
            let before = saved.connections.len();
            saved.connections.retain(|c| !(c.id == id && c.project_id == project_id));
            match saved.connections.len() < before {
                true => Ok(()),
                false => Err(ERR_UNKNOWN_CONNECTION.to_string()),
            }
        })
        .map_err(|_| ERR_STORE_FAILED.to_string())?
}

/// EXA-FR-DONE: keep the port that the endpoint uses now.
pub fn save_port(store: &GlobalSettingsStore, port: u16) -> Result<(), String> {
    store
        .update_external_connections(|saved| {
            saved.port = Some(port);
            Ok::<_, String>(())
        })
        .map_err(|_| ERR_STORE_FAILED.to_string())?
}

/// The connection that a token key names, over every project.
pub fn find(store: &GlobalSettingsStore, key: &[u8; 32]) -> Option<ConnectionRecord> {
    let key = hex(key);
    let saved = store.load_external_connections().ok()?;
    saved.connections.into_iter().find(|c| c.token_sha256 == key)
}

/// EXA-FR-RLPK: store the use of a connection at `now`, in seconds of the Unix
/// time, at most one time each minute. Answers whether it was stored.
pub fn note_used(store: &GlobalSettingsStore, record: &ConnectionRecord, now: i64) -> bool {
    // Both have the one form of `format_rfc3339_utc`, which sorts by time.
    let oldest = crate::notes::format_rfc3339_utc(now - USED_EVERY_SECS);
    if record.last_used_at.as_ref().is_some_and(|last| *last > oldest) {
        return false;
    }
    let now = crate::notes::format_rfc3339_utc(now);
    let stored = store.update_external_connections(|saved| {
        let found = saved.connections.iter_mut().find(|c| c.id == record.id).ok_or(())?;
        found.last_used_at = Some(now.clone());
        Ok::<_, ()>(())
    });
    matches!(stored, Ok(Ok(())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
