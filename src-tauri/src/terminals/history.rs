//! The output history of one terminal session (TRS-FR-IZWM, TRS-FR-BWVT).
//!
//! The history holds every byte the process wrote, in order, up to a cap. It
//! lives in memory only. When new output passes the cap, the oldest bytes go
//! first, up to the start of a line where the dropped range holds a line break.
//! The history keeps the terminal modes of the bytes it drops (TRS-FR-KKZU).

use std::collections::VecDeque;

use super::modes::ModeTracker;

/// TRS-FR-IZWM: the cap of one session's history.
pub const HISTORY_CAP_BYTES: usize = 4 * 1024 * 1024;

/// How far past a cut the history looks for the end of the line it falls in.
const LINE_SEARCH_BYTES: usize = 64 * 1024;

/// The output history of one session.
#[derive(Debug)]
pub struct History {
    bytes: VecDeque<u8>,
    cap: usize,
    /// TRS-FR-VQNB: the position after the last byte.
    end: u64,
    /// TRS-FR-KKZU: the modes of every byte that the history dropped.
    dropped: ModeTracker,
}

impl History {
    pub fn new() -> Self {
        // A session that is restored has the id of the earlier one. So a position
        // of that one must not fit here by chance. A number of the page holds it.
        let mut start = [0u8; 8];
        let _ = getrandom::fill(&mut start[..6]);
        Self { end: u64::from_le_bytes(start), ..Self::with_cap(HISTORY_CAP_BYTES) }
    }

    pub fn with_cap(cap: usize) -> Self {
        Self { bytes: VecDeque::new(), cap: cap.max(1), end: 0, dropped: ModeTracker::new() }
    }

    /// Adds output to the end, and drops the oldest bytes when the cap is passed.
    pub fn push(&mut self, data: &[u8]) {
        self.end += data.len() as u64;
        if data.len() >= self.cap {
            let start = data.len() - self.cap;
            let mut tail = &data[start..];
            // The tail starts on a line where the byte before it ends one.
            if start > 0 && data[start - 1] != b'\n' {
                let window = &tail[..tail.len().min(LINE_SEARCH_BYTES)];
                if let Some(at) = window.iter().position(|b| *b == b'\n') {
                    tail = &tail[at + 1..];
                }
            }
            self.dropped.feed(&self.bytes);
            self.dropped.feed(&data[..data.len() - tail.len()]);
            self.bytes.clear();
            self.bytes.extend(tail);
            return;
        }
        self.bytes.extend(data);
        if self.bytes.len() > self.cap {
            let excess = self.bytes.len() - self.cap;
            self.trim_to_line_start(excess);
        }
    }

