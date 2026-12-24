//! The side of the laptop in a connection, with no window and no transport
//! (RNC-FR-ONCE, RNC-FR-DEAD, RNC-FR-WAIT, RNC-FR-HMQE).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{oneshot, watch, Notify};
use tokio::time::{interval, timeout, Instant};

use super::build::{build_time, BUILD_ID};
use super::kept::{self, Body, Kept};
use super::protocol::{
    Back, ComesBack, Host, Inbox, Known, Laptop, Message, Outbox, Packing, Parcel, Traffic,
    PROTOCOL,
};
use super::tls::random_text;
use crate::command_names::carries_document;

const GREETING_LIMIT: Duration = Duration::from_secs(20);
const SIGN_OF_LIFE: Duration = Duration::from_secs(10);
const SILENT_LIMIT: Duration = Duration::from_secs(30);
/// RNC-FR-CKTB: how long a connection has to answer after a sleep of the laptop.
const CHECK_LIMIT: Duration = Duration::from_secs(5);
const LONGEST_CHECK: Duration = Duration::from_secs(15);
/// RNC-FR-WAIT.
pub const NO_LINK_LIMIT: Duration = Duration::from_secs(30);
/// RNC-FR-DWPX.
const SLOW_DELAY_MS: u64 = 400;
const SLOW_WAIT: Duration = Duration::from_secs(2);
const SLOW_KEPT: Duration = Duration::from_secs(20);

