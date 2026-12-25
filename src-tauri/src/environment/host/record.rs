//! What the service keeps of its projects and its laptops (RNV-FR-OPNS,
//! RNV-FR-AWAY, RNC-FR-LAPT).

use serde::{Deserialize, Serialize};

/// The ended runs that are kept for a laptop that comes back.
const MOST_ENDED: usize = 200;

/// RNV-FR-AWAY: a run that needs the eyes of the author.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ended {
    pub project: String,
    pub run_id: String,
    pub title: String,
    pub state: String,
    pub at_ms: u64,
    /// The laptops that saw it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub seen_by: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Projects {
    /// The project ids, which are paths, in the order of their opening.
    pub open: Vec<String>,
    pub ended: Vec<Ended>,
}

/// The states in which a run waits for the author or is done.
pub fn needs_eyes(state: &str) -> bool {
    matches!(
        state,
        "completed" | "failed" | "interrupted" | "blocked" | "awaiting_author" | "waiting"
    )
}

impl Projects {
    pub fn note_open(&mut self, project: &str) -> bool {
        let new = !self.open.iter().any(|open| open == project);
        if new {
            self.open.push(project.to_string());
        }
        new
    }

    /// A run has one row: its last state. A run that works again has none.
    pub fn note_run(&mut self, row: Ended) {
        let same = |e: &Ended| e.project == row.project && e.run_id == row.run_id;
        // The run says the same state again when the author archives it.
        if self.ended.iter().any(|e| same(e) && e.state == row.state) {
            return;
        }
        self.ended.retain(|e| !same(e));
        if needs_eyes(&row.state) {
            self.ended.push(row);
        }
        let extra = self.ended.len().saturating_sub(MOST_ENDED);
        self.ended.drain(..extra);
    }

    fn is_missed(row: &Ended, laptop: &str, heard_ms: u64) -> bool {
        row.at_ms > heard_ms && row.seen_by.iter().any(|seen| seen == laptop)
    }

    /// Whether a run counts as seen by a laptop that was silent at that time.
    pub fn missed_since(&self, laptop: &str, heard_ms: u64) -> bool {
        self.ended.iter().any(|row| Self::is_missed(row, laptop, heard_ms))
    }

    /// The laptop was last heard at `heard_ms`, so it saw nothing after that.
    pub fn forget_seen(&mut self, laptop: &str, heard_ms: u64) {
        for row in self.ended.iter_mut().filter(|row| Self::is_missed(row, laptop, heard_ms)) {
            row.seen_by.retain(|seen| seen != laptop);
        }
    }

    /// The rows that the laptop did not see. They count as seen from here on.
    pub fn take_unseen(&mut self, project: &str, laptop: &str) -> Vec<Ended> {
        let unseen =
            |e: &&mut Ended| e.project == project && !e.seen_by.iter().any(|seen| seen == laptop);
        let mut rows = Vec::new();
        for row in self.ended.iter_mut().filter(unseen) {
            row.seen_by.push(laptop.to_string());
            rows.push(Ended { seen_by: Vec::new(), ..row.clone() });
        }
        rows
    }
}

/// RNC-FR-LAPT.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PairedLaptop {
    pub id: String,
    pub name: String,
    pub last_seen_ms: u64,
}

/// RNC-FR-DOFF.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Direct {
    pub enabled: bool,
    /// The address to listen on, or [`TAILSCALE`].
    pub address: String,
    pub port: u16,
}

pub const DIRECT_PORT: u16 = 7421;
/// RNC-FR-HCXM: listen on the tailnet alone, at the address of that time.
pub const TAILSCALE: &str = "tailscale";

impl Default for Direct {
    fn default() -> Self {
        Self { enabled: false, address: "0.0.0.0".to_string(), port: DIRECT_PORT }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub direct: Direct,
    pub laptops: Vec<PairedLaptop>,
}

impl Config {
    pub fn is_paired(&self, laptop: &str) -> bool {
        self.laptops.iter().any(|known| known.id == laptop)
    }

    /// Pair a laptop, or note its name and its visit.
    pub fn note_laptop(&mut self, id: &str, name: &str, now_ms: u64) {
        let known = self.laptops.iter_mut().find(|known| known.id == id);
        match known {
            Some(known) => {
                known.name = name.to_string();
                known.last_seen_ms = now_ms;
            }
            None => self.laptops.push(PairedLaptop {
                id: id.to_string(),
                name: name.to_string(),
                last_seen_ms: now_ms,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(run: &str, state: &str) -> Ended {
        Ended {
            project: "/p".to_string(),
            run_id: run.to_string(),
            state: state.to_string(),
            ..Default::default()
        }
    }

    // RNV-FR-AWAY: each laptop hears of a run one time for each state that needs
    // the author, and a run that works again is no news.
    #[test]
    fn each_laptop_hears_of_a_run_one_time() {
        let mut projects = Projects::default();
        projects.note_run(row("a", "awaiting_author"));
        projects.note_run(row("b", "completed"));
        projects.note_run(row("c", "working"));
        let ids = |rows: Vec<Ended>| rows.into_iter().map(|r| r.run_id).collect::<Vec<_>>();
        assert_eq!(ids(projects.take_unseen("/other", "one")), [""; 0]);
        assert_eq!(ids(projects.take_unseen("/p", "one")), ["a", "b"]);
        assert_eq!(ids(projects.take_unseen("/p", "one")), [""; 0]);
        assert_eq!(ids(projects.take_unseen("/p", "two")), ["a", "b"]);

        projects.note_run(row("a", "working"));
        assert_eq!(projects.ended.len(), 1);
        projects.note_run(row("a", "completed"));
        assert_eq!(ids(projects.take_unseen("/p", "one")), ["a"]);
        projects.note_run(row("a", "completed"));
        assert_eq!(ids(projects.take_unseen("/p", "one")), [""; 0], "the same state is no news");
    }

    // RNV-FR-AWAY: a laptop whose lid closed counts as connected for some seconds.
    // A run that ended in them is still news for it.
    #[test]
    fn a_silent_laptop_saw_nothing() {
        let mut projects = Projects::default();
        for (run, at_ms) in [("before", 10), ("after", 11)] {
            let seen_by = vec!["one".to_string(), "two".to_string()];
            projects.note_run(Ended { at_ms, seen_by, ..row(run, "completed") });
        }
        assert!(projects.missed_since("one", 10) && !projects.missed_since("one", 11));
        projects.forget_seen("one", 10);
        let ids = |rows: Vec<Ended>| rows.into_iter().map(|r| r.run_id).collect::<Vec<_>>();
        assert_eq!(ids(projects.take_unseen("/p", "one")), ["after"]);
        assert_eq!(ids(projects.take_unseen("/p", "two")), [""; 0]);
    }
}
