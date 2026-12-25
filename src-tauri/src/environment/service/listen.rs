//! Where the service listens: the socket of its user, and an address of the
//! network where the author turned it on (RNC-FR-SSHX, RNC-FR-DOFF).

use std::sync::Arc;
use std::time::Duration;

use tokio::net::{TcpListener, UnixListener};
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

use super::hub::Hub;
use super::place;
use super::record::Direct;
use super::session::{serve, Peer};
use crate::environment::tls;
use crate::tailscale;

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
/// itself, so then only the address is tried.
pub async fn try_address(direct: &Direct, now: &Direct) -> Result<(), String> {
    let address = place::to_set_up(&direct.address, tailscale::read_again).await?;
    let has_port = now.enabled && now.port == direct.port;
    let port = if has_port { 0 } else { direct.port };
    TcpListener::bind((address.as_str(), port))
        .await
        .map(|_| ())
        .map_err(|error| format!("The service cannot listen on {address}:{}: {error}", direct.port))
}

/// Listen on the network while the author wants it. A change of the setup starts
/// again.
pub async fn serve_network(hub: Arc<Hub>) {
    // A network that is away for hours is one record.
    let mut failed = false;
    loop {
        let direct = hub.config().direct;
        if !direct.enabled {
            failed = false;
            hub.direct_changed.notified().await;
            continue;
        }
        let address = place::to_bind(&direct.address, tailscale::now).await.unwrap_or_default();
        let bound = match address.is_empty() {
            true => Err(std::io::ErrorKind::AddrNotAvailable.into()),
            false => TcpListener::bind((address.as_str(), direct.port)).await,
        };
        let config = tls::service_config(&hub.identity);
        let (Ok(listener), Ok(config)) = (bound, config) else {
            hub.listens.send_replace(false);
            if !std::mem::replace(&mut failed, true) {
                hub.log("the service cannot listen on the network", "", "not_bound");
            }
            tokio::select! {
                () = hub.direct_changed.notified() => {}
                () = tokio::time::sleep(Duration::from_secs(30)) => {}
            }
            continue;
        };
        failed = false;
        hub.log("the service listens on the network", "", "ok");
        hub.listens.send_replace(true);
        let acceptor = TlsAcceptor::from(config);
        let places = Arc::new(Semaphore::new(MOST_UNKNOWN));
        let moved = place::moved(&direct.address, &address, tailscale::now);
        tokio::pin!(moved);
        loop {
            tokio::select! {
                () = hub.direct_changed.notified() => break,
                () = &mut moved => {
                    hub.log("the address of the host in the tailnet changed", "", "ok");
                    break;
                }
                accepted = listener.accept() => {
                    let Ok((stream, peer)) = accepted else {
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        continue;
                    };
                    if !place::accepts(&direct.address, peer.ip()) {
                        continue;
                    }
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
