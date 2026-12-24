//! The end that sends (RNC-FR-STRM, RNC-FR-BQLE).

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::Notify;
use tokio::time::Instant;

use super::pace::Pace;
use super::pack::Packer;
use super::{whole, Message, FREE, HEARD, LARGE, LAST, PACKED, PART};
use crate::command_names::keeps_order;
use crate::environment::events::only_says_changed;

/// RNC-FR-GVSU.
const MOST_EVENTS: usize = 4 * 1024 * 1024;
/// A key press goes out before all else. A paste waits for its room.
const SMALL_INPUT: usize = 4 * 1024;
/// The turns of the other messages for one of the large ones.
const TURNS: u8 = 3;
/// RNC-FR-YTRN: the other side hears of each this many bytes.
const HEAR_EACH: u64 = 2 * 1024;

struct Sending {
    number: u32,
    bytes: Vec<u8>,
    sent: usize,
    plain: bool,
    since: Instant,
    event: Option<Event>,
}

#[derive(Clone, Copy)]
struct Event {
    number: u64,
    /// Of an event that says only that something changed: its name and its content.
    change: Option<(u64, u64)>,
}

/// The bytes of a connection, as the application sees them and on the network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub sent: u64,
    pub sent_packed: u64,
    pub received: u64,
    pub received_packed: u64,
}

#[derive(Clone, Copy)]
enum Lane {
    Signs,
    Input,
    Ordered,
    Large,
}

struct Lanes {
    /// The greeting and the signs of life.
    signs: VecDeque<Sending>,
    /// The commands that keep their order.
    input: VecDeque<Sending>,
    /// The other messages, which keep their order too.
    ordered: VecDeque<Sending>,
    /// The large requests and answers, which take turns.
    large: VecDeque<Sending>,
    next: u32,
    turn: u8,
    closed: bool,
    /// Both sides have the same build.
    fits: bool,
    pace: Pace,
    /// The last waiting change of each name (RNC-FR-GVSU).
    waiting_changes: HashMap<u64, u64>,
    event_bytes: usize,
    /// The bytes that arrived here, and those that the other side knows of.
    heard: u64,
    told: u64,
    heard_at: Instant,
    traffic: Traffic,
}

/// One frame before it is packed.
struct Part {
    flags: u8,
    number: u32,
    bytes: Vec<u8>,
    plain: bool,
}

/// The end that sends. A clone sends on the same connection. It also knows what
/// arrived, because both directions share the signs of life.
#[derive(Clone)]
pub struct Outbox {
    lanes: Arc<Mutex<Lanes>>,
    wake: Arc<Notify>,
}

impl Default for Outbox {
    fn default() -> Self {
        let lanes = Lanes {
            signs: VecDeque::new(),
            input: VecDeque::new(),
            ordered: VecDeque::new(),
            large: VecDeque::new(),
            next: 0,
            turn: 0,
            closed: false,
            fits: false,
            pace: Pace::default(),
            waiting_changes: HashMap::new(),
            event_bytes: 0,
            heard: 0,
            told: 0,
            heard_at: Instant::now(),
            traffic: Traffic::default(),
        };
        Self { lanes: Arc::new(Mutex::new(lanes)), wake: Arc::default() }
    }
}

fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

impl Lanes {
    fn number(&mut self) -> u32 {
        self.next = self.next.wrapping_add(1);
        self.next
    }

    fn sending(&mut self, message: &Message, bytes: Vec<u8>, size: usize) -> Sending {
        let event = match message {
            Message::Event { name, project, number } => {
                let body = &bytes[bytes.len() - size..];
                let change = only_says_changed(name).then(|| (hash((name, project)), hash(body)));
                Some(Event { number: *number, change })
            }
            _ => None,
        };
        Sending {
            number: self.number(),
            bytes,
            sent: 0,
            plain: message.stays_out(size),
            since: Instant::now(),
            event,
        }
    }

    /// RNC-FR-GVSU: the window reads its state again in place of these events.
    fn drop_events(&mut self) {
        let mut last = 0;
        self.ordered.retain(|sending| match sending.event {
            Some(event) if sending.sent == 0 => {
                last = last.max(event.number);
                false
            }
            _ => true,
        });
        self.waiting_changes.clear();
        self.event_bytes = 0;
        let resync = Message::Resync { number: last };
        let resync = self.sending(&resync, whole(&resync, &[]), 0);
        self.ordered.push_back(resync);
    }

    fn lane(&mut self, which: Lane) -> &mut VecDeque<Sending> {
        match which {
            Lane::Signs => &mut self.signs,
            Lane::Input => &mut self.input,
            Lane::Ordered => &mut self.ordered,
            Lane::Large => &mut self.large,
        }
    }

    /// The lane of the next part, and whether the part goes out with no room.
    fn next_lane(&mut self) -> Option<(Lane, bool)> {
        if !self.signs.is_empty() {
            return Some((Lane::Signs, true));
        }
        if self.input.front().is_some_and(|s| s.sent == 0 && s.bytes.len() <= SMALL_INPUT) {
            return Some((Lane::Input, true));
        }
        // What is left at the end goes out, because nobody says any more that it
        // arrived.
        if self.fits && !self.closed && !self.pace.has_room() {
            return None;
        }
        if !self.input.is_empty() {
            return Some((Lane::Input, false));
        }
        if self.large.is_empty() {
            return (!self.ordered.is_empty()).then_some((Lane::Ordered, false));
        }
        self.turn = (self.turn + 1) % (TURNS + 1);
        let is_large = self.turn == 0 || self.ordered.is_empty();
        Some((if is_large { Lane::Large } else { Lane::Ordered }, false))
    }

