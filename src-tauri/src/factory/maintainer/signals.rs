//! MNT-FR-RXTK to MNT-FR-NROY: the pure function that finds the signals. It
//! reads normalized facts alone, so no agent backend changes it, and it takes no
//! text of an agent, a tracker, or a pull request.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use super::model::{Signal, SignalKind, SignalSubject};

/// MNT contract surface: the thresholds of the signal table.
pub const STALL_MINUTES: [u64; 2] = [15, 45];
pub const SAME_FAILURES: usize = 4;
pub const REVIEW_PASSES: usize = 3;
pub const SPEND_FACTOR: u64 = 3;
pub const SPEND_BASE_RUNS: usize = 5;

/// The turn of a run that is live now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveFacts {
    /// MNT-FR-CEDX: the instant of the last step, and how long ago it was.
    pub last_step_at: String,
    pub idle_ms: u64,
    /// The tool of the call that runs, and how long it runs.
    pub running: Option<(String, u64)>,
    /// The sequence of the record that started the turn.
    pub turn_sequence: u64,
    /// The tool and the target of each failed call of the turn.
    pub failed_calls: Vec<(String, String)>,
}

/// One reviewed pass: whether the review answered `revise`, and its findings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewedPass {
    pub pass: u32,
    pub revise: bool,
    pub findings: usize,
}

/// The facts of the latest run of one Factory item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunFacts {
    pub run_id: String,
    pub item_id: String,
    pub item_name: String,
    pub state: String,
    pub pass: u32,
    /// The run goes on, or can go on.
    pub open: bool,
    /// Why the run is stopped, for a cause that no pause and no question gives.
    pub stopped: Option<String>,
    pub live: Option<LiveFacts>,
    pub reviews: Vec<ReviewedPass>,
    pub tokens: u64,
}

/// An item that waits for something that no run ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StuckFacts {
    pub item_name: String,
    /// The root blocker: its id, and its state in words.
    pub root: String,
    pub root_state: String,
}

/// Everything the function reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub runs: Vec<RunFacts>,
    /// The tokens of each `completed` run that has a count.
    pub finished_tokens: Vec<u64>,
    /// The id and the name of each merged item.
    pub merged: Vec<(String, String)>,
    /// An approved item that can be changed or held has no run.
    pub work_left: bool,
    pub stuck: Vec<StuckFacts>,
}

fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().take(6).map(|b| format!("{b:02x}")).collect()
}

fn minutes(ms: u64) -> u64 {
    ms / 60_000
}

/// The middle of the counts, or `None` where there are too few.
fn median(counts: &[u64]) -> Option<u64> {
    let mut sorted = counts.to_vec();
    sorted.sort_unstable();
    (sorted.len() >= SPEND_BASE_RUNS).then(|| sorted[sorted.len() / 2])
}

fn named(run: &RunFacts) -> String {
    format!("run {} of {} ({})", run.run_id, run.item_id, run.item_name)
}

/// The signals of the live turn of a run.
fn of_live_turn(run: &RunFacts, live: &LiveFacts, out: &mut Vec<(SignalKind, String, String)>) {
    for limit in STALL_MINUTES.iter().filter(|m| live.idle_ms >= *m * 60_000) {
        let runs = live.running.as_ref().map_or(String::new(), |(tool, ms)| {
            format!(" A call of the tool {tool} runs for {} minutes.", minutes(*ms))
        });
        out.push((
            SignalKind::NoProgress,
            format!("stall:{}:{}:{limit}", run.run_id, live.last_step_at),
            format!("The {} made no step for {} minutes.{runs}", named(run), minutes(live.idle_ms)),
        ));
    }
    let mut failures: BTreeMap<&(String, String), usize> = BTreeMap::new();
    for call in live.failed_calls.iter().filter(|(_, target)| !target.is_empty()) {
        *failures.entry(call).or_default() += 1;
    }
    for ((tool, target), count) in failures.into_iter().filter(|(_, n)| *n >= SAME_FAILURES) {
        let id = digest(&format!("{tool}\n{target}"));
        out.push((
            SignalKind::RepeatedFailure,
            format!("fail:{}:{}:{id}", run.run_id, live.turn_sequence),
            format!(
                "In the {}, the same {tool} call failed {count} times in one turn.",
                named(run)
            ),
        ));
    }
}

