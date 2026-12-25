//! The rows of one scope: one for each call, message and event
//! (`GRS-graduation-run-log-storage.md` GRS-FR-DZFW through GRS-FR-YFXO).
//!
//! The records of a call are written as they happen and are never rewritten
//! (GRS-FR-MABD), so a call and its result are two records. This module joins
//! them. It is a pure function of the records and of whether the turn goes on.

use std::collections::HashMap;

use serde::Deserialize;

use crate::implementation_agents::call::{CallEvent, CallFacts, CallOutcome};
use crate::statistics::time::parse_instant_ms;
use crate::tools::milestone_tool::{state_of_snapshot, Milestone, MilestoneState, MilestoneStatus};

use super::records::DetailRef;

pub const KIND_MILESTONE: &str = "milestone";
const KIND_MESSAGE: &str = "message";
const KIND_FINISHED: &str = "finished";
/// GRS-FR-VIUD: the kinds that say nothing about the work.
const PROTOCOL_KINDS: &[&str] = &["diagnostic", "usage", "started"];
const CHANNEL_EXECUTOR: &str = "executor";
pub const CHANNEL_STDERR: &str = "stderr";

/// One activity record, read leniently: a line of an older build has none of
/// the later fields (GRS-FR-TWLF).
#[derive(Clone, Debug, Deserialize)]
pub struct Source {
    #[serde(default)]
    pub record_id: String,
    pub sequence: u64,
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub channel: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub turn: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub parent_call_id: Option<String>,
    #[serde(default)]
    pub call: Option<CallFacts>,
    #[serde(default)]
    pub detail: Option<DetailRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowType {
    Message,
    Call,
    Event,
    Protocol,
}

impl RowType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::Call => "call",
            Self::Event => "event",
            Self::Protocol => "protocol",
        }
    }
}

/// GRS contract surface: the outcome of a row's call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowOutcome {
    Running,
    Ok,
    Finished,
    Failed,
    Stopped,
    NoResult,
}

impl RowOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Ok => "ok",
            Self::Finished => "finished",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
            Self::NoResult => "no_result",
        }
    }

    /// GRS-FR-YFXO: whether the filter `problems` keeps the call.
    pub fn is_problem(self) -> bool {
        matches!(self, Self::Failed | Self::Stopped | Self::NoResult)
    }
}

/// The call of a row.
#[derive(Clone, Debug)]
pub struct RowCall {
    pub tool: String,
    pub title: Option<String>,
    pub target: Option<String>,
    pub outcome: RowOutcome,
    pub exit_code: Option<i64>,
    pub added: Option<u32>,
    pub removed: Option<u32>,
    pub ended_at: Option<String>,
    pub child_count: u64,
    /// The record that kept the input, and where its detail stands.
    pub started: Option<(String, DetailRef)>,
    /// The record that kept the output, and where its detail stands.
    pub ended: Option<(String, DetailRef)>,
    shell: bool,
    background: bool,
}

impl RowCall {
    /// The whole command of a shell call.
    pub fn command(&self) -> Option<&str> {
        self.target.as_deref().filter(|_| self.shell)
    }

    /// `kept`, `not_kept`, or `none`.
    pub fn detail_state(&self) -> &'static str {
        let held = [&self.started, &self.ended];
        let mut known = held.into_iter().flatten().map(|(_, at)| *at).peekable();
        if known.peek().is_none() {
            "none"
        } else if known.any(|at| matches!(at, DetailRef::Kept { .. })) {
            "kept"
        } else {
            "not_kept"
        }
    }
}

/// One row of a scope.
#[derive(Clone, Debug)]
pub struct Row {
    pub sequence: u64,
    pub updated_sequence: u64,
    pub at: String,
    pub channel: String,
    pub row_type: RowType,
    pub kind: String,
    pub text: String,
    /// GRS-FR-UAXV: the place of its step in [`Folded::steps`].
    pub step: Option<usize>,
    /// GRS-FR-BZBG: the place of the row of its call in [`Folded::rows`].
    pub parent: Option<usize>,
    pub call: Option<RowCall>,
}

/// One step that any plan of the scope named.
#[derive(Clone, Debug)]
pub struct Step {
    pub title: String,
    pub status: MilestoneStatus,
    /// The newest plan does not hold it.
    pub dropped: bool,
    pub duration_ms: u64,
    pub active_since: Option<String>,
}

