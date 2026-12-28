//! What each large piece of work of the agent took (`LWK-large-work.md`): how it is
//! counted while a turn runs, and the log of the finished ones.
//!
//! A record holds ids, times, and counts. It holds no text and no path.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::delegation::record::{DelegatedTask, DelegatedTaskState};
use crate::fs::RootFs;

/// LWK-FR-QACL.
const LOG: &str = "large-work.jsonl";
const KEPT: usize = 200;

/// LWK-FR-VVFS: the model calls from which work that the agent does alone is large.
const LARGE_FROM_CALLS: u64 = 5;

/// LWK-FR-CPQH: the most shared documents that the agent is told.
const MAX_SHARED_NAMED: usize = 10;

/// The model calls of a turn, or of a turn and its sub-agents.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub model_calls: u64,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    /// LWK-FR-XLJR: the money that was reported, and how many calls reported none.
    pub money: f64,
    pub calls_with_no_money: u64,
}

impl Usage {
    pub fn add(&mut self, other: Usage) {
        self.model_calls += other.model_calls;
        self.input_tokens += other.input_tokens;
        self.cached_input_tokens += other.cached_input_tokens;
        self.output_tokens += other.output_tokens;
        self.money += other.money;
        self.calls_with_no_money += other.calls_with_no_money;
    }

    fn reported_money(&self) -> Option<f64> {
        (self.model_calls > 0 && self.calls_with_no_money == 0).then_some(self.money)
    }
}

/// LWK-FR-SUQW: one part of a delegation.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Part {
    pub seconds: u64,
    pub done: bool,
}

/// LWK-FR-SUQW: one delegation of the work.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Division {
    pub parts: Vec<Part>,
    pub documents: usize,
    pub shared_documents: usize,
}

/// LWK-FR-GVQV.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct WorkRecord {
    pub id: String,
    pub at: String,
    pub discussion_id: String,
    pub comment_id: String,
    pub model: String,
    pub seconds: u64,
    pub model_calls: u64,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub money: Option<f64>,
    #[serde(default)]
    pub delegations: Vec<Division>,
}

/// The counts of a turn while it runs.
#[derive(Debug, Default)]
pub struct Tally(Mutex<Counts>);

#[derive(Debug, Default)]
struct Counts {
    own: Usage,
    of_sub_agents: Usage,
    divisions: Vec<Division>,
}

impl Tally {
    fn lock(&self) -> MutexGuard<'_, Counts> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One answered model call of the turn itself.
    pub fn add_call(&self, input: u64, cached: u64, output: u64, money: Option<f64>) {
        self.lock().own.add(Usage {
            model_calls: 1,
            input_tokens: input,
            cached_input_tokens: cached,
            output_tokens: output,
            money: money.unwrap_or(0.0),
            calls_with_no_money: u64::from(money.is_none()),
        });
    }

    pub fn add_division(&self, division: Division, usage: Usage) {
        let mut counts = self.lock();
        counts.of_sub_agents.add(usage);
        counts.divisions.push(division);
    }

    pub fn own(&self) -> Usage {
        self.lock().own
    }

    /// LWK-FR-VVFS, LWK-FR-GVQV: the record of the turn, where its work was large.
    pub fn record_of(
        &self,
        (discussion_id, comment_id): (&str, &str),
        model: &str,
        seconds: u64,
    ) -> Option<WorkRecord> {
        let counts = self.lock();
        if counts.divisions.is_empty() && counts.own.model_calls < LARGE_FROM_CALLS {
            return None;
        }
        let mut all = counts.own;
        all.add(counts.of_sub_agents);
        Some(WorkRecord {
            id: format!("w-{}", crate::notes::new_note_id()),
            at: crate::notes::now_rfc3339(),
            discussion_id: discussion_id.to_string(),
            comment_id: comment_id.to_string(),
            model: model.to_string(),
            seconds,
            model_calls: all.model_calls,
            input_tokens: all.input_tokens,
            cached_input_tokens: all.cached_input_tokens,
            output_tokens: all.output_tokens,
            money: all.reported_money(),
            delegations: counts.divisions.clone(),
        })
    }
}

/// LWK-FR-SUQW: the documents that the parts read, each with the count of the parts
/// that read it.
fn documents_of(tasks: &[DelegatedTask]) -> BTreeMap<&str, usize> {
    let mut read = BTreeMap::new();
    for task in tasks {
        let calls = task.tool_calls.iter().filter(|call| call.tool.starts_with("read_"));
        let own: BTreeSet<&str> = calls.filter_map(|call| call.key_input.as_deref()).collect();
        for document in own {
            *read.entry(document).or_insert(0) += 1;
        }
    }
    read
}

