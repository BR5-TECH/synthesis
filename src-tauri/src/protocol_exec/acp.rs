//! The ACP client connection layer (`../tools/EAP-execute-acp-agent.md`
//! EAP-FR-KGSE, EAP-FR-LMOC, EAP-FR-ZHNE, EAP-FR-CYPO).
//!
//! A JSON-RPC 2.0 message connection over one of three transports: the stdio
//! of a container, a WebSocket, and streamable HTTP. The verification of
//! `PAB-protocol-agent-backends.md` (PAB-FR-CNTI, PAB-FR-BIGE) sends one
//! `initialize` through it, and the ACP executor runs its turns through it.
//!
//! Every transport is behind [`MessageTransport`], and the container start is
//! behind [`container::StdioContainerLauncher`], so the tests run against
//! in-process servers and fakes, with no container runtime and no network.
//!
//! The schema types are written here by hand rather than taken from the
//! `agent-client-protocol` crate: the client sends and reads a small part of
//! the schema, and hand-written types keep the wire under this module's
//! control with no new dependency.

use std::future::Future;
use std::pin::Pin;

use serde_json::Value;

pub mod cleanup;
pub mod connect;
pub mod container;
pub mod exec;
pub mod exec_engine;
pub mod http;
pub mod initialize;
pub mod jsonrpc;
pub mod sandboxed;
pub mod sse;
pub mod stdio;
pub mod websocket;

#[cfg(test)]
mod tests;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The `clientInfo.name` this application sends (EAP-FR-UTRW).
pub const CLIENT_NAME: &str = "synthesis";
/// The `clientInfo.title` this application sends.
pub const CLIENT_TITLE: &str = "Synthesis";
/// The ACP protocol version this build speaks (EAP-FR-UTRW).
pub const PROTOCOL_VERSION: u64 = 1;

/// Why a transport could not carry a message. Each variant is a kind, and
/// none carries a URL, a header, or a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// No connection, or the connection broke (EAP-FR-ELSH `unreachable`).
    Unreachable,
    /// An HTTP 401 or 403, or a refused handshake (EAP-FR-ELSH `rejected`).
    Rejected,
    /// The TLS check refused the certificate (AAP-FR-HZTB).
    Tls(crate::tls::TlsFailure),
    /// The step did not end within its time limit.
    TimedOut,
    /// A message or an answer that does not follow the protocol
    /// (EAP-FR-ELSH `protocol_error`). The text is a fixed kind.
    Protocol(&'static str),
    /// The container could not start. The text is the runtime's own words, on
    /// one line, cut to 300 characters (PAB-FR-BIGE).
    ImageUnavailable(String),
    /// The other side closed the connection.
    Closed,
}

impl TransportError {
    /// A short, stable code for a log field or a typed error. The TLS
    /// variant gives the wire text of AAP-FR-HZTB, and the image variant its
    /// message after a colon.
    pub fn code(&self) -> String {
        match self {
            TransportError::Unreachable => "unreachable".into(),
            TransportError::Rejected => "rejected".into(),
            TransportError::Tls(failure) => failure.wire(),
            TransportError::TimedOut => "timed_out".into(),
            TransportError::Protocol(_) | TransportError::Closed => "protocol_error".into(),
            TransportError::ImageUnavailable(message) => format!("image_unavailable:{message}"),
        }
    }

    /// The kind alone, for a log field: never the runtime's message.
    pub fn kind(&self) -> &'static str {
        match self {
            TransportError::Unreachable => "unreachable",
            TransportError::Rejected => "rejected",
            TransportError::Tls(_) => "tls_untrusted",
            TransportError::TimedOut => "timed_out",
            TransportError::Protocol(_) => "protocol_error",
            TransportError::ImageUnavailable(_) => "image_unavailable",
            TransportError::Closed => "closed",
        }
    }
}

/// One JSON-RPC 2.0 message channel (EAP-FR-LMOC, EAP-FR-ZHNE, EAP-FR-KGSE).
///
/// [`MessageTransport::receive`] is cancel-safe: a receive that is dropped
/// before it ends loses no message, so a turn can wait for the agent and for
/// its own stop at the same time. A message is one JSON object. A transport never sends a JSON array
/// (EAP-FR-LMOC), so [`MessageTransport::send`] refuses one.
pub trait MessageTransport: Send {
    /// Send one message.
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), TransportError>>;
    /// The next message, or `None` where the other side ended the channel.
    fn receive(&mut self) -> BoxFuture<'_, Result<Option<Value>, TransportError>>;
    /// EAP-FR-CYPO: the session that later calls belong to. Only the HTTP
    /// transport uses it.
    fn bind_session(&mut self, _session_id: &str) {}
    /// EAP-FR-QJIB: the stderr lines of the agent. Only the stdio transport
    /// has them, and only the first call gets them.
    fn take_stderr(&mut self) -> Option<tokio::sync::mpsc::Receiver<String>> {
        None
    }
    /// EAP-FR-JHGK: runs a terminal command in the agent's own container. Only
    /// the stdio transport has one.
    fn command_runner(&self) -> Option<std::sync::Arc<dyn exec::ContainerExec>> {
        None
    }
    /// End the channel: a close frame, a `DELETE`, or the removal of the
    /// container (EAP-FR-ZEWQ). It never fails.
    fn close(&mut self) -> BoxFuture<'_, ()>;
}

/// EAP-FR-LMOC: a message that is not one JSON object is not sent.
pub(crate) fn require_object(message: &Value) -> Result<(), TransportError> {
    if message.is_object() {
        Ok(())
    } else {
        Err(TransportError::Protocol("not_an_object"))
    }
}

/// One line of text, cut to `limit` characters (PAB-FR-BIGE).
pub fn one_line(text: &str, limit: usize) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(limit).collect()
}