    fn part(&mut self) -> Option<Part> {
        if self.fits && self.heard - self.told >= HEAR_EACH {
            self.told = self.heard;
            let bytes = self.heard.to_be_bytes().to_vec();
            return Some(Part { flags: HEARD | FREE, number: 0, bytes, plain: true });
        }
        let most = if self.fits { self.pace.part() } else { PART };
        let (which, free) = self.next_lane()?;
        let mut sending = self.lane(which).pop_front()?;
        let end = (sending.sent + most).min(sending.bytes.len());
        let last = end == sending.bytes.len();
        let mut flags = if last { LAST } else { 0 };
        if free && self.fits {
            flags |= FREE;
        }
        let part = Part {
            flags,
            number: sending.number,
            bytes: sending.bytes[sending.sent..end].to_vec(),
            plain: sending.plain || !self.fits,
        };
        if let Some(event) = sending.event.take() {
            self.event_bytes = self.event_bytes.saturating_sub(sending.bytes.len());
            if let Some((name, content)) = event.change {
                if self.waiting_changes.get(&name) == Some(&content) {
                    self.waiting_changes.remove(&name);
                }
            }
        }
        sending.sent = end;
        match which {
            _ if last => {}
            // The large ones take turns. Another message goes on first.
            Lane::Large => self.large.push_back(sending),
            _ => self.lane(which).push_front(sending),
        }
        Some(part)
    }
}

impl Outbox {
    fn lanes(&self) -> MutexGuard<'_, Lanes> {
        self.lanes.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// RNC-FR-JQOW: from here on, both sides have the same build.
    pub fn fits(&self) {
        self.lanes().fits = true;
        self.wake.notify_one();
    }

    /// Whether the connection still takes messages.
    pub fn send(&self, message: Message, body: Vec<u8>) -> bool {
        // A large copy does not hold up the others.
        let bytes = whole(&message, &body);
        let mut lanes = self.lanes();
        if lanes.closed {
            return false;
        }
        let sending = lanes.sending(&message, bytes, body.len());
        if let Some(event) = sending.event {
            // An equal one before another state says nothing of the last state.
            if let Some((name, content)) = event.change {
                if lanes.waiting_changes.insert(name, content) == Some(content) {
                    return true;
                }
            }
            lanes.event_bytes += sending.bytes.len();
        }
        let is_large = sending.bytes.len() > LARGE;
        match &message {
            // The first messages have no other one before them.
            Message::Hello { .. }
            | Message::Pair { .. }
            | Message::Welcome { .. }
            | Message::Refused { .. }
            | Message::Ping { .. }
            | Message::Pong { .. } => lanes.signs.push_back(sending),
            Message::Request { cmd, .. } if keeps_order(cmd) => lanes.input.push_back(sending),
            Message::Request { .. } | Message::Rest { .. } | Message::Answer { .. } if is_large => {
                lanes.large.push_back(sending)
            }
            _ => lanes.ordered.push_back(sending),
        }
        if lanes.event_bytes > MOST_EVENTS {
            lanes.drop_events();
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

    /// RNC-FR-DWPX: how long the oldest message waits that did not start.
    pub fn waits(&self) -> Duration {
        let lanes = self.lanes();
        let oldest = |lane: &VecDeque<Sending>| {
            lane.iter().find(|sending| sending.sent == 0).map(|sending| sending.since.elapsed())
        };
        let waits = [&lanes.input, &lanes.ordered, &lanes.large].map(oldest);
        waits.into_iter().flatten().max().unwrap_or_default()
    }

    /// RNC-FR-DEAD: when the last byte came from the other side.
    pub fn heard_at(&self) -> Instant {
        self.lanes().heard_at
    }

    pub fn traffic(&self) -> Traffic {
        self.lanes().traffic
    }

    pub(super) fn note_bytes(&self, packed: usize) {
        let mut lanes = self.lanes();
        lanes.heard_at = Instant::now();
        lanes.traffic.received_packed += packed as u64;
    }

    /// A frame arrived whole. `counts` where it is one of those on their way.
    pub(super) fn note_frame(&self, bytes: usize, counts: Option<usize>) {
        let mut lanes = self.lanes();
        lanes.traffic.received += bytes as u64;
        lanes.heard += counts.unwrap_or_default() as u64;
        if lanes.fits && lanes.heard - lanes.told >= HEAR_EACH {
            drop(lanes);
            self.wake.notify_one();
        }
    }

    /// The other side has this many bytes.
    pub(super) fn note_heard(&self, total: u64) {
        self.lanes().pace.heard(total, Instant::now());
        self.wake.notify_one();
    }

    /// Write until the outbox is closed and empty, or the stream fails.
    pub async fn write_to(&self, mut stream: impl AsyncWrite + Unpin) -> io::Result<()> {
        let mut packer = None;
        loop {
            loop {
                let Some(mut part) = self.lanes().part() else { break };
                let size = part.bytes.len();
                if !part.plain {
                    let packer = match &mut packer {
                        Some(packer) => packer,
                        none => none.insert(Packer::new()?),
                    };
                    part.bytes = packer.pack(&part.bytes)?;
                    part.flags |= PACKED;
                }
                let mut frame = Vec::with_capacity(9 + part.bytes.len());
                frame.push(part.flags);
                frame.extend_from_slice(&part.number.to_be_bytes());
                frame.extend_from_slice(&(part.bytes.len() as u32).to_be_bytes());
                frame.extend_from_slice(&part.bytes);
                {
                    let mut lanes = self.lanes();
                    lanes.traffic.sent += size as u64;
                    lanes.traffic.sent_packed += frame.len() as u64;
                    // Also before both sides know that they fit, because the other one
                    // counts each frame from the first one on.
                    if part.flags & FREE == 0 {
                        lanes.pace.sent(frame.len(), Instant::now());
                    }
                }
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