/// A scope, folded.
#[derive(Clone, Debug, Default)]
pub struct Folded {
    /// Ascending by `sequence`.
    pub rows: Vec<Row>,
    /// In the order in which plans first named them.
    pub steps: Vec<Step>,
    /// The steps of the newest plan, in its order.
    pub plan: Vec<usize>,
    pub first_at: Option<String>,
    pub last_at: Option<String>,
}

/// The milliseconds from one instant to another, or 0 where either does not
/// read as one or the second is the earlier.
pub fn millis_between(from: &str, to: &str) -> u64 {
    match (parse_instant_ms(from), parse_instant_ms(to)) {
        (Some(from), Some(to)) => (to - from).max(0) as u64,
        _ => 0,
    }
}

/// What the fold keeps between two records.
#[derive(Default)]
struct Fold {
    out: Folded,
    /// GRS-FR-QUOL: the newest row of each call ID, inside its turn.
    calls: HashMap<(String, String), usize>,
    turn: Option<String>,
    step: Option<usize>,
    /// When the turn that goes on began, or `None` between two turns.
    turn_at: Option<String>,
}

/// GRS-FR-DZFW: the rows and the steps of the records of one scope, which
/// stand in ascending order. `live` says whether a turn of the scope goes on.
pub fn fold(records: impl IntoIterator<Item = Source>, live: bool) -> Folded {
    let mut fold = Fold::default();
    let mut last = 0;
    for record in records {
        last = record.sequence;
        fold.take(record);
    }
    if !live {
        fold.close_open_calls(last);
        if let Some(last) = fold.out.last_at.clone() {
            fold.pause_steps(&last);
        }
    }
    fold.out
}

impl Fold {
    fn take(&mut self, record: Source) {
        if self.out.first_at.is_none() {
            self.out.first_at = Some(record.at.clone());
        }
        let before = self.out.last_at.replace(record.at.clone());
        // GRS-FR-CVXF: a record of another turn says that the one before it is
        // over, also where its end was never recorded.
        if record.turn.is_some() && record.turn != self.turn {
            self.close_open_calls(record.sequence);
            // GRS-FR-NBJD: a step is active only while a turn runs.
            self.pause_steps(before.as_deref().unwrap_or(&record.at));
            self.turn = record.turn.clone();
        }
        if self.turn_at.is_none() {
            self.resume_steps(&record.at);
        }
        if record.kind == KIND_MILESTONE {
            if let Some(state) = state_of_snapshot(&record.summary) {
                self.take_plan(&state, &record.at);
            }
            return;
        }
        let ends_the_turn = record.kind == KIND_FINISHED && record.channel == CHANNEL_EXECUTOR;
        let (sequence, at) = (record.sequence, record.at.clone());
        match record.call.clone() {
            Some(call) => self.take_call(record, call),
            None => {
                self.push(record, None);
            }
        }
        if ends_the_turn {
            self.close_open_calls(sequence);
            self.pause_steps(&at);
        }
    }

    fn key(&self, id: &str) -> (String, String) {
        (self.turn.clone().unwrap_or_default(), id.to_string())
    }

    fn take_call(&mut self, record: Source, call: CallFacts) {
        let key = self.key(&call.id);
        let held = self.calls.get(&key).copied();
        match (call.event, held) {
            (CallEvent::Started, _) => {
                let at = self.push_call(record, &call);
                self.calls.insert(key, at);
            }
            // GRS-FR-QUOL: an end that states its own call, and has no start
            // that is still open, is a call that started and ended at once.
            (CallEvent::Ended, at)
                if call.tool.is_some() && !at.is_some_and(|at| self.is_running(at)) =>
            {
                let at = self.push_call(record.clone(), &call);
                self.calls.insert(key, at);
                self.end(at, &record, &call);
            }
            (CallEvent::Ended, Some(at)) => self.end(at, &record, &call),
            (CallEvent::Ended, None) => {
                self.push(record, None);
            }
            (CallEvent::Backgrounded, held) => {
                if let Some(at) = held {
                    self.move_to_background(at, &record);
                }
                // The answer of a call that goes on is part of that call. The
                // notice of the CLI about it is a protocol event.
                if record.kind == "diagnostic" || held.is_none() {
                    self.push(record, None);
                }
            }
            (CallEvent::Settled, held) => {
                if let Some(at) = held {
                    self.settle(at, &record, &call);
                }
                self.push(record, None);
            }
        }
    }

