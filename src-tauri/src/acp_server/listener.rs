//! The listener and the handshake (APS-FR-DSDP to APS-FR-ZVJY).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use super::{connection, Desk};
use crate::logging::{log_error, log_info, log_warn, Domain, Unpublished, BUFFER};

const PATH: &str = "/acp";
/// APS-FR-ALWO: the file with the URL and the token.
const FILE: &str = "acp-server.json";
/// APS-FR-ZVJY.
const MAX_CONNECTIONS: usize = 8;
const MAX_MESSAGE: usize = 16 * 1024 * 1024;
const DOMAINS: &[Domain] = &[Domain::Ai, Domain::Backend];

/// The file goes with the server.
struct AddressFile(PathBuf);

impl Drop for AddressFile {
    fn drop(&mut self) {
        let _ = crate::fs::remove_private_file(&self.0);
    }
}

/// A server that listens. It ends when this value goes.
pub struct Running {
    pub address: SocketAddr,
    pub token: String,
    task: tauri::async_runtime::JoinHandle<()>,
    _file: Option<AddressFile>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (x, y)| all | (x ^ y)) == 0
}

/// Why an upgrade is refused.
fn refused(request: &Request, token: &str) -> Option<StatusCode> {
    // APS-FR-SHMP: a browser always sends `Origin`, and no other client needs to.
    if request.headers().contains_key("origin") {
        return Some(StatusCode::FORBIDDEN);
    }
    let sent = request.headers().get("authorization").map(HeaderValue::as_bytes);
    if !sent.is_some_and(|sent| same(sent, format!("Bearer {token}").as_bytes())) {
        return Some(StatusCode::UNAUTHORIZED);
    }
    (request.uri().path() != PATH).then_some(StatusCode::NOT_FOUND)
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
    let accepted =
        tokio_tungstenite::accept_hdr_async_with_config(stream, check, Some(config)).await;
    if let Ok(socket) = accepted {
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
    let failed = |reason: String| {
        let fields = crate::log_fields! { "error" => &reason };
        log_error(&Unpublished, &BUFFER, DOMAINS, "acp server could not start", fields);
        format!("The ACP server could not start: {reason}")
    };
    let token = crate::agent_mcp::new_token().map_err(|e| failed(e.cause))?;
    let listener = tauri::async_runtime::block_on(TcpListener::bind(address))
        .map_err(|e| failed(e.to_string()))?;
    let address = listener.local_addr().map_err(|e| failed(e.to_string()))?;
    let file = match folder {
        Some(folder) => {
            let path = folder.join(FILE);
            let text = serde_json::json!({
                "url": format!("ws://{address}{PATH}"),
                "token": &token,
                "pid": std::process::id(),
            });
            crate::fs::write_private_file(&path, text.to_string().as_bytes())
                .map_err(|e| failed(e.to_string()))?;
            Some(AddressFile(path))
        }
        None => None,
    };
    let shared = Arc::new(token.clone());
    let task = tauri::async_runtime::spawn(async move {
        let open = Arc::new(AtomicUsize::new(0));
        loop {
            let Ok((stream, _)) = listener.accept().await else { continue };
            if open.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                continue;
            }
            open.fetch_add(1, Ordering::SeqCst);
            let (open, token, desk) = (open.clone(), shared.clone(), desk.clone());
            tauri::async_runtime::spawn(async move {
                take(stream, token, desk).await;
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    let fields = crate::log_fields! { "address" => address.to_string() };
    log_info(&Unpublished, &BUFFER, DOMAINS, "acp server started", fields);
    Ok(Running { address, token, task, _file: file })
}
