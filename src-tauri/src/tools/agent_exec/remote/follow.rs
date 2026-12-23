//! Reading a turn session: the frames of the follow script, and the capture of
//! the two streams (REX-FR-LIVE, REX-FR-RCON).

use super::super::runtime::{CapturedStream, StreamCapture, StreamChannel, StreamObserver};
use crate::compute::shell::OutputSink;

/// One stream of the session, with what the run already holds of it.
pub(super) struct Followed {
    capture: StreamCapture,
    /// The bytes read from the session.
    pub read: u64,
    /// The end of the last whole line the observer received. A new connection
    /// reports lines from here on.
    pub delivered: u64,
}

impl Followed {
    pub(super) fn new(limit: usize, channel: StreamChannel, delivered: u64) -> Self {
        Self { capture: StreamCapture::new(limit, channel), read: 0, delivered }
    }

    /// Take `bytes`, which start at offset `self.read`.
    fn push(&mut self, bytes: &[u8], observer: Option<&dyn StreamObserver>) {
        let start = self.read;
        self.read += bytes.len() as u64;
        // What an earlier reader delivered is captured and not observed again.
        let seen =
            usize::try_from(self.delivered.saturating_sub(start)).unwrap_or(0).min(bytes.len());
        if seen > 0 {
            self.capture.push(&bytes[..seen], None);
        }
        let fresh = &bytes[seen..];
        if !fresh.is_empty() {
            self.capture.push(fresh, observer);
            if let Some(last) = fresh.iter().rposition(|b| *b == b'\n') {
                self.delivered = start + (seen + last + 1) as u64;
            }
        }
    }

    pub(super) fn finish(self, observer: Option<&dyn StreamObserver>) -> CapturedStream {
        self.capture.finish(observer)
    }
}

/// How the session ended, as the follow script says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SessionEnd {
    Exit(i32),
    /// The session and its exit status are gone, such as after a reboot.
    Gone,
}

/// The parser of the frames. It keeps a part of a frame for the next chunk.
pub(super) struct Frames<'a> {
    pub out: &'a mut Followed,
    pub err: &'a mut Followed,
    pub observer: Option<&'a dyn StreamObserver>,
    pub buffer: Vec<u8>,
    /// The stream and the bytes still due of the frame being read.
    pub due: Option<(bool, usize)>,
    pub end: Option<SessionEnd>,
}

impl<'a> Frames<'a> {
    pub(super) fn new(
        out: &'a mut Followed,
        err: &'a mut Followed,
        observer: Option<&'a dyn StreamObserver>,
    ) -> Self {
        Self { out, err, observer, buffer: Vec::new(), due: None, end: None }
    }

    fn parse(&mut self) {
        loop {
            if let Some((is_err, due)) = self.due {
                let take = due.min(self.buffer.len());
                if take == 0 {
                    return;
                }
                let bytes: Vec<u8> = self.buffer.drain(..take).collect();
                let stream = if is_err { &mut *self.err } else { &mut *self.out };
                stream.push(&bytes, self.observer);
                self.due = (due > take).then_some((is_err, due - take));
                continue;
            }
            let Some(at) = self.buffer.iter().position(|b| *b == b'\n') else {
                return;
            };
            let line: Vec<u8> = self.buffer.drain(..=at).collect();
            let line = String::from_utf8_lossy(&line[..at]).into_owned();
            let mut words = line.split_whitespace();
            match (words.next(), words.next().and_then(|n| n.parse::<i64>().ok())) {
                (Some("out"), Some(count)) => self.due = Some((false, count.max(0) as usize)),
                (Some("err"), Some(count)) => self.due = Some((true, count.max(0) as usize)),
                (Some("exit"), Some(code)) => self.end = Some(SessionEnd::Exit(code as i32)),
                (Some("gone"), _) => self.end = Some(SessionEnd::Gone),
                _ => {}
            }
        }
    }
}

impl OutputSink for Frames<'_> {
    fn stdout(&mut self, chunk: &[u8]) {
        self.buffer.extend_from_slice(chunk);
        self.parse();
    }

    fn stderr(&mut self, _chunk: &[u8]) {}
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl StreamObserver for Lines {
        fn line(&self, _channel: StreamChannel, bytes: &[u8], _whole: bool) {
            if !bytes.is_empty() {
                self.0.lock().unwrap().push(String::from_utf8_lossy(bytes).into_owned());
            }
        }
    }

    // REX-FR-LIVE: a frame split over chunks is read whole, and a new reader
    // captures every byte but reports no line the run already holds.
    #[test]
    fn frames_are_read_and_delivered_lines_are_not_repeated() {
        let lines = Lines::default();
        let mut out = Followed::new(1024, StreamChannel::Stdout, 4);
        let mut err = Followed::new(1024, StreamChannel::Stderr, 0);
        let mut frames = Frames::new(&mut out, &mut err, Some(&lines));
        for chunk in ["out 1", "0\none\ntwo\nth", "err 2\ne\npi", "ng\nexit 0\n"] {
            frames.stdout(chunk.as_bytes());
        }
        assert_eq!(frames.end, Some(SessionEnd::Exit(0)));
        assert_eq!(out.delivered, 8);
        assert_eq!(out.finish(Some(&lines)).bytes, b"one\ntwo\nth");
        assert_eq!(*lines.0.lock().unwrap(), ["two", "e", "th"]);
    }
}