    fn is_running(&self, at: usize) -> bool {
        self.out.rows[at].call.as_ref().is_some_and(|call| call.outcome == RowOutcome::Running)
    }

    fn push_call(&mut self, record: Source, facts: &CallFacts) -> usize {
        let started = record.detail.map(|at| (record.record_id.clone(), at));
        let call = RowCall {
            tool: facts.tool.clone().unwrap_or_default(),
            title: facts.title.clone(),
            target: facts.target.clone(),
            outcome: RowOutcome::Running,
            exit_code: None,
            added: facts.added,
            removed: facts.removed,
            ended_at: None,
            child_count: 0,
            started: started.filter(|_| facts.event == CallEvent::Started),
            ended: None,
            shell: facts.shell,
            background: false,
        };
        self.push(record, Some(call))
    }

    fn end(&mut self, at: usize, record: &Source, facts: &CallFacts) {
        self.touch(at, record.sequence);
        let Some(call) = self.out.rows[at].call.as_mut() else { return };
        if let Some(detail) = record.detail {
            call.ended = Some((record.record_id.clone(), detail));
        }
        // GRS-FR-EUHL: the first answer of a call in the background ends nothing.
        if call.background {
            return;
        }
        call.outcome = outcome_of(facts.outcome, call.shell);
        call.exit_code = facts.exit_code;
        call.added = facts.added.or(call.added);
        call.removed = facts.removed.or(call.removed);
        call.ended_at = Some(record.at.clone());
    }

    fn move_to_background(&mut self, at: usize, record: &Source) {
        self.touch(at, record.sequence);
        let Some(call) = self.out.rows[at].call.as_mut() else { return };
        call.background = true;
        call.outcome = RowOutcome::Running;
        call.ended_at = None;
        if let Some(detail) = record.detail {
            call.ended = Some((record.record_id.clone(), detail));
        }
    }

    fn settle(&mut self, at: usize, record: &Source, facts: &CallFacts) {
        let Some(call) = self.out.rows[at].call.as_mut() else { return };
        if !call.background || call.outcome != RowOutcome::Running {
            return;
        }
        call.outcome = outcome_of(facts.outcome, call.shell);
        call.ended_at = Some(record.at.clone());
        self.touch(at, record.sequence);
    }

    /// GRS-FR-CVXF: every call that still runs has no result.
    fn close_open_calls(&mut self, sequence: u64) {
        for at in 0..self.out.rows.len() {
            if self.is_running(at) {
                if let Some(call) = self.out.rows[at].call.as_mut() {
                    call.outcome = RowOutcome::NoResult;
                }
                self.touch(at, sequence);
            }
        }
    }

    /// One more row. It answers its place.
    fn push(&mut self, record: Source, call: Option<RowCall>) -> usize {
        let parent =
            record.parent_call_id.as_deref().and_then(|id| self.calls.get(&self.key(id)).copied());
        let text = record.text.unwrap_or(record.summary);
        let row_type = if record.call.as_ref().is_some_and(|facts| facts.protocol) {
            RowType::Protocol
        } else if call.is_some() {
            RowType::Call
        } else if PROTOCOL_KINDS.contains(&record.kind.as_str()) {
            RowType::Protocol
        } else if record.kind != KIND_MESSAGE {
            RowType::Event
        } else if text.trim().is_empty() {
            // An empty message says nothing.
            RowType::Protocol
        } else {
            RowType::Message
        };
        let at = self.out.rows.len();
        self.out.rows.push(Row {
            sequence: record.sequence,
            updated_sequence: record.sequence,
            at: record.at,
            channel: record.channel,
            row_type,
            kind: record.kind,
            text,
            // GRS-FR-UAXV: a row of a subagent has the step of its call.
            step: match parent {
                Some(parent) => self.out.rows[parent].step,
                None => self.step,
            },
            parent,
            call,
        });
        if let Some(parent) = parent {
            if row_type != RowType::Protocol {
                if let Some(call) = self.out.rows[parent].call.as_mut() {
                    call.child_count += 1;
                }
            }
            self.touch(parent, record.sequence);
        }
        at
    }

