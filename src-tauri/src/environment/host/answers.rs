//! The answers that a laptop did not confirm yet (RNC-FR-ONCE), so a request that
//! comes again after a lost link does not run again.

use std::collections::HashMap;

/// How long a large answer stays. A small one stays until the laptop confirms it,
/// because a laptop can sleep for days.
const LARGE_KEPT_MS: u64 = 10 * 60_000;
const SMALL: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub ok: bool,
    pub raw: bool,
    pub body: Vec<u8>,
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
}

/// By laptop and request.
#[derive(Default)]
pub struct Answers(HashMap<(String, String), Kept>);

fn key(laptop: &str, id: &str) -> (String, String) {
    (laptop.to_string(), id.to_string())
}

fn dropped() -> Answer {
    let error = "environment_answer_dropped: The command ran, but its answer is not there any more. Look at the state before you do it again.";
    Answer { ok: false, raw: false, body: serde_json::to_vec(error).unwrap_or_default() }
}

impl Answers {
    /// A new request runs from now on.
    pub fn ask(&mut self, now: u64, laptop: &str, id: &str) -> Asked {
        for kept in self.0.values_mut() {
            if let Kept::Done(answer, at) = kept {
                if answer.body.len() > SMALL && now.saturating_sub(*at) >= LARGE_KEPT_MS {
                    *kept = Kept::Dropped;
                }
            }
        }
        match self.0.get(&key(laptop, id)) {
            None => {
                self.0.insert(key(laptop, id), Kept::Running);
                Asked::New
            }
            Some(Kept::Running) => Asked::Running,
            Some(Kept::Done(answer, _)) => Asked::Answered(answer.clone()),
            Some(Kept::Dropped) => Asked::Answered(dropped()),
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

    // RNC-FR-ONCE: a request that comes again gets its answer, or hears that the
    // answer is gone. It never runs again.
    #[test]
    fn a_request_runs_one_time() {
        const DAYS: u64 = 3 * 24 * 60 * 60_000;
        for (size, age, stays) in [
            (10, DAYS, true),
            (SMALL, LARGE_KEPT_MS, true),
            (SMALL + 1, LARGE_KEPT_MS - 1, true),
            (SMALL + 1, LARGE_KEPT_MS, false),
        ] {
            let mut answers = Answers::default();
            assert_eq!(answers.ask(0, "one", "r"), Asked::New);
            assert_eq!(answers.ask(DAYS, "one", "r"), Asked::Running);
            let answer = Answer { ok: true, raw: false, body: vec![1; size] };
            answers.done(0, "one", "r", answer.clone());
            let expected = if stays { answer } else { dropped() };
            for _ in 0..2 {
                let again = answers.ask(age, "one", "r");
                assert_eq!(again, Asked::Answered(expected.clone()), "{size} after {age}");
            }
            assert_eq!(answers.ask(age, "two", "r"), Asked::New, "the id of another laptop");
            answers.confirm("one", "r");
            assert!(!answers.0.contains_key(&key("one", "r")));
        }
        assert!(String::from_utf8(dropped().body).unwrap().contains("environment_answer_dropped:"));
    }
}
