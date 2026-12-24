//! The side of the laptop in a connection, with no window and no transport
//! (RNC-FR-ONCE, RNC-FR-DEAD, RNC-FR-WAIT).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{oneshot, watch, Notify};
use tokio::time::{interval, timeout, Instant};

use super::build::{build_time, BUILD_ID};
use super::protocol::{Host, Inbox, Laptop, Message, Outbox, Parcel, PROTOCOL};
use super::tls::random_text;

const GREETING_LIMIT: Duration = Duration::from_secs(20);
const SIGN_OF_LIFE: Duration = Duration::from_secs(10);
const SILENT_LIMIT: Duration = Duration::from_secs(30);
/// How long a connection has to answer after a sleep of the laptop.
const CHECK_LIMIT: Duration = Duration::from_secs(5);
/// RNC-FR-WAIT.
pub const NO_LINK_LIMIT: Duration = Duration::from_secs(10);

pub const ERR_DISCONNECTED: &str = "environment_disconnected";
pub const ERR_RESTARTED: &str = "environment_restarted";
pub const ERR_UNREACHABLE: &str = "environment_unreachable";
/// RNC-FR-PROV, RNC-FR-TLSM.
pub const ERR_IDENTITY: &str = "environment_identity_mismatch";

/// A typed failure of a connection. The message is a sentence for the author.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkError {
    pub code: String,
    pub message: String,
}

impl LinkError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.to_string(), message: message.into() }
    }

    pub fn wire(&self) -> String {
        format!("{}: {}", self.code, self.message)
    }
}

fn no_answer() -> LinkError {
    LinkError::new(ERR_UNREACHABLE, "The environment did not answer.")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub ok: bool,
    pub raw: bool,
    pub body: Vec<u8>,
}

/// What a connection brings besides the answers.
pub trait Sink: Send + Sync {
    fn event(&self, name: &str, project: Option<&str>, body: Vec<u8>);
    fn channel(&self, window: &str, channel: u32, raw: bool, body: Vec<u8>);
    fn taken(&self, window: &str, by: &str);
    fn vault_key(&self, key: &str);
    fn port_data(&self, stream: u64, body: Vec<u8>);
    fn port_closed(&self, stream: u64);
}

/// A connection after its first messages.
pub struct Greeted<R> {
    pub host: Host,
    inbox: Inbox<R>,
    pub outbox: Outbox,
    ends: Ends,
}

/// Closes the connection when nobody uses it any more. Its writer waits for that,
/// and holds the channel of the transport until then.
struct Ends(Outbox);

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.close();
    }
}

impl<R: AsyncRead + Unpin> Greeted<R> {
    /// Ask one thing before a [`Link`] serves the connection. It is also the way
    /// to ask a service of another build.
    pub async fn ask(&mut self, cmd: &str, args: Value) -> Result<Value, String> {
        let request = Message::Request {
            id: random_text(8),
            window: "connection".to_string(),
            cmd: cmd.to_string(),
            raw: false,
            headers: Vec::new(),
        };
        self.outbox.send(request, args.to_string().into_bytes());
        loop {
            match timeout(GREETING_LIMIT, self.inbox.receive()).await {
                Ok(Ok((Message::Answer { ok, .. }, body))) => {
                    let value: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                    return match ok {
                        true => Ok(value),
                        false => Err(value.as_str().map_or(value.to_string(), str::to_string)),
                    };
                }
                Ok(Ok(_)) => {}
                _ => return Err("The service ended the connection.".to_string()),
            }
        }
    }
}

/// The first messages of the laptop. `pair` is the secret of a pairing code.
pub async fn greet<R, W>(
    reader: R,
    writer: W,
    laptop: &Laptop,
    pair: Option<&str>,
) -> Result<Greeted<R>, LinkError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let outbox = Outbox::default();
    tauri::async_runtime::spawn({
        let outbox = outbox.clone();
        async move {
            let _ = outbox.write_to(writer).await;
            outbox.close();
        }
    });
    if let Some(secret) = pair {
        let pair = Message::Pair { secret: secret.to_string(), laptop: laptop.clone() };
        outbox.send(pair, Vec::new());
    }
    let nonce = random_text(16);
    let hello = Message::Hello {
        protocol: PROTOCOL,
        build: BUILD_ID.to_string(),
        build_time: build_time(),
        laptop: laptop.clone(),
        nonce: nonce.clone(),
    };
    outbox.send(hello, Vec::new());
    let mut inbox = Inbox::new(reader);
    let first = timeout(GREETING_LIMIT, inbox.receive()).await;
    match first {
        Ok(Ok((Message::Welcome { host, proof }, _))) => {
            if proof.environment(&nonce, &laptop.id).as_deref() != Some(&host.environment) {
                outbox.close();
                return Err(LinkError::new(
                    ERR_IDENTITY,
                    "The service could not prove which environment it is, so nothing was sent to it.",
                ));
            }
            inbox.trust();
            let ends = Ends(outbox.clone());
            Ok(Greeted { host: host.in_bounds(), inbox, outbox, ends })
        }
        Ok(Ok((Message::Refused { code, message }, _))) => {
            outbox.close();
            Err(LinkError { code, message })
        }
        _ => {
            outbox.close();
            Err(no_answer())
        }
    }
}

