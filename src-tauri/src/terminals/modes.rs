//! The terminal modes of output that the history dropped (TRS-FR-KKZU).
//!
//! A program such as Claude Code turns on mouse reporting, bracketed paste
//! and the alternate screen once, at its start. When the history drops those
//! bytes, a terminal made again from the history does not get the modes. This
//! scanner reads each dropped byte in order and keeps the modes, so that the
//! history can start with the sequences that set them again.

/// The longest control sequence that the scanner reads. A longer one is not a
/// mode change, and the scanner ignores it.
const MAX_SEQUENCE_BYTES: usize = 64;

const ESC: u8 = 0x1b;
const CAN: u8 = 0x18;
const SUB: u8 = 0x1a;

/// The independent DEC private modes, with their power-on defaults.
const FLAG_MODES: [(u16, bool); 5] =
    [(1, false), (7, true), (25, true), (1004, false), (2004, false)];

/// The DEC private modes of which at most one is on. A set selects the mode,
/// and a reset of any one of them turns the group off, as the terminal does.
const MOUSE_EVENT_MODES: [u16; 3] = [1000, 1002, 1003];
const MOUSE_FORMAT_MODES: [u16; 3] = [1005, 1006, 1015];
const SGR_PIXELS_MODE: u16 = 1016;
const ALT_SCREEN_MODES: [u16; 3] = [47, 1047, 1049];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Parse {
    Ground,
    Escape,
    Csi,
}

/// TRS-FR-KKZU: the modes that a stream of output set, read one byte at a time.
#[derive(Debug, Clone)]
pub struct ModeTracker {
    parse: Parse,
    sequence: Vec<u8>,
    flags: [bool; FLAG_MODES.len()],
    mouse_event: Option<u16>,
    mouse_format: Option<u16>,
    alt_screen: Option<u16>,
    keypad: bool,
}

impl Default for ModeTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl ModeTracker {
    pub fn new() -> Self {
        Self {
            parse: Parse::Ground,
            sequence: Vec::new(),
            flags: FLAG_MODES.map(|(_, default)| default),
            mouse_event: None,
            mouse_format: None,
            alt_screen: None,
            keypad: false,
        }
    }

    /// TRS-FR-KKZU: `ESC c` sets every mode to its default.
    fn reset_modes(&mut self) {
        let parse = self.parse;
        *self = Self::new();
        self.parse = parse;
    }

