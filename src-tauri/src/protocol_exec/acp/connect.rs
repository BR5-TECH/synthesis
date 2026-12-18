//! Open the transport of one ACP endpoint (EAP-FR-KGSE, EAP-FR-LMOC,
//! EAP-FR-ZHNE).

use std::time::Duration;

use super::container::{StdioContainerLauncher, StdioContainerSpec};
use super::http::HttpTransport;
use super::stdio::StdioTransport;
use super::websocket::WebSocketTransport;
use super::{BoxFuture, MessageTransport, TransportError};
use crate::agentic::SecretString;

/// Where an ACP agent is reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AcpEndpoint {
    WebSocket { url: String },
    Http { url: String },
    Stdio { spec: StdioContainerSpec },
}

impl AcpEndpoint {
    /// The transport id of `PAB-protocol-agent-backends.md`, for a log field.
    pub fn transport(&self) -> &'static str {
        match self {
            AcpEndpoint::WebSocket { .. } => "acp_websocket",
            AcpEndpoint::Http { .. } => "acp_http",
            AcpEndpoint::Stdio { .. } => "acp_stdio",
        }
    }
}

/// Opens a message channel to an endpoint. A seam, so a test binds
/// in-process agents.
pub trait AcpConnector: Send + Sync {
    /// Open the channel within `limit`. `bearer` goes with every request and
    /// with the handshake of a remote endpoint (PAB-FR-NYOG).
    fn open<'a>(
        &'a self,
        endpoint: &'a AcpEndpoint,
        bearer: Option<SecretString>,
        limit: Duration,
    ) -> BoxFuture<'a, Result<Box<dyn MessageTransport>, TransportError>>;
}

/// The production connector: the real transports, and the given container
/// launcher for stdio.
pub struct TransportConnector {
    pub launcher: Box<dyn StdioContainerLauncher>,
}

impl AcpConnector for TransportConnector {
    fn open<'a>(
        &'a self,
        endpoint: &'a AcpEndpoint,
        bearer: Option<SecretString>,
        limit: Duration,
    ) -> BoxFuture<'a, Result<Box<dyn MessageTransport>, TransportError>> {
        Box::pin(async move {
            let transport: Box<dyn MessageTransport> = match endpoint {
                AcpEndpoint::WebSocket { url } => {
                    Box::new(WebSocketTransport::connect(url, bearer.as_ref(), limit).await?)
                }
                AcpEndpoint::Http { url } => Box::new(HttpTransport::new(url, bearer, limit)?),
                AcpEndpoint::Stdio { spec } => {
                    let started = tokio::time::timeout(limit, self.launcher.start(spec.clone()))
                        .await
                        .map_err(|_| TransportError::TimedOut)??;
                    Box::new(StdioTransport::new(started))
                }
            };
            Ok(transport)
        })
    }
}
