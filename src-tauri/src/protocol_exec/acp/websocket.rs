//! The `acp_websocket` transport (EAP-FR-LMOC).
//!
//! One JSON-RPC message per text frame. A binary frame is ignored. A `bearer`
//! backend sends its secret as the `Authorization` header of the handshake
//! (PAB-FR-NYOG).

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream};

use super::{require_object, BoxFuture, MessageTransport, TransportError};
use crate::agentic::SecretString;

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

/// One open WebSocket connection to an ACP agent.
pub struct WebSocketTransport {
    socket: Socket,
}

/// PAB-FR-RLOE / EAP-FR-ELSH: the typed error of a failed handshake.
fn handshake_failure(error: &WsError, tls: Option<crate::tls::TlsFailure>) -> TransportError {
    if let Some(failure) = tls {
        return TransportError::Tls(failure);
    }
    match error {
        WsError::Http(response) if matches!(response.status().as_u16(), 401 | 403) => {
            TransportError::Rejected
        }
        WsError::Http(_) => TransportError::Rejected,
        WsError::Tls(_) => match crate::tls::classify_error(error) {
            Some(cause) => TransportError::Tls(crate::tls::TlsFailure::new("", cause)),
            None => TransportError::Unreachable,
        },
        WsError::Url(_) => TransportError::Protocol("invalid_url"),
        _ => TransportError::Unreachable,
    }
}

impl WebSocketTransport {
    /// EAP-FR-LMOC: open the WebSocket within `limit`.
    pub async fn connect(
        url: &str,
        bearer: Option<&SecretString>,
        limit: Duration,
    ) -> Result<Self, TransportError> {
        let mut request =
            url.into_client_request().map_err(|_| TransportError::Protocol("invalid_url"))?;
        if let Some(secret) = bearer {
            let mut value = HeaderValue::from_str(&format!("Bearer {}", secret.expose()))
                .map_err(|_| TransportError::Protocol("invalid_secret"))?;
            value.set_sensitive(true);
            request.headers_mut().insert("Authorization", value);
        }
        let (config, record) = crate::tls::websocket_client_config_recorded()
            .map_err(|_| TransportError::Unreachable)?;
        let open = tokio_tungstenite::connect_async_tls_with_config(
            request,
            None,
            false,
            Some(Connector::Rustls(config)),
        );
        match tokio::time::timeout(limit, open).await {
            Ok(Ok((socket, _))) => Ok(WebSocketTransport { socket }),
            Ok(Err(error)) => Err(handshake_failure(&error, record.take())),
            Err(_) => Err(TransportError::TimedOut),
        }
    }
}

impl MessageTransport for WebSocketTransport {
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            require_object(message)?;
            self.socket
                .send(Message::text(message.to_string()))
                .await
                .map_err(|_| TransportError::Unreachable)
        })
    }

    fn receive(&mut self) -> BoxFuture<'_, Result<Option<Value>, TransportError>> {
        Box::pin(async move {
            loop {
                match self.socket.next().await {
                    None | Some(Ok(Message::Close(_))) => return Ok(None),
                    Some(Err(WsError::ConnectionClosed | WsError::AlreadyClosed)) => {
                        return Ok(None)
                    }
                    Some(Err(_)) => return Err(TransportError::Unreachable),
                    Some(Ok(Message::Text(text))) => {
                        let value: Value = serde_json::from_str(text.as_str())
                            .map_err(|_| TransportError::Protocol("unparsable_message"))?;
                        return Ok(Some(value));
                    }
                    // EAP-FR-LMOC: a binary frame is ignored. A ping is
                    // answered by the library itself.
                    Some(Ok(_)) => continue,
                }
            }
        })
    }

    fn close(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let _ = tokio::time::timeout(Duration::from_secs(5), self.socket.close(None)).await;
        })
    }
}
