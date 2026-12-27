//! The handshake of the ACP server (APS-FR-DSDP to APS-FR-ZVJY).

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use super::super::access::{self, Running, Server, DOMAINS, MAX_MESSAGE, REQUEST_LIMIT};
use super::super::Desk;
use super::connection;
use crate::logging::{log_info, log_warn, Unpublished, BUFFER};

const SERVER: Server = Server { name: "ACP", scheme: "ws", path: "/acp", file: "acp-server.json" };

/// Why an upgrade is refused.
fn refused(request: &Request, token: &str) -> Option<StatusCode> {
    let status = access::refused(request.headers(), token)
        .or_else(|| (request.uri().path() != SERVER.path).then_some(404))?;
    StatusCode::from_u16(status).ok()
}

// The handshake callback type of tungstenite returns its large response by
// value.
#[allow(clippy::result_large_err)]
async fn take(stream: TcpStream, token: Arc<String>, desk: Arc<dyn Desk>) {
    let id = crate::notes::new_note_id();
    let named = id.clone();
    let check = move |request: &Request, mut response: Response| match refused(request, &token) {
        Some(status) => {
            let fields = crate::log_fields! { "status" => status.as_u16() };
            log_warn(&Unpublished, &BUFFER, DOMAINS, "acp upgrade refused", fields);
            let mut answer = ErrorResponse::new(None);
            *answer.status_mut() = status;
            Err(answer)
        }
        None => {
            if let Ok(value) = HeaderValue::from_str(&named) {
                response.headers_mut().insert("acp-connection-id", value);
            }
            Ok(response)
        }
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let accepted = tokio::time::timeout(
        REQUEST_LIMIT,
        tokio_tungstenite::accept_hdr_async_with_config(stream, check, Some(config)),
    );
    if let Ok(Ok(socket)) = accepted.await {
        let fields = crate::log_fields! { "connection" => &id };
        log_info(&Unpublished, &BUFFER, DOMAINS, "acp connection opened", fields);
        connection::serve(id, desk, socket).await;
    }
}

/// Bind `address` and serve `desk`. With `folder`, write the address file there.
pub fn start(
    address: SocketAddr,
    desk: Arc<dyn Desk>,
    folder: Option<&Path>,
) -> Result<Running, String> {
    access::start(&SERVER, address, folder, move |stream, token| take(stream, token, desk.clone()))
}