    /// Reads the bytes in order.
    pub fn feed<'a>(&mut self, bytes: impl IntoIterator<Item = &'a u8>) {
        for byte in bytes {
            self.step(*byte);
        }
    }

    fn step(&mut self, byte: u8) {
        if byte == CAN || byte == SUB {
            self.parse = Parse::Ground;
            return;
        }
        if byte == ESC {
            self.parse = Parse::Escape;
            return;
        }
        match self.parse {
            Parse::Ground => {}
            Parse::Escape => {
                self.parse = Parse::Ground;
                match byte {
                    b'[' => {
                        self.sequence.clear();
                        self.parse = Parse::Csi;
                    }
                    b'c' => self.reset_modes(),
                    b'=' => self.keypad = true,
                    b'>' => self.keypad = false,
                    _ => {}
                }
            }
            Parse::Csi => {
                if (0x40..=0x7e).contains(&byte) {
                    self.parse = Parse::Ground;
                    if byte == b'h' || byte == b'l' {
                        self.apply_private_modes(byte == b'h');
                    }
                } else if byte < 0x20 {
                    // A C0 control inside a sequence runs and the sequence
                    // goes on, as a terminal does.
                } else if self.sequence.len() >= MAX_SEQUENCE_BYTES
                    || !(0x20..=0x3f).contains(&byte)
                {
                    self.parse = Parse::Ground;
                } else {
                    self.sequence.push(byte);
                }
            }
        }
    }

    /// Applies `CSI ? Pm h` or `CSI ? Pm l`. Any other sequence changes nothing.
    fn apply_private_modes(&mut self, set: bool) {
        let Some(params) = self.sequence.strip_prefix(b"?") else { return };
        if !params.iter().all(|b| b.is_ascii_digit() || *b == b';') {
            return;
        }
        let params = String::from_utf8_lossy(params).into_owned();
        for mode in params.split(';').filter_map(|p| p.parse::<u16>().ok()) {
            self.apply(mode, set);
        }
    }

    fn apply(&mut self, mode: u16, set: bool) {
        if let Some(at) = FLAG_MODES.iter().position(|(m, _)| *m == mode) {
            self.flags[at] = set;
        } else if MOUSE_EVENT_MODES.contains(&mode) {
            self.mouse_event = set.then_some(mode);
        } else if MOUSE_FORMAT_MODES.contains(&mode) || mode == SGR_PIXELS_MODE {
            self.mouse_format = set.then_some(mode);
        } else if ALT_SCREEN_MODES.contains(&mode) {
            self.alt_screen = set.then_some(mode);
        }
    }

    /// TRS-FR-KKZU: the sequences that set each kept mode that is not at its
    /// default. The alternate screen comes first, so the other modes apply to
    /// the screen that the history then draws on.
    pub fn preamble(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut private = |mode: u16, set: bool| {
            out.extend_from_slice(
                format!("\x1b[?{mode}{}", if set { 'h' } else { 'l' }).as_bytes(),
            );
        };
        if let Some(mode) = self.alt_screen {
            private(mode, true);
        }
        for (at, (mode, default)) in FLAG_MODES.iter().enumerate() {
            if self.flags[at] != *default {
                private(*mode, self.flags[at]);
            }
        }
        if let Some(mode) = self.mouse_event {
            private(mode, true);
        }
        if let Some(mode) = self.mouse_format {
            private(mode, true);
        }
        if self.keypad {
            out.extend_from_slice(b"\x1b=");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracked(stream: &[u8]) -> ModeTracker {
        let mut tracker = ModeTracker::new();
        tracker.feed(stream);
        tracker
    }

    // TRS-FR-KKZU: output that sets no mode gives no preamble.
    #[test]
    fn plain_output_gives_no_preamble() {
        assert!(tracked(b"hello\r\n\x1b[31mred\x1b[0m\x1b[2J\x1b[H").preamble().is_empty());
    }

    // TRS-FR-KKZU: the modes that Claude Code sets at its start are kept.
    #[test]
    fn keeps_mouse_reporting_bracketed_paste_and_alt_screen() {
        let tracker = tracked(b"\x1b[?1049h\x1b[?1000h\x1b[?1006h\x1b[?2004h\x1b[?25l");
        assert_eq!(
            tracker.preamble(),
            b"\x1b[?1049h\x1b[?25l\x1b[?2004h\x1b[?1000h\x1b[?1006h".to_vec()
        );
    }

    // TRS-FR-KKZU: one sequence can set several modes.
    #[test]
    fn reads_several_modes_in_one_sequence() {
        let tracker = tracked(b"\x1b[?1002;1006;2004h");
        assert_eq!(tracker.preamble(), b"\x1b[?2004h\x1b[?1002h\x1b[?1006h".to_vec());
    }

    // TRS-FR-KKZU: a reset turns a mode off again.
    #[test]
    fn a_reset_turns_a_mode_off() {
        let tracker =
            tracked(b"\x1b[?1049h\x1b[?1003h\x1b[?2004h\x1b[?2004l\x1b[?1003l\x1b[?1049l");
        assert!(tracker.preamble().is_empty());
    }

    // TRS-FR-KKZU: the last mouse mode that was set is the one kept.
    #[test]
    fn the_last_mouse_mode_wins() {
        let tracker = tracked(b"\x1b[?1000h\x1b[?1003h");
        assert_eq!(tracker.preamble(), b"\x1b[?1003h".to_vec());
    }

    // TRS-FR-KKZU: a sequence split between two reads is still read.
    #[test]
    fn reads_a_sequence_split_between_reads() {
        let mut tracker = ModeTracker::new();
        tracker.feed(b"text\x1b[?10");
        tracker.feed(b"00h more");
        assert_eq!(tracker.preamble(), b"\x1b[?1000h".to_vec());
    }

    // TRS-FR-KKZU: a control byte inside a sequence does not end it.
    #[test]
    fn a_control_byte_inside_a_sequence_does_not_end_it() {
        assert_eq!(tracked(b"\x1b[?10\r00h").preamble(), b"\x1b[?1000h".to_vec());
    }

    // TRS-FR-KKZU: `ESC c` sets every mode to its default.
    #[test]
    fn a_full_reset_clears_the_modes() {
        let tracker = tracked(b"\x1b[?1000h\x1b[?2004h\x1b=\x1bc");
        assert!(tracker.preamble().is_empty());
    }

    // TRS-FR-KKZU: the keypad mode is kept, and `ESC >` turns it off.
    #[test]
    fn keeps_the_keypad_mode() {
        assert_eq!(tracked(b"\x1b=").preamble(), b"\x1b=".to_vec());
        assert!(tracked(b"\x1b=\x1b>").preamble().is_empty());
    }

    // TRS-FR-KKZU: a sequence that is not a private mode change, or that a
    // cancel ends, changes nothing.
    #[test]
    fn ignores_other_and_cancelled_sequences() {
        let tracker = tracked(b"\x1b[1000h\x1b[?1000\x18h\x1b[?1000$p\x1b[>1u\x1b[?12;h");
        assert!(tracker.preamble().is_empty());
    }

    // TRS-FR-KKZU: a mode that is off by default and a mode that is on by
    // default both show where they differ from the default.
    #[test]
    fn writes_modes_that_differ_from_their_default() {
        let tracker = tracked(b"\x1b[?7l\x1b[?1h");
        assert_eq!(tracker.preamble(), b"\x1b[?1h\x1b[?7l".to_vec());
    }
}
