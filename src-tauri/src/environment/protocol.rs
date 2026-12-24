//! The messages of a connection, and how they share one stream of bytes
//! (RNC-FR-STRM).
//!
//! A message has a head, which is JSON, and a body of bytes. It is sent in parts
//! of at most 64 KiB. The parts of a large answer take turns with the other
//! messages, so a document that loads does not hold up a terminal.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::Notify;

use super::tls::Proof;

pub const PROTOCOL: u32 = 1;

const PART: usize = 64 * 1024;
/// No message of the application is larger.
const MOST_BYTES: usize = 256 * 1024 * 1024;
/// What the first messages of a connection can hold together. The other side did
/// not say who it is yet.
const MOST_BEFORE_GREETING: usize = 64 * 1024;
/// More messages are never sent at one time.
const MOST_OPEN: usize = 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Laptop {
    /// The fingerprint of the key of the laptop.
    pub id: String,
    pub name: String,
}

/// What the service says of itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Host {
    /// RNV-FR-IDEN.
    pub environment: String,
    /// The name of the computer.
    pub name: String,
    pub user: String,
    pub os: String,
    pub arch: String,
    pub build: String,
    pub build_time: u64,
    /// This start of the service. It tells a laptop if its open requests stand.
    pub run: String,
    /// RNV-FR-LCKD: the secrets wait for their key.
    pub locked: bool,
    /// The environment has settings, so there is nothing to copy first.
    pub has_settings: bool,
}

