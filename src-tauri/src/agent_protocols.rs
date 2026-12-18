//! Protocol agent backends — `specifications/core/PAB-protocol-agent-backends.md`.
//!
//! A protocol agent backend is a coding agent this application reaches through
//! an open agent protocol: A2A over JSON-RPC, or ACP over the stdio of a
//! container, a WebSocket, or streamable HTTP. This module owns the registry
//! of these backends in the user-global store (GSS-FR-QBNL), their bearer
//! secrets in the application secret vault (PAB-FR-NYOG), the verification
//! that commits a config (PAB-FR-AXLN), and the four commands of the settings
//! surface. It runs no turn: the two executors take the material of one turn
//! from [`resolve_protocol_backend_launch`] (PAB-FR-OGPT).
//!
//! The network and the container runtime are behind traits (`CardFetcher`,
//! `AcpConnector`), so every rule here is testable without either.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::ai_shared::SecretStore;
use crate::global_settings::GlobalSettingsStore;
use crate::protocol_exec::acp::connect::{AcpConnector, TransportConnector};

mod a2a;
mod acp_verify;
mod commands;
mod launch;
mod logs;
mod operations;
mod records;
mod rules;
mod vault;

pub use a2a::*;
pub use acp_verify::*;
pub use commands::*;
pub use launch::*;
pub use logs::*;
pub use operations::*;
pub use records::*;
pub use rules::*;
pub use vault::*;

#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------
// Typed errors (PAB-FR-RLOE). Each is a stable string the frontend matches on.
// ---------------------------------------------------------------------------

/// PAB-FR-DHXN.
pub const ERR_URL_EMPTY: &str = "url_empty";
/// PAB-FR-DHXN.
pub const ERR_URL_INVALID: &str = "url_invalid";
/// PAB-FR-VCUB.
pub const ERR_IMAGE_EMPTY: &str = "image_empty";
/// PAB-FR-VCUB.
pub const ERR_COMMAND_EMPTY: &str = "command_empty";
/// PAB-FR-SJLE / PAB-FR-WFPG / PAB-FR-QXIR.
pub const ERR_AUTH_UNSUPPORTED: &str = "auth_unsupported";
/// PAB-FR-TLAY.
pub const ERR_TOKEN_MALFORMED: &str = "token_malformed";
/// PAB-FR-TLAY / PAB-FR-OGPT.
pub const ERR_TOKEN_MISSING: &str = "token_missing";
/// PAB-FR-MZRA / PAB-FR-ECTM / PAB-FR-HBOP / PAB-FR-JVKC.
pub const ERR_WRONG_CONFIG_KIND: &str = "wrong_config_kind";
/// PAB-FR-GKMY.
pub const ERR_UNKNOWN_SKILL: &str = "unknown_skill";
/// PAB-FR-PEXH / PAB-FR-XUEH.
pub const ERR_NOT_AN_A2A_AGENT: &str = "not_an_a2a_agent";
/// PAB-FR-PEXH / PAB-FR-CNTI.
pub const ERR_PROTOCOL_VERSION_UNSUPPORTED: &str = "protocol_version_unsupported";
/// PAB-FR-BIGE. The error text is `image_unavailable:<runtime message>`.
pub const ERR_IMAGE_UNAVAILABLE: &str = "image_unavailable";
/// PAB-FR-RLOE.
pub const ERR_UNREACHABLE: &str = "unreachable";
/// PAB-FR-RLOE: an HTTP 401 or 403.
pub const ERR_REJECTED: &str = "rejected";
/// PAB-FR-RLOE.
pub const ERR_TIMED_OUT: &str = "timed_out";
/// PAB-FR-RLOE: the vault would not answer.
pub const ERR_KEYCHAIN_UNAVAILABLE: &str = "keychain_unavailable";
/// No backend carries the id.
pub const ERR_NOT_FOUND: &str = "not_found";
/// PAB-FR-KQWT.
pub const ERR_NAME_EMPTY: &str = "name_empty";
/// PAB-FR-KQWT.
pub const ERR_NAME_TAKEN: &str = "name_taken";
/// PAB-FR-OGPT: the backend is not `verified`.
pub const ERR_NOT_VERIFIED: &str = "not_verified";
/// An ACP agent answered `initialize` with something that is not an ACP
/// answer (`../tools/EAP-execute-acp-agent.md` EAP-FR-ELSH).
pub const ERR_PROTOCOL_ERROR: &str = "protocol_error";

/// Non-functional requirements: the verification limit of a remote transport.
pub const REMOTE_VERIFY_TIMEOUT: Duration = Duration::from_secs(15);
/// Non-functional requirements: the verification limit of an `acp_stdio`
/// container, an image pull included.
pub const STDIO_VERIFY_TIMEOUT: Duration = Duration::from_secs(120);

/// Gives the ACP connector of a verification. The production connector
/// depends on the isolation runtime the author chose, which is read at the
/// time of the verification.
pub type ConnectorSource = Box<dyn Fn(&GlobalSettingsStore) -> Box<dyn AcpConnector> + Send + Sync>;

/// The module's collaborators, as Tauri-managed state. The registry itself
/// lives in the user-global store (GSS-FR-QBNL).
pub struct ProtocolBackends {
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) fetcher: Box<dyn CardFetcher>,
    pub(crate) connectors: ConnectorSource,
    pub(crate) remote_timeout: Duration,
    pub(crate) stdio_timeout: Duration,
    /// Serialises the read-modify-write cycles over the registry, so two
    /// concurrent commands cannot drop each other's record.
    pub(crate) write_lock: Mutex<()>,
}

impl Default for ProtocolBackends {
    fn default() -> Self {
        Self::new(
            vault_secrets(),
            Box::new(HttpCardFetcher),
            Box::new(|store: &GlobalSettingsStore| -> Box<dyn AcpConnector> {
                Box::new(TransportConnector {
                    launcher: crate::protocol_exec::acp::container::production_launcher(store),
                })
            }),
        )
    }
}

impl ProtocolBackends {
    pub fn new(
        secrets: Arc<dyn SecretStore>,
        fetcher: Box<dyn CardFetcher>,
        connectors: ConnectorSource,
    ) -> Self {
        Self {
            secrets,
            fetcher,
            connectors,
            remote_timeout: REMOTE_VERIFY_TIMEOUT,
            stdio_timeout: STDIO_VERIFY_TIMEOUT,
            write_lock: Mutex::new(()),
        }
    }

    /// The same collaborators with other verification limits, for a test.
    pub fn with_timeouts(mut self, remote: Duration, stdio: Duration) -> Self {
        self.remote_timeout = remote;
        self.stdio_timeout = stdio;
        self
    }

    /// The store of the bearer secrets, for a reader that needs presence only.
    pub fn secrets(&self) -> Arc<dyn SecretStore> {
        Arc::clone(&self.secrets)
    }
}
