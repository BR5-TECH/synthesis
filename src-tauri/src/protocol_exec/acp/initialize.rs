//! The ACP `initialize` exchange (EAP-FR-UTRW, PAB-FR-CNTI, PAB-FR-SDWL).

use std::time::Duration;

use serde_json::{json, Value};

use super::jsonrpc::{JsonRpcConnection, RpcError};
use super::{TransportError, CLIENT_NAME, CLIENT_TITLE, PROTOCOL_VERSION};

/// One sign-in method the agent names. Shown, never called (EAP-FR-AUNE).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentAuthMethod {
    pub id: String,
    pub name: String,
}

/// What the agent said about itself in its `initialize` answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentInitialize {
    pub protocol_version: u64,
    pub name: String,
    pub title: Option<String>,
    pub version: Option<String>,
    pub load_session: bool,
    pub resume_session: bool,
    pub close_session: bool,
    pub auth_methods: Vec<AgentAuthMethod>,
}

/// Why `initialize` gave no usable answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InitializeError {
    Transport(TransportError),
    /// The agent speaks another protocol version (EAP-FR-UTRW).
    VersionUnsupported(u64),
}

/// The `initialize` parameters: protocol version 1, this application as the
/// client, and the client capabilities of the caller (EAP-FR-UTRW,
/// EAP-FR-DOAB). A verification declares none.
pub fn initialize_params(client_capabilities: Value) -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "clientCapabilities": client_capabilities,
        "clientInfo": {
            "name": CLIENT_NAME,
            "title": CLIENT_TITLE,
            "version": env!("CARGO_PKG_VERSION"),
        },
    })
}

/// A capability flag: a `true` boolean or an object (ACP marks a supported
/// session capability with an empty object).
fn declared(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Object(_)) => true,
        _ => false,
    }
}

fn text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}

/// Read an `initialize` result.
pub fn read_initialize(result: &Value) -> Result<AgentInitialize, InitializeError> {
    let version = result
        .get("protocolVersion")
        .and_then(Value::as_u64)
        .ok_or(InitializeError::Transport(TransportError::Protocol("no_protocol_version")))?;
    if version != PROTOCOL_VERSION {
        return Err(InitializeError::VersionUnsupported(version));
    }
    let info = result.get("agentInfo");
    let capabilities = result.get("agentCapabilities");
    let sessions = capabilities.and_then(|c| c.get("sessionCapabilities"));
    let auth_methods = result
        .get("authMethods")
        .and_then(Value::as_array)
        .map(|methods| {
            methods
                .iter()
                .filter_map(|m| {
                    let id = text(m.get("id"))?;
                    let name = text(m.get("name")).unwrap_or_else(|| id.clone());
                    Some(AgentAuthMethod { id, name })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(AgentInitialize {
        protocol_version: version,
        name: text(info.and_then(|i| i.get("name"))).unwrap_or_default(),
        title: text(info.and_then(|i| i.get("title"))),
        version: text(info.and_then(|i| i.get("version"))),
        load_session: declared(capabilities.and_then(|c| c.get("loadSession"))),
        resume_session: declared(sessions.and_then(|s| s.get("resume"))),
        close_session: declared(sessions.and_then(|s| s.get("close"))),
        auth_methods,
    })
}

/// EAP-FR-UTRW: send `initialize` and read the answer within `limit`.
pub async fn initialize(
    connection: &mut JsonRpcConnection,
    client_capabilities: Value,
    limit: Duration,
) -> Result<AgentInitialize, InitializeError> {
    let result = connection
        .request("initialize", initialize_params(client_capabilities), limit)
        .await
        .map_err(|error| match error {
            RpcError::Transport(error) => InitializeError::Transport(error),
            RpcError::Remote { .. } => {
                InitializeError::Transport(TransportError::Protocol("initialize_refused"))
            }
        })?;
    read_initialize(&result)
}
