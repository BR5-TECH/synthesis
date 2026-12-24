//! One connection of a laptop, on any transport.

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::{interval, timeout, Instant};

use super::hub::{Hub, Session};
use super::ports::Ports;
use crate::environment::build::BUILD_ID;
use crate::environment::protocol::{Inbox, Laptop, Message, Outbox, Parcel, PROTOCOL};

/// How long a new connection can take to say who it is.
const HELLO_LIMIT: Duration = Duration::from_secs(15);
/// RNC-FR-DEAD.
pub const SIGN_OF_LIFE: Duration = Duration::from_secs(10);
pub const SILENT_LIMIT: Duration = Duration::from_secs(30);

/// How the service knows the other side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Peer {
    /// It came through the socket of the user, as the SSH transport does.
    User,
    /// It came over the network with this key.
    Key(String),
}

async fn refuse(outbox: &Outbox, code: &str, message: &str) {
    let refused = Message::Refused { code: code.to_string(), message: message.to_string() };
    outbox.send(refused, Vec::new());
    outbox.close();
}

/// Serve one connection to its end.
/// `place` is free again when the laptop said who it is.
pub async fn serve<R, W>(
    hub: Arc<Hub>,
    peer: Peer,
    reader: R,
    writer: W,
    place: Option<OwnedSemaphorePermit>,
) where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let outbox = Outbox::default();
    let sending = tauri::async_runtime::spawn({
        let outbox = outbox.clone();
        async move {
            let _ = outbox.write_to(writer).await;
            outbox.close();
        }
    });
    let mut inbox = Inbox::new(reader);
    let greeted = greet(&hub, &peer, &mut inbox, &outbox).await;
    drop(place);
    if let Some(laptop) = greeted {
        talk(&hub, laptop, matches!(peer, Peer::Key(_)), inbox, &outbox).await;
    }
    outbox.close();
    // A last message, such as a refusal, still goes out.
    let _ = timeout(Duration::from_secs(5), sending).await;
}

/// The first messages. `None` where the connection ends with them.
async fn greet<R: AsyncRead + Unpin>(
    hub: &Arc<Hub>,
    peer: &Peer,
    inbox: &mut Inbox<R>,
    outbox: &Outbox,
) -> Option<(Laptop, bool)> {
    loop {
        let (message, _) = timeout(HELLO_LIMIT, inbox.receive()).await.ok()?.ok()?;
        let known = match peer {
            Peer::User => true,
            Peer::Key(key) => hub.config().is_paired(key),
        };
        match message {
            // RNC-FR-PAIR.
            Message::Pair { secret, laptop } => {
                let Peer::Key(key) = peer else { return None };
                let now = (hub.now_ms)();
                if !super::lock(&hub.book).take(&secret, now) {
                    hub.log("a pairing was refused", key, "pairing_code_invalid");
                    refuse(
                        outbox,
                        "pairing_code_invalid",
                        "This pairing code is not valid. Make a new one on the host.",
                    )
                    .await;
                    return None;
                }
                hub.change_config(|c| c.note_laptop(key, &laptop.name, now)).ok()?;
                hub.log("a laptop was paired", key, "ok");
            }
            Message::Hello { protocol, build, mut laptop, nonce, .. } => {
                if !known {
                    refuse(
                        outbox,
                        "laptop_not_paired",
                        "This laptop is not paired with the environment.",
                    )
                    .await;
                    return None;
                }
                let proof = hub.identity.prove(&nonce, &laptop.id).ok()?;
                if let Peer::Key(key) = peer {
                    // The name can be chosen. The key cannot.
                    laptop.id = key.clone();
                    let _ = hub.change_config(|c| c.note_laptop(key, &laptop.name, (hub.now_ms)()));
                }
                let fits = protocol == PROTOCOL && build == BUILD_ID;
                outbox.send(Message::Welcome { host: hub.host(), proof }, Vec::new());
                inbox.trust();
                return Some((laptop, fits));
            }
            _ => return None,
        }
    }
}

async fn talk<R: AsyncRead + Unpin + Send + 'static>(
    hub: &Arc<Hub>,
    (laptop, fits): (Laptop, bool),
    direct: bool,
    mut inbox: Inbox<R>,
    outbox: &Outbox,
) {
    let id = laptop.id.clone();
    let session = hub.join(Session {
        laptop,
        outbox: outbox.clone(),
        windows: Default::default(),
        fits,
        direct,
    });
    hub.log("a laptop connected", &id, if fits { "ok" } else { "build_differs" });
    if fits {
        hub.share_key();
    }
    // A receive must not be dropped half way, so it has a task of its own.
    let (sender, mut received) = tokio::sync::mpsc::channel::<Parcel>(64);
    let reading = tauri::async_runtime::spawn(async move {
        while let Ok(parcel) = inbox.receive().await {
            if sender.send(parcel).await.is_err() {
                break;
            }
        }
    });
    let mut ports = Ports::new(outbox.clone());
    let mut heard = Instant::now();
    let mut sign = interval(SIGN_OF_LIFE);
    let why = loop {
        tokio::select! {
            parcel = received.recv() => {
                let Some((message, body)) = parcel else { break "ended" };
                heard = Instant::now();
                if !handle(hub, session, &id, fits, message, body, outbox, &mut ports).await {
                    break "not_allowed";
                }
            }
            _ = sign.tick() => {
                if heard.elapsed() > SILENT_LIMIT {
                    break "silent";
                }
                hub.send_held_events();
                if !outbox.send(Message::Ping, Vec::new()) {
                    break "closed";
                }
            }
        }
    };
    reading.abort();
    hub.leave(session, (hub.now_ms)().saturating_sub(heard.elapsed().as_millis() as u64));
    hub.log("a laptop left", &id, why);
}

/// Whether the connection goes on.
#[allow(clippy::too_many_arguments)] // What one message can touch.
async fn handle(
    hub: &Arc<Hub>,
    session: u64,
    laptop: &str,
    fits: bool,
    message: Message,
    body: Vec<u8>,
    outbox: &Outbox,
    ports: &mut Ports,
) -> bool {
    match message {
        Message::Ping => {
            outbox.send(Message::Pong, Vec::new());
        }
        Message::Pong => {}
        // RNC-FR-BLDI: another build can only look and end the service, which is
        // what an update needs.
        Message::Request { cmd, .. }
            if !fits && !matches!(cmd.as_str(), "environment_status" | "stop_environment") =>
        {
            return false;
        }
        Message::Request { id, window, cmd, raw, headers } => {
            hub.request(session, laptop, id, window, cmd, headers, raw, body);
        }
        Message::Confirm { ids } => hub.confirm(laptop, ids),
        _ if !fits => return false,
        Message::Unlock { key } => {
            if hub.secrets.unlock(&key) {
                hub.log("the secrets were unlocked", laptop, "ok");
                hub.share_key();
                let hub = hub.clone();
                tauri::async_runtime::spawn(async move { hub.start_work().await });
            }
        }
        Message::Detach { window } => hub.hide(session, &window),
        Message::PortOpen { stream, port } => ports.open(stream, port),
        Message::PortData { stream } => ports.data(stream, body),
        Message::PortClose { stream } => ports.close(stream),
        // Only the service says the others.
        _ => return false,
    }
    true
}
