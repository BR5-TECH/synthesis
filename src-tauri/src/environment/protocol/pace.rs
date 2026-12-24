//! How many bytes can be on their way (RNC-FR-YTRN).
//!
//! The network, SSH, and the operating system each take what they get into their
//! buffers. On a slow network a key press then waits for all of it. So the
//! sender looks at the delay: while it stays near its lowest value the buffers
//! are empty, and more bytes can go. The time comes in, so the rules are tested
//! with no clock.

use std::collections::VecDeque;
use std::time::Duration;

use tokio::time::Instant;

const LEAST: usize = 16 * 1024;
const START: usize = 16 * 1024;
const MOST: usize = 8 * 1024 * 1024;
/// The wait in the buffers that is accepted.
const EXTRA: Duration = Duration::from_millis(100);
/// A path can get a longer way, so an old lowest value is forgotten.
const LOWEST_KEPT: Duration = Duration::from_secs(15);
/// A small part, so that another message comes to its turn soon.
const SMALL_PART: usize = 4 * 1024;

#[derive(Debug)]
pub struct Pace {
    window: usize,
    sent: u64,
    heard: u64,
    /// The end of each frame that is on its way, and when it went out.
    marks: VecDeque<(u64, Instant)>,
    /// The lowest delay of this period and of the one before.
    lowest: [Option<Duration>; 2],
    period: Option<Instant>,
    /// The delay did not grow yet.
    starts: bool,
    /// The window was made smaller for what went out before this byte.
    rests_to: u64,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            window: START,
            sent: 0,
            heard: 0,
            marks: VecDeque::new(),
            lowest: [None, None],
            period: None,
            starts: true,
            rests_to: 0,
        }
    }
}

impl Pace {
    pub fn has_room(&self) -> bool {
        self.sent - self.heard < self.window as u64
    }

    /// The size of a part of a message.
    pub fn part(&self) -> usize {
        (self.window / 4).clamp(SMALL_PART, super::PART)
    }

    pub fn sent(&mut self, bytes: usize, now: Instant) {
        self.sent += bytes as u64;
        self.marks.push_back((self.sent, now));
    }

    /// The other side has `total` bytes of this connection.
    pub fn heard(&mut self, total: u64, now: Instant) {
        // A count that is too high must not stop the sender for ever.
        let total = total.min(self.sent);
        if total <= self.heard {
            return;
        }
        let was_full = self.sent - self.heard >= self.window as u64 / 2;
        let arrived = (total - self.heard) as usize;
        self.heard = total;
        let mut left = None;
        while self.marks.front().is_some_and(|(end, _)| *end <= total) {
            left = self.marks.pop_front().map(|(_, at)| at);
        }
        let Some(left) = left else { return };
        let delay = now.saturating_duration_since(left);
        let waited = delay.saturating_sub(self.lowest(delay, now));
        if waited > EXTRA {
            self.starts = false;
            if total > self.rests_to {
                // What fits on the way with the wait that is accepted.
                let way = delay - waited + EXTRA;
                let fits = self.window as f64 * way.as_secs_f64() / delay.as_secs_f64();
                self.window = (fits as usize).clamp(LEAST, self.window.max(LEAST));
                self.rests_to = self.sent;
            }
        } else if was_full {
            let more = match self.starts {
                true => arrived / 2,
                false => (SMALL_PART * arrived / self.window).max(1),
            };
            self.window = (self.window + more).min(MOST);
        }
    }

    fn lowest(&mut self, delay: Duration, now: Instant) -> Duration {
        let period = *self.period.get_or_insert(now);
        if now.saturating_duration_since(period) >= LOWEST_KEPT {
            self.period = Some(now);
            self.lowest = [None, self.lowest[0]];
        }
        let current = self.lowest[0].map_or(delay, |lowest| lowest.min(delay));
        self.lowest[0] = Some(current);
        self.lowest[1].map_or(current, |before| before.min(current))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Send as much as the pace allows for `seconds` through a network with this
    /// rate and delay. Gives the bytes that arrived and the longest wait of a
    /// byte in the buffers in the second half of the time.
    fn run(pace: &mut Pace, rate: u64, delay: Duration, seconds: u64) -> (u64, Duration) {
        let begin = Instant::now();
        let end = begin + Duration::from_secs(seconds);
        let (mut now, mut free, mut arrived) = (begin, begin, 0);
        let mut acks: VecDeque<(Instant, u64)> = VecDeque::new();
        let mut longest = Duration::ZERO;
        while now < end {
            while pace.has_room() {
                let part = pace.part();
                pace.sent(part, now);
                let starts = free.max(now);
                if now > begin + Duration::from_secs(seconds / 2) {
                    longest = longest.max(starts - now);
                }
                free = starts + Duration::from_micros(part as u64 * 1_000_000 / rate);
                acks.push_back((free + delay, pace.sent));
            }
            let (at, total) = acks.pop_front().unwrap();
            now = at;
            arrived += total - pace.heard;
            pace.heard(total, now);
        }
        (arrived, longest)
    }

    // RNC-FR-YTRN: a fast network and a slow one are both used, and the buffers
    // stay almost empty. Also where the network changes under a connection.
    #[test]
    fn the_network_is_used_and_its_buffers_stay_empty() {
        let mut moves = Pace::default();
        for (name, rate, delay, is_new, least_used) in [
            ("weak cellular", 50_000, 400, true, 0.85),
            ("4G", 1_000_000, 100, true, 0.7),
            ("home", 5_000_000, 20, true, 0.6),
            ("LAN", 100_000_000, 1, true, 0.3),
            ("starts at home", 5_000_000, 20, false, 0.6),
            ("goes to weak cellular", 50_000, 400, false, 0.8),
            ("comes back", 5_000_000, 20, false, 0.4),
        ] {
            let mut fresh = Pace::default();
            let pace = if is_new {
                &mut fresh
            } else {
                // What was on its way is lost in this model.
                moves.heard = moves.sent;
                moves.marks.clear();
                &mut moves
            };
            let (arrived, longest) = run(pace, rate, Duration::from_millis(delay), 60);
            let used = arrived as f64 / (rate * 60) as f64;
            assert!(used > least_used, "{name}: {used:.2} of the network");
            assert!(longest < Duration::from_millis(600), "{name}: a wait of {longest:?}");
        }
    }
}
