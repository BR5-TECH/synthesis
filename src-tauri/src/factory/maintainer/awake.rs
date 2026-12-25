//! MNT-FR-CEDX: the end of the last sleep of the machine. A turn makes no step
//! while the machine sleeps, so the time with no step counts from there.

use std::sync::{Mutex, PoisonError};

/// A longer time than this between two ticks of the timer is a sleep.
const GAP_MS: i64 = 5 * 60_000;

/// The ticks of the timer, in ms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Awake {
    last_tick: Option<i64>,
    since: Option<i64>,
}

impl Awake {
    pub(super) fn tick(&mut self, now: i64) {
        self.since = self.since(now);
        self.last_tick = Some(now);
    }

    /// The end of the last sleep. A look can come before the first tick after
    /// it, and the sleep then ends now.
    pub(super) fn since(&self, now: i64) -> Option<i64> {
        match self.last_tick {
            Some(last) if now - last > GAP_MS => Some(now),
            _ => self.since,
        }
    }
}

static AWAKE: Mutex<Awake> = Mutex::new(Awake { last_tick: None, since: None });

fn now_ms() -> Option<i64> {
    crate::statistics::time::parse_instant_ms(&crate::notes::now_rfc3339_millis())
}

/// The timer ticked.
pub(super) fn tick() {
    if let Some(now) = now_ms() {
        AWAKE.lock().unwrap_or_else(PoisonError::into_inner).tick(now);
    }
}

pub(super) fn since() -> Option<i64> {
    let now = now_ms()?;
    AWAKE.lock().unwrap_or_else(PoisonError::into_inner).since(now)
}