struct Open {
    message: Message,
    body: Vec<u8>,
    answer: oneshot::Sender<Result<Reply, LinkError>>,
    /// The start of the service that the request went to.
    sent_to: Option<String>,
}

#[derive(Default)]
struct State {
    outbox: Option<Outbox>,
    /// The start of the service on the other side.
    run: String,
    open: HashMap<String, Open>,
}

/// The requests of a laptop to one environment. It stays while connections come
/// and go.
pub struct Link {
    state: Mutex<State>,
    up: watch::Sender<bool>,
    /// Makes the ids of this process different from those of the last one.
    prefix: String,
    next: AtomicU64,
    /// The time of the last ping, there and back.
    delay_ms: AtomicU64,
    check: Notify,
}

impl Default for Link {
    fn default() -> Self {
        Self {
            state: Mutex::default(),
            up: watch::Sender::new(false),
            prefix: random_text(8),
            next: AtomicU64::new(0),
            delay_ms: AtomicU64::new(0),
            check: Notify::new(),
        }
    }
}

impl Link {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn is_up(&self) -> bool {
        *self.up.borrow()
    }

    /// Send a message that has no answer. Nothing keeps it for a later link.
    pub fn send(&self, message: Message, body: Vec<u8>) -> bool {
        self.state().outbox.as_ref().is_some_and(|outbox| outbox.send(message, body))
    }

    /// RNC-FR-ONCE: run one command. A lost link does not end the request: it
    /// goes out again with the same id, and the service runs it one time.
    pub async fn request(
        &self,
        window: &str,
        cmd: &str,
        headers: Vec<(String, String)>,
        raw: bool,
        body: Vec<u8>,
    ) -> Result<Reply, LinkError> {
        let id = format!("{}-{}", self.prefix, self.next.fetch_add(1, Ordering::SeqCst));
        let message = Message::Request {
            id: id.clone(),
            window: window.to_string(),
            cmd: cmd.to_string(),
            raw,
            headers,
        };
        let (answer, mut answered) = oneshot::channel();
        {
            let mut state = self.state();
            let sent_to = match &state.outbox {
                Some(outbox) if outbox.send(message.clone(), body.clone()) => {
                    Some(state.run.clone())
                }
                _ => None,
            };
            state.open.insert(id.clone(), Open { message, body, answer, sent_to });
        }
        let mut up = self.up.subscribe();
        loop {
            let is_up = *up.borrow_and_update();
            tokio::select! {
                answer = &mut answered => return answer.unwrap_or_else(|_| Err(no_answer())),
                _ = up.changed() => {}
                () = tokio::time::sleep(NO_LINK_LIMIT), if !is_up => {
                    self.state().open.remove(&id);
                    return Err(LinkError::new(
                        ERR_DISCONNECTED,
                        "There is no connection to the environment. Runs continue there.",
                    ));
                }
            }
        }
    }

    /// A connection stands. What is open goes out again, and what went to an
    /// earlier start of the service fails, because nobody knows if it ran.
    fn connected(&self, outbox: Outbox, run: &str) {
        let mut state = self.state();
        state.run = run.to_string();
        let lost: Vec<String> = state
            .open
            .iter()
            .filter(|(_, open)| open.sent_to.as_deref().is_some_and(|sent| sent != run))
            .map(|(id, _)| id.clone())
            .collect();
        for id in lost {
            if let Some(open) = state.open.remove(&id) {
                let _ = open.answer.send(Err(LinkError::new(
                    ERR_RESTARTED,
                    "The service of the environment started again. Look at the state and try again.",
                )));
            }
        }
        for open in state.open.values_mut() {
            if outbox.send(open.message.clone(), open.body.clone()) {
                open.sent_to = Some(run.to_string());
            }
        }
        state.outbox = Some(outbox);
        drop(state);
        self.up.send_replace(true);
    }