/// The signals of one run.
fn of_run(run: &RunFacts, median: Option<u64>) -> Vec<Signal> {
    let mut found = Vec::new();
    if let Some(live) = &run.live {
        of_live_turn(run, live, &mut found);
    }
    let last = run.reviews.len().saturating_sub(REVIEW_PASSES);
    let newest = &run.reviews[last..];
    if run.open && newest.len() == REVIEW_PASSES && newest.iter().all(|r| r.revise) {
        let (first, end) = (newest[0], newest[REVIEW_PASSES - 1]);
        if end.findings >= first.findings {
            found.push((
                SignalKind::ReviewNotConverging,
                format!("review:{}:{}", run.run_id, end.pass),
                format!(
                    "The last {REVIEW_PASSES} reviews of the {} asked for changes, with {} findings and then {}.",
                    named(run),
                    first.findings,
                    end.findings
                ),
            ));
        }
    }
    if let Some(median) = median.filter(|m| run.open && run.tokens > m * SPEND_FACTOR) {
        found.push((
            SignalKind::HighSpend,
            format!("spend:{}", run.run_id),
            format!(
                "The {} used {} tokens. The middle of the completed runs of the project is {median}.",
                named(run),
                run.tokens
            ),
        ));
    }
    if let Some(cause) = &run.stopped {
        found.push((
            SignalKind::RunStopped,
            format!("stopped:{}:{}:{cause}:{}", run.run_id, run.state, run.pass),
            format!("The {} stopped in pass {}. Its cause is `{cause}`.", named(run), run.pass),
        ));
    }
    let subject = SignalSubject::Run { run_id: run.run_id.clone(), stopped: run.stopped.is_some() };
    found
        .into_iter()
        .map(|(kind, key, text)| Signal { kind, subject: subject.clone(), key, text })
        .collect()
}

/// MNT-FR-RXTK: the signals that stand now: those of the runs in their order,
/// then those of the floor.
pub fn find(facts: &Facts) -> Vec<Signal> {
    let median = median(&facts.finished_tokens);
    let mut out: Vec<Signal> = facts.runs.iter().flat_map(|run| of_run(run, median)).collect();
    let mut floor = |kind, key: String, text: String| {
        out.push(Signal { kind, subject: SignalSubject::Floor, key, text });
    };
    let mut causes: BTreeMap<&str, Vec<&RunFacts>> = BTreeMap::new();
    for run in &facts.runs {
        if let Some(cause) = &run.stopped {
            causes.entry(cause).or_default().push(run);
        }
    }
    for (cause, runs) in causes.into_iter().filter(|(_, runs)| runs.len() > 1) {
        let mut ids: Vec<&str> = runs.iter().map(|r| r.run_id.as_str()).collect();
        ids.sort_unstable();
        floor(
            SignalKind::SameCause,
            format!("cause:{cause}:{}", ids.join(",")),
            format!("{} runs stopped for the cause `{cause}`: {}.", ids.len(), ids.join(", ")),
        );
    }
    if facts.work_left {
        for (id, name) in &facts.merged {
            floor(
                SignalKind::ItemMerged,
                format!("merged:{id}"),
                format!("{id} ({name}) merged, and approved work that has not started is left."),
            );
        }
    }
    for stuck in &facts.stuck {
        floor(
            SignalKind::ItemStuck,
            format!("stuck:{}:{}", stuck.root, stuck.root_state),
            format!(
                "{} cannot start: it waits for {}, which is {}.",
                stuck.item_name, stuck.root, stuck.root_state
            ),
        );
    }
    let mut keys = std::collections::HashSet::new();
    out.retain(|s| keys.insert(s.key.clone()));
    out
}