/// LWK-FR-CPQH, LWK-FR-SUQW: what a delegation cost, for the agent and for the record.
/// `parts` holds the seconds and the usage of each task.
pub fn cost_of(
    tasks: &[DelegatedTask],
    parts: &[(u64, Usage)],
    seconds: u64,
) -> (serde_json::Value, Division) {
    let read = documents_of(tasks);
    let shared: Vec<&str> = read.iter().filter(|(_, by)| **by > 1).map(|(name, _)| *name).collect();
    let of_part = |(seconds, usage): &(u64, Usage)| {
        serde_json::json!({
            "seconds": seconds,
            "model_calls": usage.model_calls,
            "input_tokens": usage.input_tokens,
            "output_tokens": usage.output_tokens,
        })
    };
    let told = serde_json::json!({
        "seconds": seconds,
        "parts": parts.iter().map(of_part).collect::<Vec<_>>(),
        "documents": read.len(),
        "read_by_more_than_one_part": &shared[..shared.len().min(MAX_SHARED_NAMED)],
    });
    let part = |(task, (seconds, _)): (&DelegatedTask, &(u64, Usage))| Part {
        seconds: *seconds,
        done: task.state == DelegatedTaskState::Done,
    };
    let division = Division {
        parts: tasks.iter().zip(parts).map(part).collect(),
        documents: read.len(),
        shared_documents: shared.len(),
    };
    (told, division)
}

/// LWK-FR-QACL: two turns can end at the same time.
static WRITING: Mutex<()> = Mutex::new(());

/// LWK-FR-QACL: keep the record, and only the newest of them.
pub fn note_work(root: &RootFs, record: &WorkRecord) -> Result<(), String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let kept = work_records(root);
    if kept.len() < KEPT {
        return super::append_line(root, LOG, record);
    }
    let newest = kept[kept.len() + 1 - KEPT..].iter().chain([record]);
    let lines: Result<Vec<String>, _> = newest.map(serde_json::to_string).collect();
    let text = lines.map_err(|e| format!("could not encode a line: {e}"))?.join("\n") + "\n";
    root.write_text_atomic(super::log_path(root, LOG)?, &text).map_err(|e| e.to_string())
}

/// Each record, the oldest first.
pub fn work_records(root: &RootFs) -> Vec<WorkRecord> {
    super::read_lines(root, LOG)
}

