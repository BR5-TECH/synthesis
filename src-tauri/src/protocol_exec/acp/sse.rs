//! A server-sent events reader for the `acp_http` transport (EAP-FR-ZHNE).
//!
//! Bytes go in as they arrive; whole events come out. An event is the `data`
//! lines up to a blank line, joined with a line break. Comments, `event`,
//! `id`, and `retry` lines are read and dropped.

/// The longest event the reader holds, in bytes. A stream that sends more
/// without a blank line is not an ACP stream.
pub const MAX_EVENT_BYTES: usize = 16 * 1024 * 1024;

/// An event grew past [`MAX_EVENT_BYTES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventTooLarge;

#[derive(Default)]
pub struct SseParser {
    pending: Vec<u8>,
    data: Vec<String>,
    held: usize,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Take one chunk. Returns the data of every event the chunk completed,
    /// or `Err` where one event grew past [`MAX_EVENT_BYTES`].
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<String>, EventTooLarge> {
        self.pending.extend_from_slice(chunk);
        let mut events = Vec::new();
        while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
            let mut line: Vec<u8> = self.pending.drain(..=end).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            let line = String::from_utf8_lossy(&line).into_owned();
            if line.is_empty() {
                if !self.data.is_empty() {
                    events.push(self.data.join("\n"));
                    self.data.clear();
                    self.held = 0;
                }
                continue;
            }
            if line.starts_with(':') {
                continue;
            }
            let (field, value) = match line.split_once(':') {
                Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
                None => (line.as_str(), ""),
            };
            if field == "data" {
                self.held += value.len();
                self.data.push(value.to_string());
            }
        }
        if self.held + self.pending.len() > MAX_EVENT_BYTES {
            return Err(EventTooLarge);
        }
        Ok(events)
    }
}