    /// Drops `at_least` bytes from the front, and then the rest of the line
    /// that the cut falls in, where that line ends in the next
    /// `LINE_SEARCH_BYTES`. The history then starts on a line boundary.
    fn trim_to_line_start(&mut self, at_least: usize) {
        let cut = self.cut_at_line(at_least);
        if cut > 0 {
            let cut = cut.min(self.bytes.len());
            self.dropped.feed(self.bytes.range(..cut));
            self.bytes.drain(..cut);
        }
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// A copy of the whole history, for an attach (TRS-FR-HIIK). It starts
    /// with the sequences that set the modes of the dropped bytes (TRS-FR-KKZU).
    pub fn snapshot(&self) -> Vec<u8> {
        self.from(0, &self.dropped)
    }

    /// The bytes from `start` on, after the sequences of `modes`.
    fn from(&self, start: usize, modes: &ModeTracker) -> Vec<u8> {
        let mut out = modes.preamble();
        out.extend(self.bytes.range(start..));
        out
    }

    /// TRS-FR-VQNB: the position of the output at the end of the history.
    pub fn position(&self) -> u64 {
        self.end
    }

    /// TRS-FR-VQNB: the output after a position. `None` where the history does not
    /// hold all of it.
    pub fn after(&self, position: u64) -> Option<Vec<u8>> {
        let new = usize::try_from(self.end.checked_sub(position)?).ok()?;
        let start = self.bytes.len().checked_sub(new)?;
        Some(self.bytes.range(start..).copied().collect())
    }

    /// TRS-FR-MOLC: at most the last `most` bytes, from the start of a line where one
    /// is near.
    pub fn last(&self, most: usize) -> Vec<u8> {
        let cut = self.cut_at_line(self.bytes.len().saturating_sub(most));
        let mut modes = self.dropped.clone();
        modes.feed(self.bytes.range(..cut));
        self.from(cut, &modes)
    }

    /// The start of the next line after `at_least` bytes, or `at_least` where no line
    /// ends in the next `LINE_SEARCH_BYTES`.
    fn cut_at_line(&self, at_least: usize) -> usize {
        let from = at_least.saturating_sub(1);
        let to = (at_least + LINE_SEARCH_BYTES).min(self.bytes.len());
        if at_least == 0 || from >= to {
            return at_least;
        }
        let next = self.bytes.range(from..to).position(|b| *b == b'\n');
        next.map_or(at_least, |next| (from + next + 1).max(at_least))
    }

    /// TRS-FR-NULR, TRS-FR-CXSV: the history is dropped.
    pub fn clear(&mut self) {
        self.bytes = VecDeque::new();
        self.dropped = ModeTracker::new();
    }
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TRS-FR-IZWM: output under the cap is kept whole and in order.
    #[test]
    fn keeps_every_byte_under_the_cap() {
        let mut history = History::with_cap(64);
        history.push(b"hello ");
        history.push(b"world\n");
        assert_eq!(history.snapshot(), b"hello world\n");
        assert_eq!(history.len(), 12);
    }

    // TRS-FR-VQNB, TRS-FR-MOLC: a tab gets what it does not have, or the last lines
    // with the modes of what is left out.
    #[test]
    fn gives_the_part_that_a_tab_asks_for() {
        let mut history = History::with_cap(24);
        history.push(b"\x1b[?2004hline-1\nline-2\nline-3\n");
        assert_eq!(history.position(), 29);
        for (after, expected) in
            [(29, Some(&b""[..])), (22, Some(b"line-3\n")), (8, None), (30, None)]
        {
            assert_eq!(history.after(after).as_deref(), expected, "{after}");
        }
        assert_eq!(history.last(10), b"\x1b[?2004hline-3\n");
        assert_eq!(history.last(1000), history.snapshot());
    }

    // TRS-FR-IZWM: past the cap, the oldest bytes go first, up to a line start.
    #[test]
    fn drops_the_oldest_lines_first() {
        let mut history = History::with_cap(16);
        history.push(b"line-1\nline-2\n");
        history.push(b"line-3\n");
        let kept = history.snapshot();
        assert!(kept.len() <= 16);
        assert_eq!(kept, b"line-2\nline-3\n");
    }

    // TRS-FR-IZWM: with no line break near the cut, the cut is exact.
    #[test]
    fn cuts_exactly_where_no_line_break_is_near() {
        let mut history = History::with_cap(8);
        history.push(b"abcdefgh");
        history.push(b"ij");
        assert_eq!(history.snapshot(), b"cdefghij");
    }

    // TRS-FR-IZWM: one write larger than the cap keeps its tail.
    #[test]
    fn a_write_larger_than_the_cap_keeps_its_tail() {
        let mut history = History::with_cap(4);
        history.push(b"0123456789");
        assert_eq!(history.snapshot(), b"6789");
    }

    // TRS-FR-IZWM: a large write keeps the whole lines of its tail, and a
    // write of exactly the cap is kept whole.
    #[test]
    fn a_large_write_keeps_whole_lines() {
        let mut history = History::with_cap(5);
        history.push(b"aaaa\nbbbb\n");
        assert_eq!(history.snapshot(), b"bbbb\n");
        let mut exact = History::with_cap(5);
        exact.push(b"abcd\n");
        assert_eq!(exact.snapshot(), b"abcd\n");
        let mut cut = History::with_cap(6);
        cut.push(b"xxaaaa\nbb");
        assert_eq!(cut.snapshot(), b"bb");
    }

    // TRS-FR-IZWM: the default cap is 4 MiB.
    #[test]
    fn the_default_cap_is_four_mebibytes() {
        let mut history = History::new();
        let chunk = vec![b'x'; 1024 * 1024];
        for _ in 0..5 {
            history.push(&chunk);
        }
        assert_eq!(history.len(), HISTORY_CAP_BYTES);
    }

    // TRS-FR-KKZU, TRS-FR-HIIK: the modes that a program set before the cut
    // start the history, and the kept bytes follow them.
    #[test]
    fn modes_of_dropped_lines_start_the_snapshot() {
        let mut history = History::with_cap(16);
        history.push(b"\x1b[?1000h\x1b[?2004h\n");
        history.push(b"line-1\nline-2\n");
        assert_eq!(history.snapshot(), b"\x1b[?2004h\x1b[?1000hline-1\nline-2\n".to_vec());
        assert_eq!(history.len(), 14);
    }

    // TRS-FR-KKZU: a mode that was set and reset before the cut is not kept,
    // and a mode set in the kept bytes is not written twice.
    #[test]
    fn modes_reset_before_the_cut_are_not_kept() {
        let mut history = History::with_cap(14);
        history.push(b"\x1b[?1049h\n\x1b[?1049l\n");
        history.push(b"aaaa\n\x1b[?1000h\n");
        assert_eq!(history.snapshot(), b"aaaa\n\x1b[?1000h\n".to_vec());
    }

    // TRS-FR-KKZU: one write larger than the cap keeps the modes of the part
    // of it that the history drops, and of the history before it.
    #[test]
    fn a_large_write_keeps_the_modes_it_drops() {
        let mut history = History::with_cap(8);
        history.push(b"\x1b[?1049h\n");
        history.push(b"\x1b[?1006h\x1b[?1002h\nabcdefgh");
        assert_eq!(history.snapshot(), b"\x1b[?1049h\x1b[?1002h\x1b[?1006habcdefgh".to_vec());
    }

    // TRS-FR-KKZU: a mode sequence that a cut splits is read once the rest of
    // it is dropped too.
    #[test]
    fn a_mode_split_by_a_cut_is_read_when_the_rest_drops() {
        let mut history = History::with_cap(4);
        history.push(b"\x1b[?2004h");
        // No line break near the cut: the cut falls inside the sequence.
        assert_eq!(history.snapshot(), b"004h".to_vec());
        history.push(b"wxyz");
        assert_eq!(history.snapshot(), b"\x1b[?2004hwxyz".to_vec());
    }

    // TRS-FR-NULR: a cleared history is empty.
    #[test]
    fn clear_drops_everything() {
        let mut history = History::with_cap(32);
        history.push(b"\x1b[?1000h\nabc");
        history.push(b"defghijklmnopqrstuvwxyz0123456789");
        history.clear();
        assert!(history.is_empty());
        // TRS-FR-KKZU: the kept modes go with the history.
        assert!(history.snapshot().is_empty());
    }
}