/// LWK-FR-GFKW: the values of a record in one line, for a dream.
pub fn line_of(record: &WorkRecord, asked: &str) -> String {
    let how = match record.delegations.iter().map(|d| d.parts.len()).sum::<usize>() {
        0 => "alone".to_string(),
        parts => format!("divided in {}", super::decisions::counted(parts, "part")),
    };
    let mut line = format!(
        "- outcome {}, {}, {how}, model {}: {} s, {} model calls, {} input tokens ({} of them from the cache), {} output tokens",
        record.id,
        record.at,
        record.model,
        record.seconds,
        record.model_calls,
        record.input_tokens,
        record.cached_input_tokens,
        record.output_tokens,
    );
    if let Some(money) = record.money {
        line.push_str(&format!(", {money:.3} USD"));
    }
    line.push('.');
    for division in &record.delegations {
        let seconds: Vec<String> = division.parts.iter().map(|p| p.seconds.to_string()).collect();
        let lost = division.parts.iter().filter(|part| !part.done).count();
        line.push_str(&format!(
            " The parts took {} s, and {lost} of them gave no result. They read {} documents, {} of them in more than one part.",
            seconds.join(", "),
            division.documents,
            division.shared_documents,
        ));
    }
    line.push_str(&format!(" Asked in the discussion {}: \"{asked}\"", record.discussion_id));
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delegation::record::DelegatedToolCall;

    fn call(money: Option<f64>) -> Usage {
        let calls_with_no_money = u64::from(money.is_none());
        Usage {
            model_calls: 1,
            input_tokens: 100,
            cached_input_tokens: 40,
            output_tokens: 10,
            money: money.unwrap_or(0.0),
            calls_with_no_money,
        }
    }

    // LWK-FR-VVFS, LWK-FR-GVQV, LWK-FR-XLJR: which work is large, that the counts hold the
    // sub-agents, and that one call with no reported money leaves none.
    #[test]
    fn a_turn_with_five_calls_or_a_delegation_is_large_work() {
        let some = Some(0.5);
        for (name, calls, money, part, expected) in [
            ("a short turn", 4, some, None, None),
            ("a long one", 5, some, None, Some((5, 500, 200, 50, Some(2.5)))),
            ("a divided one", 1, some, Some(some), Some((2, 200, 80, 20, Some(1.0)))),
            ("no money", 5, None, None, Some((5, 500, 200, 50, None))),
            ("a part with no money", 1, some, Some(None), Some((2, 200, 80, 20, None))),
        ] {
            let tally = Tally::default();
            (0..calls).for_each(|_| tally.add_call(100, 40, 10, money));
            if let Some(money) = part {
                tally.add_division(Division::default(), call(money));
            }
            let record = tally.record_of(("d", "c"), "model", 9);
            let counts = record.map(|r| {
                (r.model_calls, r.input_tokens, r.cached_input_tokens, r.output_tokens, r.money)
            });
            assert_eq!(counts, expected, "{name}");
        }
    }

    // LWK-FR-GFKW: each value stands in the line.
    #[test]
    fn a_line_holds_the_values_of_the_record() {
        let alone = WorkRecord {
            id: "w-1".into(),
            at: "2026-01-01T00:00:00Z".into(),
            discussion_id: "d".into(),
            comment_id: "c".into(),
            model: "m".into(),
            seconds: 95,
            model_calls: 8,
            input_tokens: 900,
            cached_input_tokens: 700,
            output_tokens: 11,
            money: None,
            delegations: Vec::new(),
        };
        let parts = vec![Part { seconds: 60, done: true }, Part { seconds: 90, done: false }];
        let division = Division { parts, documents: 30, shared_documents: 12 };
        let divided =
            WorkRecord { money: Some(0.25), delegations: vec![division], ..alone.clone() };
        let counts = "model m: 95 s, 8 model calls, 900 input tokens (700 of them from the cache), 11 output tokens";
        let asked = "Asked in the discussion d: \"Why?\"";
        assert_eq!(
            line_of(&alone, "Why?"),
            format!("- outcome w-1, 2026-01-01T00:00:00Z, alone, {counts}. {asked}")
        );
        assert_eq!(
            line_of(&divided, "Why?"),
            format!("- outcome w-1, 2026-01-01T00:00:00Z, divided in 2 parts, {counts}, 0.250 USD. The parts took 60, 90 s, and 1 of them gave no result. They read 30 documents, 12 of them in more than one part. {asked}")
        );
    }

    // LWK-FR-SUQW, LWK-FR-CPQH: a document counts one time for each part, and a search is no
    // document.
    #[test]
    fn the_cost_names_the_documents_that_more_than_one_part_read() {
        let task = |id: &str, state, reads: &[(&str, &str)]| {
            let mut task = DelegatedTask::queued(id.into(), "arch".into(), "Part".into());
            task.state = state;
            let made = |(tool, key): &(&str, &str)| DelegatedToolCall {
                id: "1".into(),
                tool: tool.to_string(),
                state: "done".into(),
                key_input: Some(key.to_string()),
            };
            task.tool_calls = reads.iter().map(made).collect();
            task
        };
        let tasks = [
            task("a", DelegatedTaskState::Done, &[("read_file", "HLD.md"), ("read_file", "A.md")]),
            task(
                "b",
                DelegatedTaskState::Failed,
                &[("read_file", "HLD.md"), ("read_file", "HLD.md"), ("search_notes", "A.md")],
            ),
        ];
        let (told, division) = cost_of(&tasks, &[(60, call(None)), (90, Usage::default())], 95);
        assert_eq!(told["read_by_more_than_one_part"], serde_json::json!(["HLD.md"]));
        assert_eq!((&told["seconds"], &told["documents"]), (&95.into(), &2.into()));
        assert_eq!(told["parts"][0]["input_tokens"], 100);
        let parts = vec![Part { seconds: 60, done: true }, Part { seconds: 90, done: false }];
        assert_eq!(division, Division { parts, documents: 2, shared_documents: 1 });

        let names: Vec<String> = (0..11).map(|n| format!("{n}.md")).collect();
        let reads: Vec<(&str, &str)> = names.iter().map(|n| ("read_file", n.as_str())).collect();
        let tasks = ["a", "b"].map(|id| task(id, DelegatedTaskState::Done, &reads));
        let (told, division) = cost_of(&tasks, &[(1, call(None)); 2], 1);
        let named = told["read_by_more_than_one_part"].as_array().unwrap().len();
        assert_eq!((named, division.shared_documents), (10, 11));
    }

    // LWK-FR-QACL
    #[test]
    fn the_log_keeps_the_newest_records() {
        let dir = tempfile::tempdir().unwrap();
        let root = RootFs::for_root(dir.path());
        let tally = Tally::default();
        tally.add_division(Division::default(), Usage::default());
        let mut record = tally.record_of(("d", "c"), "model", 9).unwrap();
        let mut named = |at: usize| {
            record.id = format!("w-{at}");
            record.clone()
        };
        let lines: Vec<String> =
            (0..KEPT - 1).map(|at| serde_json::to_string(&named(at)).unwrap()).collect();
        root.append_lines(super::super::log_path(&root, LOG).unwrap(), &lines).unwrap();
        for at in KEPT - 1..KEPT + 2 {
            note_work(&root, &named(at)).unwrap();
        }
        let kept = work_records(&root);
        assert_eq!((kept.len(), kept[0].id.as_str()), (KEPT, "w-2"));
        assert_eq!(kept.last().unwrap().id, format!("w-{}", KEPT + 1));
    }
}