    fn disconnected(&self) {
        self.state().outbox = None;
        self.up.send_replace(false);
    }

    /// RNC-FR-STAT.
    pub fn delay_ms(&self) -> u64 {
        self.delay_ms.load(Ordering::Relaxed)
    }

    /// Wait until a connection stands.
    pub async fn come_up(&self) {
        let _ = self.up.subscribe().wait_for(|up| *up).await;
    }

    /// RNC-FR-RETR: the laptop slept or its network changed. A connection that
    /// does not answer now ends, and does not wait for the silent limit.
    pub fn check(&self) {
        self.check.notify_waiters();
    }

    /// End the connection from this side.
    pub fn hang_up(&self) {
        if let Some(outbox) = &self.state().outbox {
            outbox.close();
        }
    }

    fn answer(&self, id: String, reply: Reply) {
        let mut state = self.state();
        if let Some(open) = state.open.remove(&id) {
            let _ = open.answer.send(Ok(reply));
        }
        if let Some(outbox) = &state.outbox {
            outbox.send(Message::Confirm { ids: vec![id] }, Vec::new());
        }
    }

    /// Serve one connection to its end, and say why it ended.
    pub async fn serve<R>(&self, greeted: Greeted<R>, sink: &dyn Sink) -> &'static str
    where
        R: AsyncRead + Unpin + Send + 'static,
    {
        let Greeted { host, mut inbox, outbox, ends: _ends } = greeted;
        self.connected(outbox.clone(), &host.run);
        let (sender, mut received) = tokio::sync::mpsc::channel::<Parcel>(64);
        let reading = tauri::async_runtime::spawn(async move {
            while let Ok(parcel) = inbox.receive().await {
                if sender.send(parcel).await.is_err() {
                    break;
                }
            }
        });
        let mut heard = Instant::now();
        let mut asked = Instant::now();
        let mut limit = SILENT_LIMIT;
        let mut sign = interval(SIGN_OF_LIFE);
        let why = loop {
            tokio::select! {
                () = self.check.notified() => {
                    (heard, asked, limit) = (Instant::now(), Instant::now(), CHECK_LIMIT);
                    outbox.send(Message::Ping, Vec::new());
                }
                () = tokio::time::sleep_until(heard + limit) => break "silent",
                parcel = received.recv() => {
                    let Some((message, body)) = parcel else { break "ended" };
                    (heard, limit) = (Instant::now(), SILENT_LIMIT);
                    match message {
                        Message::Pong => {
                            let delay = asked.elapsed().as_millis() as u64;
                            self.delay_ms.store(delay, Ordering::Relaxed);
                        }
                        Message::Ping => {
                            outbox.send(Message::Pong, Vec::new());
                        }
                        Message::Answer { id, ok, raw } => {
                            self.answer(id, Reply { ok, raw, body });
                        }
                        Message::Event { name, project } => {
                            sink.event(&name, project.as_deref(), body);
                        }
                        Message::Channel { window, channel, raw } => {
                            sink.channel(&window, channel, raw, body);
                        }
                        Message::Taken { window, by } => sink.taken(&window, &by),
                        Message::VaultKey { key } => sink.vault_key(&key),
                        Message::PortData { stream } => sink.port_data(stream, body),
                        Message::PortClose { stream } => sink.port_closed(stream),
                        // RNC-FR-TRST: a service asks a laptop for nothing.
                        _ => {}
                    }
                }
                _ = sign.tick() => {
                    asked = Instant::now();
                    if !outbox.send(Message::Ping, Vec::new()) {
                        break "closed";
                    }
                }
            }
        };
        reading.abort();
        outbox.close();
        self.disconnected();
        why
    }
}

/// Ask one thing on a connection of its own.
pub async fn ask_once<R, W>(reader: R, writer: W, cmd: &str, args: Value) -> Result<Value, String>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let laptop = Laptop { id: random_text(16), name: String::new() };
    let mut greeted = greet(reader, writer, &laptop, None).await.map_err(|e| e.message)?;
    let answer = greeted.ask(cmd, args).await;
    greeted.outbox.close();
    answer
}

#[cfg(test)]
pub(crate) mod tests;
