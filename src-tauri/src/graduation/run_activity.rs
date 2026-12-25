//! FTL-FR-HPOX, FTL-FR-UWSG, MNT-FR-CEDX: what the agent of a run did in one
//! pass, from the rows of the run log (`GRS-graduation-run-log-storage.md`). It
//! holds no output of a call, no patch, and no text of a source file.

use serde::Serialize;

use super::logs::row_read::ScopeRead;
use super::logs::rows::{millis_between, Folded, Row, RowOutcome, RowType};
use super::logs::GraduationLogPassScope;
use super::*;
use crate::tools::milestone_tool::MilestoneStatus;

/// FTL-FR-HPOX: the longest text of one row.
const MAX_TEXT: usize = 200;
/// MNT-FR-CEDX: the kinds that a protocol agent writes for its calls. It
/// delivers no facts of a call (EAC-FR-IACL), so each record is a step.
const CALL_KINDS: [&str; 4] = ["tool_call", "tool_result", "command", "file_change"];

/// Whether an event row stands for a call with no facts.
fn is_bare_call(row: &Row) -> bool {
    row.row_type == RowType::Event && CALL_KINDS.contains(&row.kind.as_str())
}

/// One message, or one call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRow {
    /// `working` or `review`.
    pub phase: &'static str,
    pub sequence: u64,
    pub at: String,
    /// `message` or `call`.
    pub kind: &'static str,
    /// The first characters of a message, or the description of a call.
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The command or the path of a call.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// MNT contract surface `repeated_failure`: the whole command of a shell
    /// call. It stays in the backend.
    #[serde(skip)]
    pub command: Option<String>,
}

/// One step of the plan of the agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityStep {
    pub title: String,
    pub status: MilestoneStatus,
}

/// The last step of a pass: a message, or a call that started or ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastStep {
    pub sequence: u64,
    pub at: String,
}

/// The activity of one pass.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunActivity {
    pub run_id: String,
    pub pass: u32,
    /// Whether a turn of the pass goes on.
    pub live: bool,
    pub rows: Vec<ActivityRow>,
    pub last_step: Option<LastStep>,
    pub plan: Vec<ActivityStep>,
}

fn cut(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= MAX_TEXT {
        return flat;
    }
    format!("{}…", flat.chars().take(MAX_TEXT).collect::<String>())
}

/// A row as the activity answers it, or `None` for a record that is no step.
fn row_of(phase: &'static str, row: &Row, now: &str) -> Option<ActivityRow> {
    let base = ActivityRow {
        phase,
        sequence: row.sequence,
        at: row.at.clone(),
        kind: "message",
        text: cut(&row.text),
        tool: None,
        target: None,
        outcome: None,
        exit_code: None,
        duration_ms: None,
        command: None,
    };
    match (row.row_type, row.call.as_ref()) {
        (RowType::Message, _) => Some(base),
        _ if is_bare_call(row) => Some(ActivityRow { kind: "call", ..base }),
        (RowType::Call, Some(call)) => {
            let running = call.outcome == RowOutcome::Running;
            let end = if running { Some(now) } else { call.ended_at.as_deref() };
            Some(ActivityRow {
                kind: "call",
                text: call.title.as_deref().map(cut).unwrap_or_default(),
                tool: Some(call.tool.clone()),
                target: call.target.as_deref().map(cut),
                outcome: Some(call.outcome.as_str()),
                exit_code: call.exit_code,
                duration_ms: end.map(|end| millis_between(&row.at, end)),
                command: call.command().map(str::to_string),
                ..base
            })
        }
        _ => None,
    }
}

/// MNT-FR-CEDX: the newest step of the rows: the start of a message or of a
/// call, or the end of a call.
fn last_step_of(rows: &[Row]) -> Option<LastStep> {
    rows.iter()
        .filter(|r| matches!(r.row_type, RowType::Message | RowType::Call) || is_bare_call(r))
        .map(|r| {
            let ended = r.call.as_ref().and_then(|c| c.ended_at.clone());
            LastStep { sequence: r.updated_sequence, at: ended.unwrap_or_else(|| r.at.clone()) }
        })
        .max_by(|a, b| a.at.cmp(&b.at).then(a.sequence.cmp(&b.sequence)))
}

