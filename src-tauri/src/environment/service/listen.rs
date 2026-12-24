//! Where the service listens: the socket of its user, and an address of the
//! network where the author turned it on (RNC-FR-SSHX, RNC-FR-DOFF).

use std::sync::Arc;
use std::time::Duration;

use tokio::net::{TcpListener, UnixListener};
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

use super::hub::Hub;
use super::record::Direct;
use super::session::{serve, Peer};
use crate::environment::tls;

/// The connections that did not say who they are yet. A laptop has one.
const MOST_UNKNOWN: usize = 32;
const HANDSHAKE_LIMIT: Duration = Duration::from_secs(10);

/// The socket of the user. Its folder is private, so no other user reaches it.
pub fn bind(hub: &Hub) -> std::io::Result<UnixListener> {
    let path = hub.home.socket();
    // The lock of the service is held, so a socket that stands there is left
    // from a service that ended.
    let _ = hub.home.remove("service.sock");
    UnixListener::bind(path)
}

pub async fn serve_user(hub: Arc<Hub>, listener: UnixListener) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let (reader, writer) = stream.into_split();
                tauri::async_runtime::spawn(serve(hub.clone(), Peer::User, reader, writer, None));
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

/// Whether the service could listen there. The port that it has now is free for
/// itself.
pub async fn try_address(direct: &Direct, now: &Direct) -> Result<(), String> {
    if now.enabled && now.port == direct.port {
        return Ok(());
    }
    TcpListener::bind((direct.address.as_str(), direct.port)).await.map(|_| ()).map_err(|error| {
        format!("The service cannot listen on {}:{}: {error}", direct.address, direct.port)
    })
}

/// Listen on the network while the author wants it. A change of the setup starts
/// again.
pub async fn serve_network(hub: Arc<Hub>) {
    loop {
        let direct = hub.config().direct;
        if !direct.enabled {
            hub.direct_changed.notified().await;
            continue;
        }
        let bound = TcpListener::bind((direct.address.as_str(), direct.port)).await;
        let config = tls::service_config(&hub.identity);
        let (Ok(listener), Ok(config)) = (bound, config) else {
            hub.log("the service cannot listen on the network", "", "not_bound");
            tokio::select! {
                () = hub.direct_changed.notified() => {}
                () = tokio::time::sleep(Duration::from_secs(30)) => {}
            }
            continue;
        };
        hub.log("the service listens on the network", "", "ok");
        hub.listens.send_replace(true);
        let acceptor = TlsAcceptor::from(config);
        let places = Arc::new(Semaphore::new(MOST_UNKNOWN));
        loop {
            tokio::select! {
                () = hub.direct_changed.notified() => break,
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else {
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        continue;
                    };
                    let Ok(place) = places.clone().try_acquire_owned() else { continue };
                    let _ = stream.set_nodelay(true);
                    let (hub, acceptor) = (hub.clone(), acceptor.clone());
                    tauri::async_runtime::spawn(async move {
                        let accepted =
                            tokio::time::timeout(HANDSHAKE_LIMIT, acceptor.accept(stream)).await;
                        let Ok(Ok(stream)) = accepted else { return };
                        let key = stream
                            .get_ref()
                            .1
                            .peer_certificates()
                            .and_then(|chain| chain.first())
                            .map(|certificate| tls::fingerprint(certificate));
                        let Some(key) = key else { return };
                        let (reader, writer) = tokio::io::split(stream);
                        serve(hub, Peer::Key(key), reader, writer, Some(place)).await;
                    });
                }
            }
        }
    }
}

/// The addresses that a laptop can try. For each address of the computer the
/// service names the one with which it reaches the network, and its name.
pub fn addresses(listens_on: &str) -> Vec<String> {
    let any = matches!(listens_on, "0.0.0.0" | "::" | "");
    if !any {
        return vec![listens_on.to_string()];
    }
    let mut found = Vec::new();
    // No packet goes out: the connect of a UDP socket only chooses a route.
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("192.0.2.1:9").is_ok() {
            if let Ok(address) = socket.local_addr() {
                found.push(address.ip().to_string());
            }
        }
    }
    let name = crate::environment::computer_name();
    if !name.is_empty() {
        found.push(name);
    }
    found
}
