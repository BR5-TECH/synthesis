//! One connection of a laptop, on any transport.

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::{interval, timeout};

use super::hub::Hub;
use super::ports::Ports;
use crate::environment::build::BUILD_ID;
use crate::environment::host::sessions::Session;
use crate::environment::protocol::{ComesBack, Inbox, Laptop, Message, Outbox, Parcel, PROTOCOL};
use crate::environment::tls::Proof;

/// How long a new connection can take to say who it is.
const HELLO_LIMIT: Duration = Duration::from_secs(15);
/// RNC-FR-DEAD.
pub const SIGN_OF_LIFE: Duration = Duration::from_secs(10);
pub const SILENT_LIMIT: Duration = Duration::from_secs(30);
/// RNC-FR-DWPX.
const SLOW_WAIT: Duration = Duration::from_secs(2);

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
    let mut inbox = Inbox::new(reader, outbox.clone());
    let greeted = greet(&hub, &peer, &mut inbox, &outbox).await;
    drop(place);
    if let Some(hello) = greeted {
        talk(&hub, hello, matches!(peer, Peer::Key(_)), inbox, &outbox).await;
    }
    outbox.close();
    // A last message, such as a refusal, still goes out.
    let _ = timeout(Duration::from_secs(5), sending).await;
}

/// A laptop that said who it is.
struct Hello {
    laptop: Laptop,
    fits: bool,
    proof: Proof,
    comes_back: ComesBack,
}

/// The first messages. `None` where the connection ends with them.
async fn greet<R: AsyncRead + Unpin>(
    hub: &Arc<Hub>,
    peer: &Peer,
    inbox: &mut Inbox<R>,
    outbox: &Outbox,
) -> Option<Hello> {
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
            Message::Hello { protocol, build, mut laptop, nonce, comes_back, .. } => {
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
                inbox.trust();
                return Some(Hello { laptop, fits, proof, comes_back });
            }
            _ => return None,
        }
    }
}

async fn talk<R: AsyncRead + Unpin + Send + 'static>(
    hub: &Arc<Hub>,
    Hello { laptop, fits, proof, comes_back }: Hello,
    direct: bool,
    mut inbox: Inbox<R>,
    outbox: &Outbox,
) {
    let id = laptop.id.clone();
    let mut session = Session::new(laptop, outbox.clone(), inbox.partials());
    (session.fits, session.direct) = (fits, direct);
    let Some((session, continued)) = hub.join(session, &comes_back, proof) else {
        hub.log("a connection that a laptop gave up was refused", &id, "given_up");
        return;
    };
    let code = match (fits, continued) {
        (false, _) => "build_differs",
        (true, true) => "continued",
        (true, false) => "ok",
    };
    hub.log("a laptop connected", &id, code);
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
    let mut sign = interval(SIGN_OF_LIFE);
    let why = loop {
        tokio::select! {
            parcel = received.recv() => {
                let Some((message, body)) = parcel else { break "ended" };
                if !handle(hub, session, &id, fits, message, body, outbox, &mut ports).await {
                    break "not_allowed";
                }
            }
            _ = sign.tick() => {
                if outbox.heard_at().elapsed() > SILENT_LIMIT {
                    break "silent";
                }
                hub.send_held_events();
                if !outbox.send(Message::ping(), Vec::new()) {
                    break "closed";
                }
            }
        }
    };
    reading.abort();
    let silent = outbox.heard_at().elapsed().as_millis() as u64;
    hub.leave(session, (hub.now_ms)().saturating_sub(silent));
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
        Message::Ping { number, heard } => {
            hub.heard(session, heard);
            let waits = outbox.waits() > SLOW_WAIT;
            outbox.send(Message::Pong { number, waits }, Vec::new());
        }
        Message::Pong { .. } => {}
        // RNC-FR-BLDI: another build can only look and end the service, which is
        // what an update needs.
        Message::Request { cmd, .. }
            if !fits && !matches!(cmd.as_str(), "environment_status" | "stop_environment") =>
        {
            return false;
        }
        message @ Message::Request { .. } => hub.request(session, laptop, message, body),
        Message::Confirm { ids } => hub.confirm(laptop, ids),
        _ if !fits => return false,
        Message::Rest { id, from } => {
            if let Some((message, body)) = hub.rest(session, &id, from, body) {
                hub.request(session, laptop, message, body);
            }
        }
        Message::Again { id, window, from } => hub.again(session, laptop, &id, &window, from),
        Message::Unlock { key } => {
            if hub.secrets.unlock(&key) {
                hub.log("the secrets were unlocked", laptop, "ok");
                hub.share_key();
                let hub = hub.clone();
                tauri::async_runtime::spawn(async move { hub.start_work().await });
            }
        }
        Message::Detach { window } => hub.hide(session, laptop, &window),
        Message::PortOpen { stream, port } => ports.open(stream, port),
        Message::PortData { stream } => ports.data(stream, body),
        Message::PortClose { stream } => ports.close(stream),
        // Only the service says the others.
        _ => return false,
    }
    true
}
