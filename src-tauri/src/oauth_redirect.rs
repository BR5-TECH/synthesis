//! The loopback redirect of an OAuth sign-in in the system browser. The sign-in
//! of an MCP server (MCS-FR-RBCD, MCS-FR-TGFR) and of AWS (AWP-FR-AQWX) use it.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// How long a sign-in waits for its redirect (MCS-FR-CMWV, AWP-FR-GDXT).
pub const SIGN_IN_LIMIT: Duration = Duration::from_secs(5 * 60);
/// How long the listener waits for one connection to send its request.
const READ_LIMIT: Duration = Duration::from_secs(5);
/// The largest redirect request the listener reads.
const MAX_REQUEST_BYTES: usize = 16 * 1024;

/// MCS-FR-RBCD: listen on `127.0.0.1` alone, at `port` or at a free port.
pub async fn bind_callback(port: Option<u16>) -> std::io::Result<TcpListener> {
    TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port.unwrap_or(0))).await
}

/// The redirect URI of a listener, on `path`.
pub fn redirect_uri_of(listener: &TcpListener, path: &str) -> std::io::Result<String> {
    Ok(format!("http://127.0.0.1:{}{path}", listener.local_addr()?.port()))
}

/// What one redirect carried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Redirect {
    /// A code and a state. `url` is the whole redirect URL.
    Code { url: String, state: String },
    /// MCS-FR-TGFR: an `error`, or no code. `state` is the state it carried.
    Error { state: Option<String> },
}

impl Redirect {
    fn state(&self) -> Option<&str> {
        match self {
            Redirect::Code { state, .. } => Some(state),
            Redirect::Error { state } => state.as_deref(),
        }
    }
}

/// Parse the request line of one HTTP request. `None` for a request that is
/// not a redirect to the path of `redirect_uri`.
pub fn parse_redirect(request: &str, redirect_uri: &str) -> Option<Redirect> {
    let line = request.lines().next()?;
    let mut parts = line.split_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let target = parts.next()?;
    let base = url::Url::parse(redirect_uri).ok()?;
    let url = base.join(target).ok()?;
    if url.path() != base.path() {
        return None;
    }
    let pairs: std::collections::HashMap<String, String> = url.query_pairs().into_owned().collect();
    let state = pairs.get("state").cloned();
    if pairs.contains_key("error") {
        return Some(Redirect::Error { state });
    }
    match (pairs.get("code"), state) {
        (Some(_), Some(state)) => Some(Redirect::Code { url: url.to_string(), state }),
        (_, state) => Some(Redirect::Error { state }),
    }
}

/// MCS-FR-TGFR: the page the browser shows after the redirect.
pub fn callback_page(succeeded: bool) -> String {
    let (title, text) = if succeeded {
        ("Signed in", "The sign-in is complete. Go back to Synthesis.")
    } else {
        ("Sign-in failed", "The sign-in did not complete. Go back to Synthesis and try again.")
    };
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title></head>\
         <body style=\"font-family:sans-serif;margin:3em\"><h1>{title}</h1><p>{text}</p></body></html>"
    );
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

async fn read_request(stream: &mut TcpStream) -> String {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 2048];
    while buffer.len() < MAX_REQUEST_BYTES {
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                buffer.extend_from_slice(&chunk[..n]);
                if buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
        }
    }
    String::from_utf8_lossy(&buffer).into_owned()
}

/// MCS-FR-TGFR, MCS-FR-GHOV: wait for the redirect that carries the sent
/// `state`. The listener serves each connection on a task of its own, so a
/// connection that sends nothing delays no other. A request to another path
/// gets 404; a redirect with no `state` or another `state` gets the failure
/// page, and the wait goes on.
pub async fn next_redirect(
    listener: TcpListener,
    redirect_uri: &str,
    expected_state: &str,
) -> (TcpStream, Redirect) {
    next_redirect_with(listener, redirect_uri, expected_state, READ_LIMIT).await
}

/// [`next_redirect`] with the time one connection may take to send its
/// request.
pub async fn next_redirect_with(
    listener: TcpListener,
    redirect_uri: &str,
    expected_state: &str,
    read_limit: Duration,
) -> (TcpStream, Redirect) {
    let (found, mut redirects) = tokio::sync::mpsc::channel::<(TcpStream, Redirect)>(8);
    let base = redirect_uri.to_string();
    // MCS-FR-CMWV: when the sign-in ends by any route, this future is dropped,
    // and the guard closes the listener with it.
    let _accept = AbortOnDrop(tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                // A failed accept is retried, after a short wait so it cannot spin.
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            };
            let (found, base) = (found.clone(), base.clone());
            tokio::spawn(async move {
                let Ok(request) = tokio::time::timeout(read_limit, read_request(&mut stream)).await
                else {
                    return;
                };
                match parse_redirect(&request, &base) {
                    Some(redirect) => {
                        let _ = found.send((stream, redirect)).await;
                    }
                    None => {
                        let _ = stream
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                    }
                }
            });
        }
    }));
    loop {
        // The accept task holds a sender for as long as this future lives.
        let Some((stream, redirect)) = redirects.recv().await else {
            std::future::pending::<()>().await;
            unreachable!();
        };
        if redirect.state() == Some(expected_state) {
            return (stream, redirect);
        }
        answer(stream, false).await;
    }
}

/// A task that ends when this value is dropped.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Show the page of the outcome in the browser.
pub async fn answer(mut stream: TcpStream, succeeded: bool) {
    let _ = stream.write_all(callback_page(succeeded).as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// The `state` an authorization URL carries.
pub fn state_of(auth_url: &str) -> Option<String> {
    url::Url::parse(auth_url)
        .ok()?
        .query_pairs()
        .find(|(key, _)| key == "state")
        .map(|(_, value)| value.into_owned())
}

#[cfg(test)]
mod tests;
