//! The outline of one scope: its steps, one span for each call, and the count
//! of the protocol rows (`GRS-graduation-run-log-storage.md` GRS-FR-MOSR,
//! GRS-FR-NBJD).

use serde::Serialize;

use crate::tools::milestone_tool::MilestoneStatus;

use super::index::GraduationLogFailure;
use super::read::{GraduationLogPassScope, STATUS_AVAILABLE, STATUS_EMPTY};
use super::row_read::ScopeRead;
use super::rows::{Folded, Row, RowType};

const STATUS_DROPPED: &str = "dropped";
const STATUS_DONE: &str = "done";

/// GRS contract surface: one step of a `GraduationLogOutline`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationLogStep {
    /// Null for the rows from before the first step.
    pub title: Option<String>,
    pub status: &'static str,
    pub call_count: u64,
    pub duration_ms: u64,
    pub active_since: Option<String>,
    pub first_sequence: Option<u64>,
}

/// GRS contract surface: one call of a `GraduationLogOutline`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationLogSpan {
    pub sequence: u64,
    pub step: Option<String>,
    pub tool: String,
    pub title: Option<String>,
    pub target: Option<String>,
    pub outcome: &'static str,
    pub exit_code: Option<i64>,
    pub started_at: String,
    pub ended_at: Option<String>,
}

/// GRS contract surface: `GraduationLogOutline`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationLogOutline {
    pub run_id: String,
    pub phase_id: String,
    pub scope: GraduationLogPassScope,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub steps: Vec<GraduationLogStep>,
    pub spans: Vec<GraduationLogSpan>,
    pub protocol_count: u64,
    /// GRS-FR-CVXF: whether a turn of the scope goes on.
    pub live: bool,
    pub latest_sequence: u64,
    pub status: String,
    pub failure: Option<GraduationLogFailure>,
}

/// GRS-FR-MOSR: the outline of the whole scope.
pub fn read_outline(read: &ScopeRead<'_>) -> GraduationLogOutline {
    let mut outline = GraduationLogOutline {
        run_id: read.run_id.to_string(),
        phase_id: read.phase_id.to_string(),
        scope: read.scope.clone(),
        started_at: None,
        ended_at: None,
        steps: Vec::new(),
        spans: Vec::new(),
        protocol_count: 0,
        live: read.live,
        latest_sequence: read.latest_sequence(),
        status: STATUS_EMPTY.to_string(),
        failure: None,
    };
    let folded = match read.folded() {
        Ok(folded) => folded,
        Err(unread) => {
            outline.status = unread.status.to_string();
            outline.failure = unread.failure.map(|failure| *failure);
            return outline;
        }
    };
    if !folded.rows.is_empty() {
        outline.status = STATUS_AVAILABLE.to_string();
    }
    // A row of a subagent stands under its call, and is counted there.
    let own = || folded.rows.iter().filter(|row| row.parent.is_none());
    outline.protocol_count = own().filter(|row| row.row_type == RowType::Protocol).count() as u64;
    outline.spans = own()
        .filter(|row| row.row_type == RowType::Call)
        .filter_map(|row| {
            let call = row.call.as_ref()?;
            Some(GraduationLogSpan {
                sequence: row.sequence,
                step: row.step.map(|at| folded.steps[at].title.clone()),
                tool: call.tool.clone(),
                title: call.title.clone(),
                target: call.target.clone(),
                outcome: call.outcome.as_str(),
                exit_code: call.exit_code,
                started_at: row.at.clone(),
                ended_at: call.ended_at.clone(),
            })
        })
        .collect();
    outline.steps = steps_of(&folded);
    outline.started_at = folded.first_at.clone();
    outline.ended_at = folded.last_at.clone();
    outline
}

/// The first row of a step, and the count of its calls.
fn rows_of(folded: &Folded, step: Option<usize>) -> (Option<u64>, u64) {
    let shown =
        |row: &&Row| row.parent.is_none() && row.step == step && row.row_type != RowType::Protocol;
    let first = folded.rows.iter().find(shown).map(|row| row.sequence);
    let calls =
        folded.rows.iter().filter(shown).filter(|row| row.row_type == RowType::Call).count();
    (first, calls as u64)
}

/// GRS-FR-NBJD: the steps in the order of the newest plan, with each dropped
/// step that owns a row before the first step whose rows began after its own.
fn steps_of(folded: &Folded) -> Vec<GraduationLogStep> {
    if folded.steps.is_empty() {
        return Vec::new();
    }
    let step_at = |at: usize| {
        let step = &folded.steps[at];
        let (first_sequence, call_count) = rows_of(folded, Some(at));
        GraduationLogStep {
            title: Some(step.title.clone()),
            status: if step.dropped { STATUS_DROPPED } else { status_id(step.status) },
            call_count,
            duration_ms: step.duration_ms,
            active_since: step.active_since.clone(),
            first_sequence,
        }
    };
    let mut out: Vec<GraduationLogStep> = folded.plan.iter().map(|at| step_at(*at)).collect();
    for (at, step) in folded.steps.iter().enumerate() {
        if !step.dropped {
            continue;
        }
        let dropped = step_at(at);
        let Some(first) = dropped.first_sequence else { continue };
        // A step that holds no row says nothing about the time of another.
        let after = |step: &GraduationLogStep| step.first_sequence.is_some_and(|at| at > first);
        let before = |step: &GraduationLogStep| step.first_sequence.is_some_and(|at| at < first);
        let place = out
            .iter()
            .position(after)
            .unwrap_or_else(|| out.iter().rposition(before).map_or(0, |at| at + 1));
        out.insert(place, dropped);
    }
    let (first_sequence, call_count) = rows_of(folded, None);
    if first_sequence.is_some() {
        out.insert(
            0,
            GraduationLogStep {
                title: None,
                status: STATUS_DONE,
                call_count,
                duration_ms: 0,
                active_since: None,
                first_sequence,
            },
        );
    }
    out
}

fn status_id(status: MilestoneStatus) -> &'static str {
    match status {
        MilestoneStatus::Pending => "pending",
        MilestoneStatus::InProgress => "in_progress",
        MilestoneStatus::Done => STATUS_DONE,
        MilestoneStatus::Skipped => "skipped",
    }
}