    /// The row at `at` changed, and so did each row it stands under.
    fn touch(&mut self, at: usize, sequence: u64) {
        let mut next = Some(at);
        while let Some(at) = next {
            let row = &mut self.out.rows[at];
            row.updated_sequence = row.updated_sequence.max(sequence);
            next = row.parent;
        }
    }

    /// GRS-FR-UAXV, GRS-FR-NBJD: one state of the plan.
    fn take_plan(&mut self, state: &MilestoneState, at: &str) {
        let before = std::mem::take(&mut self.out.plan);
        for milestone in one_for_each_title(&state.milestones) {
            let steps = &mut self.out.steps;
            let place = steps.iter().position(|step| step.title == milestone.title);
            let place = place.unwrap_or_else(|| {
                steps.push(Step {
                    title: milestone.title.clone(),
                    status: MilestoneStatus::Pending,
                    dropped: false,
                    duration_ms: 0,
                    active_since: None,
                });
                steps.len() - 1
            });
            let step = &mut steps[place];
            step.dropped = false;
            step.status = milestone.status;
            if milestone.status == MilestoneStatus::InProgress {
                // A turn that continues an earlier one states when that one
                // began the step.
                let from = match self.turn_at.as_ref() {
                    Some(turn) if millis_between(&milestone.since, turn) > 0 => turn,
                    _ => &milestone.since,
                };
                step.active_since.get_or_insert_with(|| from.clone());
            } else if let Some(since) = step.active_since.take() {
                step.duration_ms += millis_between(&since, &milestone.since);
            }
            self.out.plan.push(place);
        }
        for place in before {
            if !self.out.plan.contains(&place) {
                let step = &mut self.out.steps[place];
                step.dropped = true;
                if let Some(since) = step.active_since.take() {
                    step.duration_ms += millis_between(&since, at);
                }
            }
        }
        // Where none is in progress, the last one that was keeps the rows.
        let steps = &self.out.steps;
        let started = |place: &usize| {
            let since = steps[*place].active_since.as_deref()?;
            Some(parse_instant_ms(since).unwrap_or(0))
        };
        let newest = self.out.plan.iter().copied().filter(|place| started(place).is_some());
        self.step = newest.max_by_key(started).or(self.step);
    }

    /// GRS-FR-NBJD: the turn ended at `at`, and no step is active after it.
    fn pause_steps(&mut self, at: &str) {
        self.turn_at = None;
        for step in &mut self.out.steps {
            if let Some(since) = step.active_since.take() {
                step.duration_ms += millis_between(&since, at);
            }
        }
    }

    /// The next turn continues the steps that the one before it left.
    fn resume_steps(&mut self, at: &str) {
        self.turn_at = Some(at.to_string());
        for step in &mut self.out.steps {
            if step.status == MilestoneStatus::InProgress && !step.dropped {
                step.active_since = Some(at.to_string());
            }
        }
    }
}

/// GRS-FR-UAXV: a title names one step, so entries that share one are one
/// entry: the one in progress, else the one that waits, else the first.
fn one_for_each_title(milestones: &[Milestone]) -> Vec<&Milestone> {
    let rank = |milestone: &Milestone| match milestone.status {
        MilestoneStatus::InProgress => 0,
        MilestoneStatus::Pending => 1,
        MilestoneStatus::Done | MilestoneStatus::Skipped => 2,
    };
    let mut out: Vec<&Milestone> = Vec::new();
    for milestone in milestones {
        match out.iter_mut().find(|held| held.title == milestone.title) {
            Some(held) if rank(milestone) < rank(held) => *held = milestone,
            Some(_) => {}
            None => out.push(milestone),
        }
    }
    out
}

/// GRS-FR-CVXF: a shell command that ended with no error is `finished`.
fn outcome_of(outcome: Option<CallOutcome>, shell: bool) -> RowOutcome {
    match outcome {
        Some(CallOutcome::Failed) => RowOutcome::Failed,
        Some(CallOutcome::Stopped) => RowOutcome::Stopped,
        _ if shell => RowOutcome::Finished,
        _ => RowOutcome::Ok,
    }
}

#[cfg(test)]
#[path = "tests/rows.rs"]
mod tests;
