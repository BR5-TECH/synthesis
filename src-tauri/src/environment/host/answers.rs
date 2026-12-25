//! The answers that a laptop did not confirm yet (RNC-FR-ONCE), so a request that
//! comes again after a lost link does not run again.

use std::collections::HashMap;

use crate::environment::kept::Body;
use crate::environment::protocol::{Known, Packing, LARGE};

/// How long a large answer stays while its laptop is away. A small one stays until
/// the laptop confirms it, because a laptop can sleep for days.
const LARGE_KEPT_MS: u64 = 10 * 60_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub ok: bool,
    pub raw: bool,
    /// The body as it goes through the connection. Its bytes stay the same, so a
    /// transfer can go on in the middle (RNC-FR-ERJA).
    pub base: Packing,
    pub body: Body,
}

enum Kept {
    Running,
    Done(Answer, u64),
    /// It ran, and its answer is gone. The id stays, so it does not run again.
    Dropped,
}

/// What to do with a request.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    New,
    Running,
    Answered(Answer),
    /// It ran, and this says that its answer is gone.
    Dropped(Answer),
}

/// By laptop and request.
#[derive(Default)]
pub struct Answers(HashMap<(String, String), Kept>);

fn key(laptop: &str, id: &str) -> (String, String) {
    (laptop.to_string(), id.to_string())
}

fn dropped() -> Answer {
    let error = "environment_answer_dropped: The command ran, but its answer is not there any more. Look at the state before you do it again.";
    Answer {
        ok: false,
        raw: false,
        base: None,
        body: Body::new(serde_json::to_vec(error).unwrap_or_default()),
    }
}

impl Answers {
    /// Drop the large answers that no transfer moves (RNC-FR-ONCE). A laptop that
    /// is connected gets its answer now.
    pub fn sweep(&mut self, now: u64, is_connected: impl Fn(&str) -> bool) {
        for ((laptop, _), kept) in self.0.iter_mut() {
            if let Kept::Done(answer, at) = kept {
                let is_old = now.saturating_sub(*at) >= LARGE_KEPT_MS;
                if answer.body.len() > LARGE && is_old && !is_connected(laptop) {
                    *kept = Kept::Dropped;
                }
            }
        }
    }

    /// The laptop was there until now.
    pub fn left(&mut self, now: u64, laptop: &str) {
        for ((owner, _), kept) in self.0.iter_mut() {
            if let Kept::Done(_, at) = kept {
                if owner == laptop {
                    *at = now;
                }
            }
        }
    }

    /// Nobody will ask for these any more.
    pub fn forget(&mut self, laptop: &str, is_gone: impl Fn(&str) -> bool) {
        self.0.retain(|(owner, id), _| owner != laptop || !is_gone(id));
    }

    pub fn has(&self, laptop: &str, id: &str) -> bool {
        self.0.contains_key(&key(laptop, id))
    }

    /// What a laptop did not confirm yet.
    pub fn known(&self, laptop: &str) -> Vec<Known> {
        let own = self.0.keys().filter(|(owner, _)| owner == laptop);
        own.map(|(_, id)| Known { id: id.clone(), part: None }).collect()
    }

    /// A new request runs from now on.
    pub fn ask(&mut self, laptop: &str, id: &str) -> Asked {
        match self.0.get(&key(laptop, id)) {
            None => {
                self.0.insert(key(laptop, id), Kept::Running);
                Asked::New
            }
            Some(Kept::Running) => Asked::Running,
            Some(Kept::Done(answer, _)) => Asked::Answered(answer.clone()),
            Some(Kept::Dropped) => Asked::Dropped(dropped()),
        }
    }

    pub fn done(&mut self, now: u64, laptop: &str, id: &str, answer: Answer) {
        self.0.insert(key(laptop, id), Kept::Done(answer, now));
    }

    pub fn confirm(&mut self, laptop: &str, id: &str) {
        self.0.remove(&key(laptop, id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-ONCE, RNC-FR-LVHY: a request that comes again gets its answer, or
    // hears that the answer is gone. It never runs again. A transfer that moves is
    // not old.
    #[test]
    fn a_request_runs_one_time() {
        const DAYS: u64 = 3 * 24 * 60 * 60_000;
        for (size, age, connected, stays) in [
            (10, DAYS, false, true),
            (LARGE, LARGE_KEPT_MS, false, true),
            (LARGE + 1, LARGE_KEPT_MS - 1, false, true),
            (LARGE + 1, LARGE_KEPT_MS, false, false),
            (LARGE + 1, DAYS, true, true),
        ] {
            let mut answers = Answers::default();
            assert_eq!(answers.ask("one", "r"), Asked::New);
            answers.sweep(DAYS, |_| false);
            assert_eq!(answers.ask("one", "r"), Asked::Running);
            let answer =
                Answer { ok: true, raw: false, base: None, body: Body::new(vec![1; size]) };
            answers.done(0, "one", "r", answer.clone());
            answers.left(5, "one");
            let expected = if stays { Asked::Answered(answer) } else { Asked::Dropped(dropped()) };
            for _ in 0..2 {
                answers.sweep(5 + age, |_| connected);
                let again = answers.ask("one", "r");
                assert_eq!(again, expected, "{size} after {age}");
            }
            assert_eq!(answers.known("one"), [Known { id: "r".to_string(), part: None }]);
            assert_eq!(answers.ask("two", "r"), Asked::New, "the id of another laptop");
            answers.confirm("one", "r");
            assert!(!answers.has("one", "r"));
        }
        assert!(String::from_utf8(dropped().body.to_vec())
            .unwrap()
            .contains("environment_answer_dropped:"));
    }
}