impl Host {
    /// RNC-FR-TRST: the laptop stores and shows these texts, and a host chooses
    /// them.
    pub fn in_bounds(mut self) -> Self {
        for text in [&mut self.name, &mut self.user, &mut self.os, &mut self.arch] {
            *text = text.chars().filter(|c| !c.is_control()).take(100).collect();
        }
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Message {
    Ping,
    Pong,

    // From the laptop.
    Hello {
        protocol: u32,
        build: String,
        build_time: u64,
        laptop: Laptop,
        /// RNC-FR-PROV: what the service signs.
        nonce: String,
    },
    /// RNV-FR-LCKD.
    Unlock {
        key: String,
    },
    /// RNC-FR-PAIR: the secret of a pairing code, from a laptop that is not
    /// paired.
    Pair {
        secret: String,
        laptop: Laptop,
    },
    /// A window of the laptop closed, or shows no project now.
    Detach {
        window: String,
    },
    /// A command. The body holds its arguments.
    Request {
        id: String,
        window: String,
        cmd: String,
        raw: bool,
        headers: Vec<(String, String)>,
    },
    /// RNC-FR-ONCE: the laptop has the answers.
    Confirm {
        ids: Vec<String>,
    },
    /// RNC-FR-PORT.
    PortOpen {
        stream: u64,
        port: u16,
    },
    PortData {
        stream: u64,
    },
    PortClose {
        stream: u64,
    },

    // From the service.
    Welcome {
        host: Host,
        proof: Proof,
    },
    Refused {
        code: String,
        message: String,
    },
    /// RNV-FR-LCKD: the key of the secrets, for the keychain of the laptop.
    VaultKey {
        key: String,
    },
    Answer {
        id: String,
        ok: bool,
        raw: bool,
    },
    /// The body holds the payload.
    Event {
        name: String,
        project: Option<String>,
    },
    Channel {
        window: String,
        channel: u32,
        raw: bool,
    },
    /// RNC-FR-TAKE.
    Taken {
        window: String,
        by: String,
    },
}

impl Message {
    /// An answer can wait for others. Each other message keeps its order.
    fn is_answer(&self) -> bool {
        matches!(self, Message::Answer { .. })
    }
}

pub type Parcel = (Message, Vec<u8>);

struct Sending {
    number: u32,
    bytes: Vec<u8>,
    sent: usize,
}

#[derive(Default)]
struct Lanes {
    /// The messages that keep their order.
    ordered: VecDeque<Sending>,
    /// The large answers.
    answers: VecDeque<Sending>,
    next: u32,
    answers_turn: bool,
    closed: bool,
}

/// The end that sends. A clone sends on the same connection.
#[derive(Clone, Default)]
pub struct Outbox {
    lanes: Arc<Mutex<Lanes>>,
    wake: Arc<Notify>,
}

impl Outbox {
    fn lanes(&self) -> std::sync::MutexGuard<'_, Lanes> {
        self.lanes.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether the connection still takes messages.
    pub fn send(&self, message: Message, body: Vec<u8>) -> bool {
        let head = serde_json::to_vec(&message).unwrap_or_default();
        let mut bytes = Vec::with_capacity(4 + head.len() + body.len());
        bytes.extend_from_slice(&(head.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&head);
        bytes.extend_from_slice(&body);
        let mut lanes = self.lanes();
        if lanes.closed {
            return false;
        }
        lanes.next = lanes.next.wrapping_add(1);
        let sending = Sending { number: lanes.next, bytes, sent: 0 };
        if message.is_answer() && sending.bytes.len() > PART {
            lanes.answers.push_back(sending);
        } else {
            lanes.ordered.push_back(sending);
        }
        drop(lanes);
        self.wake.notify_one();
        true
    }

    pub fn close(&self) {
        self.lanes().closed = true;
        self.wake.notify_one();
    }

    pub fn is_closed(&self) -> bool {
        self.lanes().closed
    }

    /// The next part, with its frame.
    fn part(&self) -> Option<Vec<u8>> {
        let mut lanes = self.lanes();
        lanes.answers_turn = !lanes.answers_turn;
        let from_answers =
            (lanes.answers_turn || lanes.ordered.is_empty()) && !lanes.answers.is_empty();
        let lane = if from_answers { &mut lanes.answers } else { &mut lanes.ordered };
        let mut sending = lane.pop_front()?;
        let end = (sending.sent + PART).min(sending.bytes.len());
        let last = end == sending.bytes.len();
        let mut frame = Vec::with_capacity(9 + end - sending.sent);
        frame.push(u8::from(last));
        frame.extend_from_slice(&sending.number.to_be_bytes());
        frame.extend_from_slice(&((end - sending.sent) as u32).to_be_bytes());
        frame.extend_from_slice(&sending.bytes[sending.sent..end]);
        sending.sent = end;
        if !last {
            // The answers take turns. An ordered message goes on first.
            if from_answers {
                lane.push_back(sending);
            } else {
                lane.push_front(sending);
            }
        }
        Some(frame)
    }

    /// Write until the outbox is closed and empty, or the stream fails.
    pub async fn write_to(&self, mut stream: impl AsyncWrite + Unpin) -> io::Result<()> {
        loop {
            while let Some(frame) = self.part() {
                stream.write_all(&frame).await?;
            }
            stream.flush().await?;
            if self.is_closed() {
                return stream.shutdown().await;
            }
            self.wake.notified().await;
        }
    }
}

/// The end that receives.
pub struct Inbox<S> {
    stream: S,
    open: HashMap<u32, Vec<u8>>,
    most: usize,
}

fn broken(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

impl<S: AsyncRead + Unpin> Inbox<S> {
    /// The start of a connection, which takes small messages alone.
    pub fn new(stream: S) -> Self {
        Self { stream, open: HashMap::new(), most: MOST_BEFORE_GREETING }
    }

    /// The other side is known now, so it can send what the application sends.
    pub fn trust(&mut self) {
        self.most = MOST_BYTES;
    }

    /// The next message. It is not safe to drop this future half way.
    pub async fn receive(&mut self) -> io::Result<Parcel> {
        loop {
            let mut frame = [0u8; 9];
            self.stream.read_exact(&mut frame).await?;
            let number = u32::from_be_bytes([frame[1], frame[2], frame[3], frame[4]]);
            let count = u32::from_be_bytes([frame[5], frame[6], frame[7], frame[8]]) as usize;
            if count > PART {
                return Err(broken("a part is too large"));
            }
            let last = frame[0] == 1;
            if count == 0 && !last {
                return Err(broken("a part is empty"));
            }
            let held: usize = self.open.values().map(Vec::len).sum();
            if held + count > self.most || self.open.len() > MOST_OPEN {
                return Err(broken("a message is too large"));
            }
            let bytes = self.open.entry(number).or_default();
            let from = bytes.len();
            bytes.resize(from + count, 0);
            self.stream.read_exact(&mut bytes[from..]).await?;
            if last {
                let bytes = self.open.remove(&number).unwrap_or_default();
                return unpack(bytes);
            }
        }
    }
}

fn unpack(bytes: Vec<u8>) -> io::Result<Parcel> {
    let size = bytes.get(..4).ok_or_else(|| broken("a message has no head"))?;
    let end = 4 + u32::from_be_bytes([size[0], size[1], size[2], size[3]]) as usize;
    let head = bytes.get(4..end).ok_or_else(|| broken("a message has no head"))?;
    // The text of the error can hold a part of the message.
    let message = serde_json::from_slice(head).map_err(|_| broken("a message is not known"))?;
    Ok((message, bytes[end..].to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(id: &str) -> Message {
        Message::Answer { id: id.to_string(), ok: true, raw: true }
    }

    // RNC-FR-STRM: every message arrives whole, an event passes a large answer
    // that started before it, and the events keep their order.
    #[tokio::test]
    async fn a_large_answer_does_not_hold_up_the_events() {
        let (near, far) = tokio::io::duplex(1024);
        let outbox = Outbox::default();
        let large: Vec<u8> = (0..1_000_000u32).map(|n| n as u8).collect();
        let event = |name: &str| Message::Event { name: name.to_string(), project: None };
        outbox.send(answer("large"), large.clone());
        for name in ["a", "b", "c"] {
            outbox.send(event(name), name.as_bytes().to_vec());
        }
        outbox.close();
        assert!(!outbox.send(Message::Ping, Vec::new()), "a closed outbox takes nothing");
        let writer = outbox.clone();
        let written = tokio::spawn(async move { writer.write_to(near).await });

        let mut inbox = Inbox::new(far);
        inbox.trust();
        for name in ["a", "b", "c"] {
            assert_eq!(inbox.receive().await.unwrap(), (event(name), name.as_bytes().to_vec()));
        }
        let (message, body) = inbox.receive().await.unwrap();
        assert_eq!(message, answer("large"));
        assert!(body == large, "the answer is whole");
        written.await.unwrap().unwrap();
        assert!(inbox.receive().await.is_err(), "the stream ended");
    }

    // RNC-FR-HELO: a side that did not say who it is cannot fill the memory of the
    // other one, in one message or in many.
    #[tokio::test]
    async fn an_unknown_side_sends_little() {
        let part = |number: u32, count: usize| {
            let head = [&[0u8][..], &number.to_be_bytes(), &(count as u32).to_be_bytes()].concat();
            [head, vec![0; count]].concat()
        };
        let one = [part(1, PART), part(1, 1)].concat();
        let many = [part(1, PART / 2), part(2, PART / 2), part(3, 1)].concat();
        for (bytes, why) in [
            (one, "a message is too large"),
            (many, "a message is too large"),
            (part(1, 0), "a part is empty"),
        ] {
            let error = Inbox::new(&bytes[..]).receive().await.unwrap_err();
            assert_eq!(error.to_string(), why);
        }
    }

    // RNC-FR-STRM: bytes that are no message end the connection.
    #[tokio::test]
    async fn bytes_that_are_no_message_are_refused() {
        let too_large = [&[1u8, 0, 0, 0, 1][..], &(PART as u32 + 1).to_be_bytes()[..]].concat();
        let no_head = [&[1u8, 0, 0, 0, 1][..], &4u32.to_be_bytes()[..], &[0, 0, 0, 9][..]].concat();
        let body = br#"{"t":"run_this"}"#;
        let mut unknown = vec![1u8, 0, 0, 0, 1];
        unknown.extend_from_slice(&(4 + body.len() as u32).to_be_bytes());
        unknown.extend_from_slice(&(body.len() as u32).to_be_bytes());
        unknown.extend_from_slice(body);
        for bytes in [too_large, no_head, unknown] {
            let error = Inbox::new(&bytes[..]).receive().await.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{bytes:?}");
        }
    }
}
