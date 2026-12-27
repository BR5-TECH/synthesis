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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_servers::fake_desk::FakeDesk;
    use crate::agent_servers::{acp, agui};

    // APS-FR-QFCM, APS-FR-SHMP, AGS-FR-EASV.
    #[test]
    fn a_request_needs_the_whole_token_and_no_origin() {
        let origin = Some("http://a.example");
        for (name, authorization, origin, expected) in [
            ("no token", None, None, Some(401)),
            ("a short token", Some("Bearer x"), None, Some(401)),
            ("a wrong token of the same length", Some("Bearer abcX"), None, Some(401)),
            ("no scheme", Some("abcd"), None, Some(401)),
            ("the token", Some("Bearer abcd"), None, None),
            ("a browser", Some("Bearer abcd"), origin, Some(403)),
        ] {
            let mut headers = http::HeaderMap::new();
            let mut add = |name, value: Option<&'static str>| {
                value.map(|v| headers.insert(name, http::HeaderValue::from_static(v)));
            };
            add(http::header::AUTHORIZATION, authorization);
            add(http::header::ORIGIN, origin);
            assert_eq!(refused(&headers, "abcd"), expected, "{name}");
        }
    }

    // APS-FR-ALWO, AGS-FR-NLTB, AGS-FR-VSWM, AGS-FR-EASV: two servers run together, each
    // with a token and a file of its own. A file is for the user alone, and it goes with
    // its server or at the exit of the application.
    #[test]
    fn each_server_has_its_own_token_and_address_file() {
        let folder = tempfile::tempdir().unwrap();
        let address = "127.0.0.1:0".parse().unwrap();
        let acp = acp::start(address, FakeDesk::new(), Some(folder.path())).unwrap();
        let agui = agui::start(address, FakeDesk::new(), Some(folder.path())).unwrap();
        assert_ne!(acp.token, agui.token);
        let files = ["acp-server.json", "agui-server.json"].map(|name| folder.path().join(name));
        let urls = [format!("ws://{}/acp", acp.address), format!("http://{}/agui", agui.address)];
        for ((path, url), token) in files.iter().zip(urls).zip([&acp.token, &agui.token]) {
            let text = std::fs::read_to_string(path).unwrap();
            let written: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!((&written["url"], &written["token"]), (&url.into(), &token.clone().into()));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
            }
        }
        agui.remove_file();
        assert!(files[0].exists() && !files[1].exists());
        drop(acp);
        assert!(!files[0].exists());
    }
}
