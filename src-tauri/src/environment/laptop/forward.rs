//! A loopback port of the laptop that leads to the same port of the host, for a
//! sign-in in the browser (RNC-FR-PORT).
//!
//! The service of an MCP server sends the browser back to `127.0.0.1` on the
//! port where the service listens. The browser is on the laptop, so the laptop
//! listens there and passes the bytes on.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use super::keep::Environment;
use super::Environments;
use crate::environment::protocol::Message;

/// A sign-in that the author does not end closes its port after this time.
const LIMIT: Duration = Duration::from_secs(10 * 60);
/// A browser can ask for more after the page came.
const AFTER_LAST: Duration = Duration::from_secs(15);
const LOWEST_PORT: u16 = 1024;

static NEXT: AtomicU64 = AtomicU64::new(1);
/// The environment and the number of a stream. A host reaches its own alone.
type Streams = HashMap<(String, u64), mpsc::UnboundedSender<Vec<u8>>>;
static OPEN: Mutex<Option<Streams>> = Mutex::new(None);

fn with_open<T>(act: impl FnOnce(&mut Streams) -> T) -> T {
    let mut open = OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    act(open.get_or_insert_with(Default::default))
}

pub fn data(environment: &str, stream: u64, body: Vec<u8>) {
    with_open(|open| {
        if let Some(open) = open.get(&(environment.to_string(), stream)) {
            let _ = open.send(body);
        }
    });
}

pub fn closed(environment: &str, stream: u64) {
    with_open(|open| open.remove(&(environment.to_string(), stream)));
}

/// The loopback port that a sign-in address sends the browser back to.
fn return_port(url: &str) -> Option<u16> {
    let url = url::Url::parse(url).ok()?;
    let (_, back) = url.query_pairs().find(|(name, _)| name == "redirect_uri")?;
    let back = url::Url::parse(&back).ok()?;
    let loopback = matches!(back.host_str(), Some("127.0.0.1" | "localhost"));
    back.port().filter(|port| loopback && back.scheme() == "http" && *port >= LOWEST_PORT)
}

/// Listen for the end of a sign-in, where the address is one of a sign-in.
pub fn for_sign_in(all: &Arc<Environments>, environment: &Arc<Environment>, url: &str) {
    let Some(port) = return_port(url) else { return };
    // RNC-FR-TRST: the author starts a sign-in, and each one opens one port.
    if !environment.take_sign_in() {
        all.log("a sign-in that nobody started got no port", &environment.id, None, "refused");
        return;
    }
    // The port is open before the browser gets the address.
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .and_then(|listener| listener.set_nonblocking(true).map(|()| listener));
    let Ok(listener) = listener else {
        all.log("a sign-in port of a host is in use here", &environment.id, None, "port_in_use");
        return;
    };
    let environment = environment.clone();
    tauri::async_runtime::spawn(async move {
        let Ok(listener) = TcpListener::from_std(listener) else { return };
        let end = tokio::time::Instant::now() + LIMIT;
        let mut until = end;
        let mut open = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                accepted = listener.accept() => {
                    let Ok((socket, _)) = accepted else { break };
                    until = end;
                    open.spawn(pass(environment.clone(), socket, port));
                }
                Some(_) = open.join_next() => {
                    if open.is_empty() {
                        until = end.min(tokio::time::Instant::now() + AFTER_LAST);
                    }
                }
                () = tokio::time::sleep_until(until) => break,
            }
        }
    });
}

async fn pass(environment: Arc<Environment>, mut socket: TcpStream, port: u16) {
    let stream = NEXT.fetch_add(1, Ordering::Relaxed);
    let (sender, mut waiting) = mpsc::unbounded_channel::<Vec<u8>>();
    with_open(|open| open.insert((environment.id.clone(), stream), sender));
    let link = &environment.link;
    link.send(Message::PortOpen { stream, port }, Vec::new());
    let mut bytes = vec![0u8; 16 * 1024];
    loop {
        tokio::select! {
            read = socket.read(&mut bytes) => match read {
                Ok(count) if count > 0 => {
                    if !link.send(Message::PortData { stream }, bytes[..count].to_vec()) {
                        break;
                    }
                }
                _ => break,
            },
            data = waiting.recv() => match data {
                Some(data) if socket.write_all(&data).await.is_ok() => {}
                _ => break,
            },
        }
    }
    link.send(Message::PortClose { stream }, Vec::new());
    closed(&environment.id, stream);
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-PORT, RNC-FR-TRST: only a sign-in that comes back to a loopback
    // port opens one, and no low port.
    #[test]
    fn only_a_sign_in_opens_a_port() {
        let sign_in = |back: &str| {
            let mut url = url::Url::parse("https://id.example.com/authorize?state=s").unwrap();
            url.query_pairs_mut().append_pair("redirect_uri", back);
            return_port(url.as_str())
        };
        assert_eq!(sign_in("http://127.0.0.1:49152/callback"), Some(49152));
        assert_eq!(sign_in("http://localhost:3118/callback"), Some(3118));
        for back in ["http://192.0.2.7:49152/x", "https://example.com/x", "http://127.0.0.1:80/x"] {
            assert_eq!(sign_in(back), None, "{back}");
        }
        assert_eq!(return_port("https://example.com/docs"), None);
    }
}
