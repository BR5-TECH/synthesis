//! `RTC-task-coverage-tools.md`: `read_task_coverage` and
//! `report_task_coverage`. Each one calls the operation of
//! `TCV-task-coverage.md` and holds no rule of its own.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::queue::portable;
use super::reads::{read_tool, Base};
use super::refusal::FactoryToolRefusal;
use super::*;
use crate::comments::Participant;
use crate::factory::coverage::model::{
    CoverageInput, CoverageReport, CoverageStatus, TaskCoverage,
};
use crate::factory::coverage::{read_input, record_impl, RecordError};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::logging::{LogBuffer, LogSink, BUFFER};

/// RTC contract surface: `read_task_coverage` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct ReadTaskCoverageArgs {
    pub feature_id: String,
}

fn read<R: Runtime>(
    app: &AppHandle<R>,
    args: ReadTaskCoverageArgs,
) -> Result<CoverageInput, FactoryToolRefusal> {
    read_input(app, &BUFFER, &LiveEffects, args.feature_id.trim())
        .map_err(|e| FactoryToolRefusal::of_feature(&e))
}

read_tool!(
    ReadTaskCoverageTool,
    READ_TASK_COVERAGE,
    READ_TASK_COVERAGE_DESCRIPTION,
    ReadTaskCoverageArgs,
    CoverageInput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "feature_id": { "type": "string", "description": "The id of a feature of the plan, as the Factory state gives it." },
        },
        "required": ["feature_id"],
    }),
    read
);

/// RTC contract surface: `report_task_coverage` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct ReportTaskCoverageArgs {
    pub feature_id: String,
    #[serde(flatten)]
    pub report: CoverageReport,
}

/// RTC-FR-HRHR: what the application computed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportTaskCoverageOutput {
    pub status: CoverageStatus,
    pub open: Vec<String>,
    pub unused: Vec<String>,
    pub missing: Vec<String>,
    pub unread: Vec<String>,
    pub not_judged: Vec<String>,
}

impl From<TaskCoverage> for ReportTaskCoverageOutput {
    fn from(result: TaskCoverage) -> Self {
        use crate::factory::coverage::model::AnswerState::Covered;
        let open = result.requirements.iter().filter(|a| a.checked.state != Covered);
        let other = result.other.iter().filter(|o| o.checked.state != Covered);
        ReportTaskCoverageOutput {
            open: open.map(|a| a.id.clone()).chain(other.map(|o| o.text.clone())).collect(),
            not_judged: result.not_judged.into_iter().map(|n| n.item_id).collect(),
            status: result.status,
            unused: result.unused,
            missing: result.missing,
            unread: result.unread,
        }
    }
}

/// `report_task_coverage` (RTC-FR-HRHR to RTC-FR-QZJV). It is bound to the
/// agent of one turn, whose handle the result keeps (TLC-FR-15).
pub struct ReportTaskCoverageTool<R: Runtime> {
    app: AppHandle<R>,
    author: Participant,
    buffer: &'static LogBuffer,
}

impl<R: Runtime> ReportTaskCoverageTool<R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    pub fn new(app: AppHandle<R>, author: Participant) -> Self {
        ReportTaskCoverageTool { app, author, buffer: &BUFFER }
    }

    /// The same tool, reporting into `buffer`.
    #[cfg(test)]
    pub fn with_buffer(mut self, buffer: &'static LogBuffer) -> Self {
        self.buffer = buffer;
        self
    }

    /// The whole call, with its record (RTC-FR-FERK).
    pub fn run(
        &self,
        args: ReportTaskCoverageArgs,
    ) -> Result<ReportTaskCoverageOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.report(args);
        log_outcome(&self.app, self.buffer, REPORT_TASK_COVERAGE, started, &outcome);
        outcome
    }

    fn report(
        &self,
        args: ReportTaskCoverageArgs,
    ) -> Result<ReportTaskCoverageOutput, FactoryToolRefusal> {
        let agent = match &self.author {
            Participant::Agent { handle, .. } => handle.as_str(),
            Participant::Human { login, .. } => login.as_str(),
        };
        let feature_id = args.feature_id.trim();
        record_impl(&self.app, self.buffer, &LiveEffects, feature_id, agent, args.report)
            .map(ReportTaskCoverageOutput::from)
            .map_err(|e| match e {
                RecordError::Factory(e) => FactoryToolRefusal::of_feature(&e),
                RecordError::StaleBasis => FactoryToolRefusal::stale_basis(),
                RecordError::BadReport(problems) => FactoryToolRefusal::bad_report(&problems),
            })
    }
}

/// The JSON Schema of one answer, with its own first field.
fn answer_schema(field: &str, description: &str) -> serde_json::Value {
    let mut properties = serde_json::json!({
        "state": { "type": "string", "enum": ["covered", "partial", "not_covered"] },
        "sources": {
            "type": "array",
            "items": { "type": "string" },
            "description": "What covers it: ids of change requests or of their tasks, or paths of specifications that state it already. Empty for `not_covered`.",
        },
        "evidence": { "type": "string", "description": "A quote of 4 words or more, copied from the text of the source, at most 300 characters. Not for `not_covered`." },
        "missing": { "type": "string", "description": "What is not covered, at most 300 characters. Needed for `partial`." },
    });
    properties[field] = serde_json::json!({ "type": "string", "description": description });
    serde_json::json!({ "type": "object", "properties": properties, "required": [field, "state"] })
}

portable!(
    ReportTaskCoverageTool,
    REPORT_TASK_COVERAGE,
    REPORT_TASK_COVERAGE_DESCRIPTION,
    ReportTaskCoverageArgs,
    ReportTaskCoverageOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "feature_id": { "type": "string", "description": "The id of the feature." },
            "basis": { "type": "string", "description": "The `basis` of the `read_task_coverage` that you judged." },
            "requirements": {
                "type": "array",
                "description": "One answer for each requirement of `read_task_coverage`.",
                "items": answer_schema("id", "The id of the requirement, for example S2.1."),
            },
            "other": {
                "type": "array",
                "description": "Requirements that the text of the ticket states and that are not in the list, for example in its scope.",
                "items": answer_schema("text", "The requirement in one sentence, at most 500 characters."),
            },
        },
        "required": ["feature_id", "basis", "requirements"],
    })
);
