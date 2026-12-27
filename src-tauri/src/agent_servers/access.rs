//! What the servers share at their door: the token, the checks of a request, the
//! number of connections, and the address file (APS-FR-QFCM to APS-FR-ALWO,
//! AGS-FR-EASV, AGS-FR-NLTB, AGS-FR-JVPO).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};

use crate::logging::{log_error, log_info, Domain, Unpublished, BUFFER};

/// APS-FR-ZVJY, AGS-FR-JVPO.
const MAX_CONNECTIONS: usize = 8;
/// A client that sends no request does not hold a place.
pub(super) const REQUEST_LIMIT: Duration = Duration::from_secs(10);
/// APS-FR-ZVJY, AGS-FR-VRZA.
pub(super) const MAX_MESSAGE: usize = 16 * 1024 * 1024;
const ACCEPT_PAUSE: Duration = Duration::from_millis(200);
pub(super) const DOMAINS: &[Domain] = &[Domain::Ai, Domain::Backend];

/// What one server is.
pub(super) struct Server {
    /// For the log and for the sentence of a failed start.
    pub name: &'static str,
    pub scheme: &'static str,
    pub path: &'static str,
    /// APS-FR-ALWO, AGS-FR-NLTB: the file with the URL and the token.
    pub file: &'static str,
}

/// One of the connections. It is free again however the connection ends.
pub(super) struct Place(Arc<AtomicUsize>);

impl Place {
    fn take(open: &Arc<AtomicUsize>) -> Place {
        open.fetch_add(1, Ordering::SeqCst);
        Place(open.clone())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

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
    file: Option<AddressFile>,
}

impl Running {
    /// Remove the address file. An exit of the application drops no managed
    /// state, so it calls this.
    pub fn remove_file(&self) {
        if let Some(file) = &self.file {
            let _ = crate::fs::remove_private_file(&file.0);
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (x, y)| all | (x ^ y)) == 0
}

/// The status that refuses a request with these headers, or `None`.
pub(super) fn refused(headers: &http::HeaderMap, token: &str) -> Option<u16> {
    // A browser always sends `Origin`, and no other client needs to.
    if headers.contains_key(http::header::ORIGIN) {
        return Some(403);
    }
    let sent = headers.get(http::header::AUTHORIZATION).map(http::HeaderValue::as_bytes);
    let expected = format!("Bearer {token}");
    (!sent.is_some_and(|sent| same(sent, expected.as_bytes()))).then_some(401)
}

/// Bind `address` and give each connection to `serve`, with the token and its
/// place. With `folder`, write the address file there.
pub(super) fn start<F>(
    server: &Server,
    address: SocketAddr,
    folder: Option<&Path>,
    serve: impl Fn(TcpStream, Arc<String>) -> F + Send + 'static,
) -> Result<Running, String>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let name = server.name;
    let failed = |reason: String| {
        let fields = crate::log_fields! { "server" => name, "error" => &reason };
        log_error(&Unpublished, &BUFFER, DOMAINS, "agent server could not start", fields);
        format!("The {name} server could not start: {reason}")
    };
    let token = crate::agent_mcp::new_token().map_err(|e| failed(e.cause))?;
    let listener = tauri::async_runtime::block_on(TcpListener::bind(address))
        .map_err(|e| failed(e.to_string()))?;
    let address = listener.local_addr().map_err(|e| failed(e.to_string()))?;
    let file = match folder {
        Some(folder) => {
            let path = folder.join(server.file);
            let text = serde_json::json!({
                "url": format!("{}://{address}{}", server.scheme, server.path),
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
            let Ok((stream, _)) = listener.accept().await else {
                // Such as no free file descriptor: the next try needs time.
                tokio::time::sleep(ACCEPT_PAUSE).await;
                continue;
            };
            if open.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                continue;
            }
            let place = Place::take(&open);
            let served = serve(stream, shared.clone());
            tauri::async_runtime::spawn(async move {
                let _place = place;
                served.await;
            });
        }
    });
    let fields = crate::log_fields! { "server" => name, "address" => address.to_string() };
    log_info(&Unpublished, &BUFFER, DOMAINS, "agent server started", fields);
    Ok(Running { address, token, task, file })
}