pub const ERR_DISCONNECTED: &str = "environment_disconnected";
pub const ERR_UNKNOWN: &str = "environment_outcome_unknown";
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
    /// RNC-FR-GVSU: too many events waited, so each view must read its state.
    fn resync(&self);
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
    back: Back,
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
    /// RNC-FR-HMQE: the service sends what the laptop missed.
    pub fn continues(&self) -> bool {
        self.back.continued
    }

    /// Ask one thing before a [`Link`] serves the connection. It is also the way
    /// to ask a service of another build.
    pub async fn ask(&mut self, cmd: &str, args: Value) -> Result<Value, String> {
        let request = Message::Request {
            id: random_text(8),
            window: "connection".to_string(),
            cmd: cmd.to_string(),
            raw: false,
            headers: Vec::new(),
            has: None,
            base: None,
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
    comes_back: ComesBack,
) -> Result<Greeted<R>, LinkError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let outbox = Outbox::default();
    // Also where the caller gives this connection up in the middle.
    let ends = Ends(outbox.clone());
    tokio::spawn({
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
        comes_back,
    };
    outbox.send(hello, Vec::new());
    let mut inbox = Inbox::new(reader, outbox.clone());
    let first = timeout(GREETING_LIMIT, inbox.receive()).await;
    match first {
        Ok(Ok((Message::Welcome { host, proof, back }, _))) => {
            if proof.environment(&nonce, &laptop.id).as_deref() != Some(&host.environment) {
                outbox.close();
                return Err(LinkError::new(
                    ERR_IDENTITY,
                    "The service could not prove which environment it is, so nothing was sent to it.",
                ));
            }
            inbox.trust();
            // RNC-FR-JQOW.
            if host.build == BUILD_ID {
                outbox.fits();
            }
            Ok(Greeted { host: host.in_bounds(), inbox, outbox, back, ends })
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

/// The first bytes of an answer.
struct Part {
    raw: bool,
    ok: bool,
    base: Packing,
    body: Vec<u8>,
}

struct Open {
    message: Message,
    /// The body as it goes through the connection.
    body: Vec<u8>,
    answer: oneshot::Sender<Result<Reply, LinkError>>,
    /// The start of the service that the request went to.
    sent_to: Option<String>,
    /// RNC-FR-NDIK: the name of the answer, and the one that is here.
    asks: String,
    has: Option<Body>,
    /// RNC-FR-PSWO: the document that the request saves, and its name.
    saves: Option<(String, Body)>,
    part: Option<Part>,
}

#[derive(Default)]
struct State {
    outbox: Option<Outbox>,
    /// The start of the service on the other side.
    run: String,
    /// In the order in which they were made (RNC-FR-OZKD).
    open: BTreeMap<u64, Open>,
    /// The windows that closed while there was no link.
    detached: Vec<String>,
    answers: Kept,
    documents: Kept,
}

/// RNC-FR-DWPX.
#[derive(Default)]
struct Quality {
    delay_ms: Option<u64>,
    slow_at: Option<Instant>,
}

impl Quality {
    fn note(&mut self, delay: Option<Duration>, waits: bool, now: Instant) -> bool {
        if let Some(delay) = delay {
            let delay = delay.as_millis() as u64;
            self.delay_ms = Some(self.delay_ms.map_or(delay, |usual| (usual * 3 + delay) / 4));
        }
        if waits || self.delay_ms.is_some_and(|usual| usual > SLOW_DELAY_MS) {
            self.slow_at = Some(now);
        }
        self.slow_at.is_some_and(|at| now.saturating_duration_since(at) < SLOW_KEPT)
    }
}

/// The end of a connection (RNC-FR-XGUA).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ended {
    pub why: &'static str,
    pub stood: Duration,
    pub traffic: Traffic,
}

/// The requests of a laptop to one environment. It stays while connections come
/// and go.
pub struct Link {
    state: Mutex<State>,
    up: watch::Sender<bool>,
    /// Makes the ids of this process different from those of the last one. It is
    /// also the name of this application at the service.
    prefix: String,
    next: AtomicU64,
    attempts: AtomicU64,
    /// The last event that arrived.
    heard: AtomicU64,
    /// RNC-FR-STAT.
    delay_ms: AtomicU64,
    slow: watch::Sender<bool>,
    check: Notify,
}

impl Default for Link {
    fn default() -> Self {
        Self {
            state: Mutex::default(),
            up: watch::Sender::new(false),
            prefix: random_text(8),
            next: AtomicU64::new(0),
            attempts: AtomicU64::new(0),
            heard: AtomicU64::new(0),
            delay_ms: AtomicU64::new(0),
            slow: watch::Sender::new(false),
            check: Notify::new(),
        }
    }
}

fn keeps_order(message: &Message) -> bool {
    matches!(message, Message::Request { cmd, .. } if crate::command_names::keeps_order(cmd))
}

/// A request that is on its way.
pub struct Waiting {
    number: u64,
    answered: oneshot::Receiver<Result<Reply, LinkError>>,
}

/// The name of a document: the command and its short arguments.
fn document_name(cmd: &str, body: &[u8]) -> Option<String> {
    let mut args: Value = serde_json::from_slice(body).ok()?;
    args.as_object_mut()?.retain(|name, value| {
        !matches!(name.as_str(), "body" | "data") && value.as_str().is_none_or(|v| v.len() < 1024)
    });
    Some(format!("{cmd} {args}"))
}

impl Link {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn is_up(&self) -> bool {
        *self.up.borrow()
    }

    /// What the next connection says of this application (RNC-FR-HMQE).
    pub fn comes_back(&self) -> ComesBack {
        let heard = self.heard.load(Ordering::SeqCst);
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst) + 1;
        ComesBack { session: self.prefix.clone(), heard, attempt }
    }

    /// Send a message that has no answer. Nothing keeps it for a later link.
    pub fn send(&self, message: Message, body: Vec<u8>) -> bool {
        self.state().outbox.as_ref().is_some_and(|outbox| outbox.send(message, body))
    }

    /// A window closed, or shows no project now. The service hears of it also
    /// after a lost link.
    pub fn detach(&self, window: &str) {
        let mut state = self.state();
        let detach = Message::Detach { window: window.to_string() };
        if !state.outbox.as_ref().is_some_and(|outbox| outbox.send(detach, Vec::new())) {
            state.detached.push(window.to_string());
        }
    }

    fn id(&self, number: u64) -> String {
        format!("{}-{number}", self.prefix)
    }

    fn number(&self, id: &str) -> Option<u64> {
        id.strip_prefix(&self.prefix)?.strip_prefix('-')?.parse().ok()
    }

    /// Send one command. Two calls one after the other keep their order.
    pub fn begin(
        &self,
        window: &str,
        cmd: &str,
        headers: Vec<(String, String)>,
        raw: bool,
        body: Vec<u8>,
    ) -> Waiting {
        let asks = format!("{cmd} {}", kept::digest(&body));
        // The work on a large body is not under the lock, because each terminal and
        // the signs of life wait for it.
        let name = (!raw && carries_document(cmd)).then(|| document_name(cmd, &body)).flatten();
        let (mut base, mut packed, mut saves) = (None, None, None);
        if let Some(name) = name {
            let before = self.state().documents.get(&name);
            (base, packed) = kept::pack(&body, before.as_deref().map(Vec::as_slice));
            saves = Some((name, Body::new(body.clone())));
        }
        let has = self.state().answers.get(&asks);
        let digest = has.as_deref().map(|body| kept::digest(body));
        let body = packed.unwrap_or(body);
        let mut state = self.state();
        let number = self.next.fetch_add(1, Ordering::SeqCst);
        let message = Message::Request {
            id: self.id(number),
            window: window.to_string(),
            cmd: cmd.to_string(),
            raw,
            headers,
            has: digest,
            base,
        };
        let (answer, answered) = oneshot::channel();
        let sent_to = match &state.outbox {
            Some(outbox) if outbox.send(message.clone(), body.clone()) => Some(state.run.clone()),
            _ => None,
        };
        let open = Open { message, body, answer, sent_to, asks, has, saves, part: None };
        state.open.insert(number, open);
        Waiting { number, answered }
    }

    /// RNC-FR-ONCE: wait for the answer. A lost link does not end the request: it
    /// goes out again with the same id, and the service runs it one time.
    pub async fn wait(&self, waiting: Waiting) -> Result<Reply, LinkError> {
        let Waiting { number, mut answered } = waiting;
        let mut up = self.up.subscribe();
        loop {
            let is_up = *up.borrow_and_update();
            tokio::select! {
                answer = &mut answered => return answer.unwrap_or_else(|_| Err(no_answer())),
                _ = up.changed() => {}
                () = tokio::time::sleep(NO_LINK_LIMIT), if !is_up => {
                    // RNC-FR-WAIT.
                    let open = self.state().open.remove(&number);
                    let was_sent = open.is_some_and(|open| open.sent_to.is_some());
                    return Err(match was_sent {
                        true => LinkError::new(
                            ERR_UNKNOWN,
                            "The connection to the environment was lost, and the command possibly ran there. Look at the state before you do it again.",
                        ),
                        false => LinkError::new(
                            ERR_DISCONNECTED,
                            "There is no connection to the environment. Runs continue there.",
                        ),
                    });
                }
            }
        }
    }

    pub async fn request(
        &self,
        window: &str,
        cmd: &str,
        headers: Vec<(String, String)>,
        raw: bool,
        body: Vec<u8>,
    ) -> Result<Reply, LinkError> {
        self.wait(self.begin(window, cmd, headers, raw, body)).await
    }

    /// A connection stands. What is open goes out again, or goes on where it
    /// stopped (RNC-FR-ERJA). What went to an earlier start of the service fails,
    /// because nobody knows if it ran.
    fn connected(&self, outbox: Outbox, run: &str, known: Vec<Known>) {
        let mut state = self.state();
        state.run = run.to_string();
        for window in std::mem::take(&mut state.detached) {
            outbox.send(Message::Detach { window }, Vec::new());
        }
        let is_lost = |open: &Open| open.sent_to.as_deref().is_some_and(|sent| sent != run);
        let lost: Vec<u64> =
            state.open.iter().filter(|(_, open)| is_lost(open)).map(|(n, _)| *n).collect();
        for number in lost {
            if let Some(open) = state.open.remove(&number) {
                let _ = open.answer.send(Err(LinkError::new(
                    ERR_RESTARTED,
                    "The service of the environment started again. Look at the state and try again.",
                )));
            }
        }
        let mut known: HashMap<String, Option<u64>> =
            known.into_iter().map(|known| (known.id, known.part)).collect();
        for (number, open) in state.open.iter_mut() {
            let id = self.id(*number);
            let (message, body) = match known.remove(&id) {
                Some(None) => {
                    let Message::Request { window, .. } = &open.message else { continue };
                    let from = open.part.as_ref().map_or(0, |part| part.body.len() as u64);
                    (Message::Again { id, window: window.clone(), from }, Vec::new())
                }
                // A command that keeps its order goes out whole, in its place.
                Some(Some(from))
                    if !keeps_order(&open.message) && from <= open.body.len() as u64 =>
                {
                    (Message::Rest { id, from }, open.body[from as usize..].to_vec())
                }
                _ => {
                    open.part = None;
                    (open.message.clone(), open.body.clone())
                }
            };
            if outbox.send(message, body) {
                open.sent_to = Some(run.to_string());
            }
        }
        // Nobody waits for the others any more.
        let ids: Vec<String> =
            known.into_iter().filter(|(_, part)| part.is_none()).map(|(id, _)| id).collect();
        if !ids.is_empty() {
            outbox.send(Message::Confirm { ids }, Vec::new());
        }
        state.outbox = Some(outbox);
        drop(state);
        self.up.send_replace(true);
    }

    fn disconnected(&self, partials: Vec<Parcel>) {
        let mut state = self.state();
        state.outbox = None;
        for (message, body) in partials {
            let Message::Answer { id, ok, raw, base, from } = message else { continue };
            let open = self.number(&id).and_then(|number| state.open.get_mut(&number));
            if let Some(open) = open {
                let before = open.part.take().filter(|_| from > 0);
                let mut part = before.unwrap_or(Part { raw, ok, base, body: Vec::new() });
                if part.body.len() as u64 == from {
                    part.body.extend(body);
                    open.part = Some(part);
                }
            }
        }
        drop(state);
        self.slow.send_replace(false);
        self.up.send_replace(false);
    }

    /// RNC-FR-STAT.
    pub fn delay_ms(&self) -> u64 {
        self.delay_ms.load(Ordering::Relaxed)
    }

    /// RNC-FR-DWPX.
    pub fn slow(&self) -> watch::Receiver<bool> {
        self.slow.subscribe()
    }

    /// Wait until a connection stands.
    pub async fn come_up(&self) {
        let _ = self.up.subscribe().wait_for(|up| *up).await;
    }

    /// RNC-FR-CKTB: the laptop slept or its network changed. A connection that
    /// does not answer now ends, and does not wait for the silent limit.
    pub fn check(&self) {
        // It is kept where the link does something else at this moment.
        self.check.notify_one();
    }

    /// End the connection from this side.
    pub fn hang_up(&self) {
        if let Some(outbox) = &self.state().outbox {
            outbox.close();
        }
    }

    fn answer(&self, id: String, part: Part, from: u64) {
        let open = self.number(&id).and_then(|number| self.state().open.remove(&number));
        if let Some(open) = open {
            let Open { answer, asks, has, saves, part: before, .. } = open;
            let mut body = match before {
                Some(before) if from > 0 => before.body,
                _ => Vec::new(),
            };
            body.truncate(from as usize);
            body.extend(part.body);
            let whole = kept::unpack(body, &part.base, |_| has);
            let reply = match whole {
                Ok(Some(body)) => {
                    if part.ok {
                        let kept = Body::new(body.clone());
                        let mut state = self.state();
                        state.answers.put(asks, kept);
                        if let Some((name, document)) = saves {
                            state.documents.put(name, document);
                        }
                    }
                    Ok(Reply { ok: part.ok, raw: part.raw, body })
                }
                _ => Err(LinkError::new(
                    ERR_UNKNOWN,
                    "The answer of the environment cannot be read. The command ran there.",
                )),
            };
            let _ = answer.send(reply);
        }
        self.send(Message::Confirm { ids: vec![id] }, Vec::new());
    }

    /// RNC-FR-PSWO: the service cannot use the difference or the part that it got.
    fn send_whole(&self, id: &str) {
        let mut state = self.state();
        let State { outbox, open, .. } = &mut *state;
        let open = self.number(id).and_then(|number| open.get_mut(&number));
        let (Some(open), Some(outbox)) = (open, outbox) else { return };
        if let (Some((_, document)), Message::Request { base, .. }) =
            (&open.saves, &mut open.message)
        {
            *base = None;
            open.body = document.to_vec();
        }
        outbox.send(open.message.clone(), open.body.clone());
    }

    /// Serve one connection to its end, and say why it ended.
    pub async fn serve<R>(&self, greeted: Greeted<R>, sink: &dyn Sink) -> Ended
    where
        R: AsyncRead + Unpin + Send + 'static,
    {
        let Greeted { host, mut inbox, outbox, back, ends: _ends } = greeted;
        if !back.continued {
            self.heard.store(0, Ordering::SeqCst);
        }
        self.connected(outbox.clone(), &host.run, back.known);
        let partials = inbox.partials();
        let (sender, mut received) = tokio::sync::mpsc::channel::<Parcel>(64);
        let reading = tokio::spawn(async move {
            while let Ok(parcel) = inbox.receive().await {
                if sender.send(parcel).await.is_err() {
                    break;
                }
            }
        });
        let began = Instant::now();
        let mut quality = Quality::default();
        let mut pings: VecDeque<(u32, Instant)> = VecDeque::new();
        let mut next_ping = 0u32;
        // The last sign of life that counts, and how long the next one can take.
        let (mut since, mut limit) = (began, SILENT_LIMIT);
        let mut sign = interval(SIGN_OF_LIFE);
        let mut look = interval(Duration::from_secs(1));
        let why = loop {
            let mut pings_now = false;
            tokio::select! {
                () = self.check.notified() => {
                    let usual = Duration::from_millis(self.delay_ms());
                    since = Instant::now();
                    limit = (CHECK_LIMIT + usual * 4).min(LONGEST_CHECK);
                    pings_now = true;
                }
                () = tokio::time::sleep_until(since + limit) => {
                    let heard = outbox.heard_at();
                    if heard <= since {
                        break "silent";
                    }
                    (since, limit) = (heard, SILENT_LIMIT);
                }
                parcel = received.recv() => {
                    let Some((message, body)) = parcel else { break "ended" };
                    match message {
                        Message::Pong { number, waits } => {
                            while let Some((sent, at)) = pings.pop_front() {
                                if sent == number {
                                    self.note(&mut quality, Some(at.elapsed()), waits);
                                    break;
                                }
                            }
                        }
                        Message::Ping { number, .. } => {
                            outbox.send(Message::Pong { number, waits: false }, Vec::new());
                        }
                        Message::Answer { id, ok, raw, base, from } => {
                            self.answer(id, Part { raw, ok, base, body }, from);
                        }
                        Message::Whole { id } => self.send_whole(&id),
                        Message::Event { name, project, number } => {
                            sink.event(&name, project.as_deref(), body);
                            self.heard.store(number, Ordering::SeqCst);
                        }
                        Message::Resync { number } => {
                            sink.resync();
                            self.heard.store(number, Ordering::SeqCst);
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
                _ = look.tick() => {
                    self.note(&mut quality, None, outbox.waits() > SLOW_WAIT);
                }
                _ = sign.tick() => pings_now = true,
            }
            if pings_now {
                next_ping = next_ping.wrapping_add(1);
                pings.push_back((next_ping, Instant::now()));
                let heard = self.heard.load(Ordering::SeqCst);
                if !outbox.send(Message::Ping { number: next_ping, heard }, Vec::new()) {
                    break "closed";
                }
            }
        };
        reading.abort();
        outbox.close();
        self.disconnected(partials.take());
        Ended { why, stood: began.elapsed(), traffic: outbox.traffic() }
    }

    fn note(&self, quality: &mut Quality, delay: Option<Duration>, waits: bool) {
        let slow = quality.note(delay, waits, Instant::now());
        self.delay_ms.store(quality.delay_ms.unwrap_or_default(), Ordering::Relaxed);
        self.slow.send_if_modified(|now| std::mem::replace(now, slow) != slow);
    }
}

/// Ask one thing on a connection of its own.
pub async fn ask_once<R, W>(reader: R, writer: W, cmd: &str, args: Value) -> Result<Value, String>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let laptop = Laptop { id: random_text(16), name: String::new() };
    let mut greeted =
        greet(reader, writer, &laptop, None, ComesBack::default()).await.map_err(|e| e.message)?;
    let answer = greeted.ask(cmd, args).await;
    greeted.outbox.close();
    answer
}

#[cfg(test)]
pub(crate) mod tests;
