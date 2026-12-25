//! The messages of a connection, and how they share one stream of bytes
//! (RNC-FR-STRM).
//!
//! A message has a head, which is JSON, and a body of bytes. It is sent in parts.
//! The parts of a large answer take turns with the other messages, so a document
//! that loads does not hold up a terminal. `outbox` sends them, `inbox` receives
//! them, and `pace` says how many bytes can be on their way.
//!
//! A frame is one part: a byte of flags, the number of the message, the count of
//! the bytes, and the bytes. RNC-FR-JQOW: another build knows only [`LAST`], so a
//! side uses the other flags where both have the same build.

mod inbox;
mod outbox;
mod pace;
mod pack;

use std::io;

use serde::{Deserialize, Serialize};

pub use self::inbox::{Inbox, Partials};
pub use self::outbox::{Outbox, Traffic};
use super::tls::Proof;

pub const PROTOCOL: u32 = 1;

/// RNC-FR-ZCFM, RNC-FR-BQLE: the most bytes of a message in one frame.
const PART: usize = 64 * 1024;
/// A part that does not get smaller grows by a few bytes.
const MOST_PACKED: usize = PART + 1024;
/// A request or an answer above this takes turns with the other messages, and
/// goes on where it stopped after a lost link (RNC-FR-ERJA).
pub const LARGE: usize = 64 * 1024;

/// The last part of its message.
const LAST: u8 = 1;
/// The bytes are of the compressed stream of the connection.
const PACKED: u8 = 2;
/// The frame says how many bytes arrived, and has no part of a message.
const HEARD: u8 = 4;
/// The frame does not count for the bytes on their way.
const FREE: u8 = 8;
/// No message of the application is larger.
pub const MOST_BYTES: usize = 256 * 1024 * 1024;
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

/// `None` is a body as it is. `Some("")` is a compressed body, and `Some(digest)`
/// is the difference from the bytes with this digest.
pub type Packing = Option<String>;

/// RNC-FR-HMQE: what a laptop says of its earlier connection.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ComesBack {
    /// The running application. It is empty for one that asks one thing.
    pub session: String,
    /// The last event that arrived.
    pub heard: u64,
    /// Counts the connections that the application starts. One that it gave up can
    /// arrive after the next one.
    pub attempt: u64,
}

/// What the service still has of a laptop.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Back {
    /// The events that the laptop missed follow, and none is lost.
    pub continued: bool,
    pub known: Vec<Known>,
}

/// RNC-FR-ERJA: a request that the service has.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Known {
    pub id: String,
    /// The bytes of its body that arrived, where it is not whole.
    pub part: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Message {
    Ping {
        #[serde(default)]
        number: u32,
        /// RNC-FR-HMQE: the last event that arrived.
        #[serde(default)]
        heard: u64,
    },
    Pong {
        #[serde(default)]
        number: u32,
        /// RNC-FR-DWPX: a message waits too long on the other side.
        #[serde(default)]
        waits: bool,
    },

    // From the laptop.
    Hello {
        protocol: u32,
        build: String,
        build_time: u64,
        laptop: Laptop,
        /// RNC-FR-PROV: what the service signs.
        nonce: String,
        /// RNC-FR-HMQE.
        #[serde(default)]
        comes_back: ComesBack,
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
        /// RNC-FR-NDIK: the digest of the answer that the laptop has.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        has: Option<String>,
        /// How the body is packed ([`Packing`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Packing,
    },
    /// RNC-FR-ERJA: the body of a request, from the byte `from` on.
    Rest {
        id: String,
        from: u64,
    },
    /// The service has the request, and the laptop has the first bytes of its
    /// answer, or none.
    Again {
        id: String,
        window: String,
        from: u64,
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
        #[serde(default)]
        back: Back,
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Packing,
        /// RNC-FR-ERJA: the body starts at this byte.
        #[serde(default)]
        from: u64,
    },
    /// RNC-FR-PSWO: the service does not have what the request builds on.
    Whole {
        id: String,
    },
    /// The body holds the payload.
    Event {
        name: String,
        project: Option<String>,
        #[serde(default)]
        number: u64,
    },
    /// RNC-FR-GVSU: events up to this one were dropped.
    Resync {
        number: u64,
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
    pub fn ping() -> Self {
        Self::Ping { number: 0, heard: 0 }
    }

    /// RNC-FR-ZCFM: a secret does not enter the compressed stream. A request can
    /// hold one, so each request counts. A large body is packed by itself, or it
    /// does not get smaller.
    fn stays_out(&self, size: usize) -> bool {
        match self {
            Self::Hello { .. }
            | Self::Pair { .. }
            | Self::Unlock { .. }
            | Self::VaultKey { .. }
            | Self::Welcome { .. }
            | Self::Refused { .. }
            | Self::Request { .. }
            | Self::Rest { .. } => true,
            Self::Answer { base, .. } => base.is_some() || size > LARGE,
            _ => false,
        }
    }
}

pub type Parcel = (Message, Vec<u8>);

fn broken(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

fn whole(message: &Message, body: &[u8]) -> Vec<u8> {
    let head = serde_json::to_vec(message).unwrap_or_default();
    let mut bytes = Vec::with_capacity(4 + head.len() + body.len());
    bytes.extend_from_slice(&(head.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&head);
    bytes.extend_from_slice(body);
    bytes
}

/// RNC-FR-HELO: the most requests that the first message names. The laptop sends the
/// others whole, and the service knows them by their ids.
pub const MOST_KNOWN: usize = 500;

/// The message, also where a part of its body did not arrive.
fn unpack(mut bytes: Vec<u8>) -> io::Result<Parcel> {
    let size = bytes.get(..4).ok_or_else(|| broken("a message has no head"))?;
    let end = 4 + u32::from_be_bytes([size[0], size[1], size[2], size[3]]) as usize;
    let head = bytes.get(4..end).ok_or_else(|| broken("a message has no head"))?;
    // The text of the error can hold a part of the message.
    let message = serde_json::from_slice(head).map_err(|_| broken("a message is not known"))?;
    bytes.drain(..end);
    Ok((message, bytes))
}

#[cfg(test)]
mod tests;