/// Join the folds of the phases of one pass, in the order of their instants: a
/// proof turn writes to the phase `working` after the review.
fn activity_of(
    run_id: &str,
    pass: u32,
    folds: &[(&'static str, &Folded)],
    now: &str,
) -> RunActivity {
    let mut out = RunActivity { run_id: run_id.to_string(), pass, ..RunActivity::default() };
    for (phase, fold) in folds {
        out.rows.extend(fold.rows.iter().filter_map(|row| row_of(phase, row, now)));
        if let Some(step) = last_step_of(&fold.rows) {
            if out.last_step.as_ref().is_none_or(|last| last.at <= step.at) {
                out.last_step = Some(step);
            }
        }
        if !fold.plan.is_empty() {
            out.plan = fold
                .plan
                .iter()
                .map(|at| &fold.steps[*at])
                .map(|s| ActivityStep { title: cut(&s.title), status: s.status })
                .collect();
        }
    }
    out.rows.sort_by(|a, b| a.at.cmp(&b.at));
    out
}

/// FTL-FR-HPOX: the activity of the named pass, or of the pass that the run
/// stands at. An unknown run is `run_not_found`.
pub fn run_activity<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    pass: Option<u32>,
) -> Result<RunActivity, String> {
    let fs = store_fs(app)?;
    let paths = logs::paths_for(app, &run.id)?;
    let pass = pass.unwrap_or_else(|| run.pass());
    let scope = GraduationLogPassScope::Pass { pass };
    let live_phase = match run.state {
        GraduationRunState::Working | GraduationRunState::Proving => "working",
        GraduationRunState::Reviewing => "review",
        _ => "",
    };
    let mut folds = Vec::new();
    for phase in ["working", "review"] {
        let read = ScopeRead {
            fs: &fs,
            paths: &paths,
            indexes: &run.logs,
            run_id: &run.id,
            phase_id: phase,
            scope: &scope,
            live: phase == live_phase && pass == run.pass(),
        };
        // A stream that cannot be read has no row: the log window names the
        // damage, and the agent reads that nothing is there.
        if let Ok(fold) = read.folded() {
            folds.push((phase, fold));
        }
    }
    let folds: Vec<(&'static str, &Folded)> = folds.iter().map(|(p, f)| (*p, f.as_ref())).collect();
    let mut activity = activity_of(&run.id, pass, &folds, &crate::notes::now_rfc3339_millis());
    activity.live = run.live_turn.is_some() && pass == run.pass();
    Ok(activity)
}

#[cfg(test)]
mod tests {
    use super::super::logs::rows::fold;
    use super::*;
    use serde_json::json;

    fn folded(records: &[serde_json::Value], live: bool) -> Folded {
        fold(records.iter().map(|r| serde_json::from_value(r.clone()).unwrap()), live)
    }

    // FTL-FR-HPOX, FTL-FR-UWSG, MNT-FR-CEDX: a call is one row with its outcome
    // and its duration, and a call that runs has the elapsed time. Only a shell
    // call has a command, whole. The progress of a call is no step.
    #[test]
    fn a_call_is_one_row_and_its_progress_is_no_step() {
        let long = format!("pnpm {}", "x".repeat(300));
        let call = |sequence: u64, at: &str, kind: &str, call: serde_json::Value| json!({ "sequence": sequence, "at": at, "kind": kind, "summary": "", "call": call });
        let records = [
            call(
                1,
                "2026-12-25T10:01:00Z",
                "tool_call",
                json!({ "id": "a", "event": "started", "tool": "Bash", "shell": true, "target": long }),
            ),
            call(
                2,
                "2026-12-25T10:03:00Z",
                "tool_result",
                json!({ "id": "a", "event": "ended", "outcome": "failed" }),
            ),
            call(
                3,
                "2026-12-25T10:03:10Z",
                "tool_call",
                json!({ "id": "b", "event": "started", "tool": "Edit", "target": "a.ts" }),
            ),
            call(
                4,
                "2026-12-25T10:03:20Z",
                "tool_result",
                json!({ "id": "b", "event": "ended", "outcome": "failed" }),
            ),
            call(
                5,
                "2026-12-25T10:04:00Z",
                "tool_call",
                json!({ "id": "c", "event": "started", "tool": "Bash", "shell": true, "target": "pnpm dev" }),
            ),
            json!({ "sequence": 6, "at": "2026-12-25T10:09:00Z", "kind": "diagnostic", "summary": "still running" }),
        ];
        let fold = folded(&records, true);
        let activity = activity_of("g1", 1, &[("working", &fold)], "2026-12-25T10:10:00Z");
        let found: Vec<_> = activity
            .rows
            .iter()
            .map(|r| (r.outcome, r.duration_ms, r.command.as_deref()))
            .collect();
        assert_eq!(
            found,
            [
                (Some("failed"), Some(120_000), Some(long.as_str())),
                (Some("failed"), Some(10_000), None),
                (Some("running"), Some(360_000), Some("pnpm dev")),
            ]
        );
        assert_eq!(activity.rows[0].target.as_ref().unwrap().chars().count(), MAX_TEXT + 1);
        assert_eq!(activity.last_step.unwrap().at, "2026-12-25T10:04:00Z");
    }

    // FTL-FR-HPOX, MNT-FR-CEDX: a long message is cut, and a record that is no
    // step gives no row and is no last step.
    #[test]
    fn a_message_is_cut_and_a_diagnostic_is_no_step() {
        let long = "x".repeat(300);
        let records = [
            json!({ "sequence": 1, "at": "2026-12-25T10:00:00Z", "kind": "started" }),
            json!({ "sequence": 2, "at": "2026-12-25T10:00:10Z", "kind": "message", "summary": long }),
            json!({ "sequence": 3, "at": "2026-12-25T10:09:00Z", "kind": "diagnostic",
                "summary": "still running" }),
        ];
        let fold = folded(&records, true);
        let activity = activity_of("g1", 2, &[("working", &fold)], "2026-12-25T10:10:00Z");
        assert_eq!(activity.rows.len(), 1, "{:?}", activity.rows);
        assert_eq!(activity.rows[0].text.chars().count(), MAX_TEXT + 1);
        assert_eq!(activity.last_step.unwrap().at, "2026-12-25T10:00:10Z", "no diagnostic");
    }

    // MNT-FR-CEDX, FTL-FR-HPOX: a protocol agent delivers no facts of a call. Its
    // records of calls are steps, and its other events are none.
    #[test]
    fn a_call_with_no_facts_is_a_step() {
        let of = |sequence: u64, minute: u32, kind: &str| {
            json!({ "sequence": sequence, "at": format!("2026-12-25T10:{minute:02}:00Z"),
                "kind": kind, "summary": "Run the tests" })
        };
        let fold =
            folded(&[of(1, 1, "tool_call"), of(2, 2, "command"), of(3, 9, "diagnostic")], true);
        let activity = activity_of("g1", 1, &[("working", &fold)], "2026-12-25T10:10:00Z");
        let found: Vec<_> = activity.rows.iter().map(|r| (r.kind, r.text.as_str())).collect();
        assert_eq!(found, [("call", "Run the tests"); 2]);
        assert_eq!(activity.last_step.unwrap().at, "2026-12-25T10:02:00Z");
    }

    // MNT-FR-CEDX: a proof turn writes to the phase `working` after the review of
    // the pass, so the newest step is in the first fold.
    #[test]
    fn the_last_step_is_the_newest_one_of_both_phases() {
        let said = |sequence: u64, at: &str| json!({ "sequence": sequence, "at": at, "kind": "message", "summary": "M" });
        let working =
            folded(&[said(1, "2026-12-25T10:00:00Z"), said(9, "2026-12-25T10:30:00Z")], true);
        let review = folded(&[said(5, "2026-12-25T10:20:00Z")], false);
        let folds = [("working", &working), ("review", &review)];
        let activity = activity_of("g1", 1, &folds, "2026-12-25T10:31:00Z");
        let order: Vec<u64> = activity.rows.iter().map(|r| r.sequence).collect();
        assert_eq!(order, [1, 5, 9], "the newest rows are the last ones");
        let last = activity.last_step.unwrap();
        assert_eq!((last.sequence, last.at.as_str()), (9, "2026-12-25T10:30:00Z"));
    }
}
