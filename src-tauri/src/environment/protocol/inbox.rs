//! The end that receives.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncRead, AsyncReadExt};

use super::pack::Unpacker;
use super::{
    broken, unpack, Outbox, Parcel, FREE, HEARD, LAST, MOST_BEFORE_GREETING, MOST_BYTES, MOST_OPEN,
    MOST_PACKED, PACKED, PART,
};

#[derive(Default)]
struct Open {
    messages: HashMap<u32, Vec<u8>>,
    /// Somebody took them, so nothing more arrives.
    over: bool,
}

/// RNC-FR-ERJA: the messages of a connection that did not arrive whole.
#[derive(Clone, Default)]
pub struct Partials(Arc<Mutex<Open>>);

impl Partials {
    fn with<T>(&self, act: impl FnOnce(&mut Open) -> T) -> T {
        act(&mut self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    /// Take them, and end the connection for its receiver.
    pub fn take(&self) -> Vec<Parcel> {
        let messages = self.with(|open| {
            open.over = true;
            std::mem::take(&mut open.messages)
        });
        messages.into_values().filter_map(|bytes| unpack(bytes).ok()).collect()
    }
}

pub struct Inbox<S> {
    stream: S,
    /// The other direction, which tells the other side what arrived.
    outbox: Outbox,
    open: Partials,
    most: usize,
    unpacker: Option<Unpacker>,
    /// Test seam: the flags of all frames.
    #[cfg(test)]
    flags: u8,
}

impl<S: AsyncRead + Unpin> Inbox<S> {
    /// The start of a connection, which takes small messages alone.
    pub fn new(stream: S, outbox: Outbox) -> Self {
        let open = Partials::default();
        Self {
            stream,
            outbox,
            open,
            most: MOST_BEFORE_GREETING,
            unpacker: None,
            #[cfg(test)]
            flags: 0,
        }
    }

    /// The other side is known now, so it can send what the application sends.
    pub fn trust(&mut self) {
        self.most = MOST_BYTES;
    }

    /// Whether a frame had a flag that an earlier build does not know.
    #[cfg(test)]
    pub fn saw_new_frames(&self) -> bool {
        self.flags & !LAST != 0
    }

    pub fn partials(&self) -> Partials {
        self.open.clone()
    }

    /// RNC-FR-DEAD: each byte is a sign of life, and not only a whole message.
    async fn fill(&mut self, bytes: &mut [u8]) -> io::Result<()> {
        let mut at = 0;
        while at < bytes.len() {
            let count = self.stream.read(&mut bytes[at..]).await?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.outbox.note_bytes(count);
            at += count;
        }
        Ok(())
    }

    /// The next message. It is not safe to drop this future half way.
    pub async fn receive(&mut self) -> io::Result<Parcel> {
        loop {
            let mut frame = [0u8; 9];
            self.fill(&mut frame).await?;
            let flags = frame[0];
            #[cfg(test)]
            {
                self.flags |= flags;
            }
            let number = u32::from_be_bytes([frame[1], frame[2], frame[3], frame[4]]);
            let count = u32::from_be_bytes([frame[5], frame[6], frame[7], frame[8]]) as usize;
            if count > if flags & PACKED == 0 { PART } else { MOST_PACKED } {
                return Err(broken("a part is too large"));
            }
            if flags & PACKED != 0 && self.most == MOST_BEFORE_GREETING {
                return Err(broken("a part is packed too early"));
            }
            let last = flags & LAST != 0;
            if count == 0 && !last {
                return Err(broken("a part is empty"));
            }
            let mut bytes = vec![0u8; count];
            self.fill(&mut bytes).await?;
            if flags & HEARD != 0 {
                let total = bytes.try_into().map_err(|_| broken("a count is not known"))?;
                self.outbox.note_heard(u64::from_be_bytes(total));
                continue;
            }
            if flags & PACKED != 0 {
                let unpacker = match &mut self.unpacker {
                    Some(unpacker) => unpacker,
                    none => none.insert(Unpacker::new()?),
                };
                bytes = unpacker.unpack(&bytes)?;
            }
            self.outbox.note_frame(bytes.len(), (flags & FREE == 0).then_some(9 + count));
            let most = self.most;
            let message = self.open.with(|open| {
                let held: usize = open.messages.values().map(Vec::len).sum();
                if held + bytes.len() > most || open.messages.len() > MOST_OPEN {
                    return Err(broken("a message is too large"));
                }
                if open.over {
                    return Err(broken("the connection is over"));
                }
                let message = open.messages.entry(number).or_default();
                message.extend_from_slice(&bytes);
                Ok(last.then(|| open.messages.remove(&number).unwrap_or_default()))
            })?;
            if let Some(message) = message {
                return unpack(message);
            }
        }
    }
}
