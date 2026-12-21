//! MPR-FR-VMXC, MPR-FR-BUTS, MPR-FR-GZSQ: the source of an accept, and the one
//! write of the Flow file for an accepted row of a `file` source, after the
//! stories file of a new feature.

use super::applying::Applied;
use super::errors::{
    error, no_project, ERR_FLOW_INVALID, ERR_FLOW_WRITE_FAILED, ERR_NO_DELIVERY_SOURCE,
};
use super::model::{MapPlanError, MapPlanProposal, PlanSource, RowError};
use crate::delivery::source::{load_settings, resolve_local, Resolved};
use crate::flow_validation::ValidationReport;
use crate::logging::{Domain, BUFFER};
use crate::project::ProjectState;

/// MPR-FR-VMXC: the delivery source of the project at the accept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SourceNow {
    Github,
    File(String),
}

impl SourceNow {
    pub(super) fn kind(&self) -> PlanSource {
        match self {
            Self::Github => PlanSource::Github,
            Self::File(_) => PlanSource::File,
        }
    }
}

/// MPR-FR-VMXC: the source of the open project, read from disk. A source that
/// resolves to `none` is `no_delivery_source`. The configuration of a GitHub
/// source is checked by its write path.
pub(super) fn source_now(project: &ProjectState) -> Result<SourceNow, MapPlanError> {
    let root = project.require_root().map_err(|_| no_project())?;
    let (_, resolved) = resolve_local(&root).map_err(|e| error(&e.code, &e.message))?;
    match resolved {
        Resolved::Github { .. } => Ok(SourceNow::Github),
        Resolved::File { flow_id } => Ok(SourceNow::File(flow_id)),
        Resolved::None { .. } => {
            Err(error(ERR_NO_DELIVERY_SOURCE, "The project has no delivery source."))
        }
    }
}

fn failed(code: &str, message: String) -> Applied {
    Applied::Failed(RowError { code: code.to_string(), message, ..RowError::default() }, None)
}

/// MPR-FR-BUTS: the message of a `flow_invalid` row: each violation with its
/// code, in the order of the report.
pub(super) fn report_message(report: &ValidationReport) -> String {
    let lines: Vec<String> =
        report.violations.iter().map(|v| format!("{}: {}", v.code, v.message)).collect();
    format!("The Flow would not be valid after the change. {}", lines.join("; "))
}

/// MPR-FR-PKMR to MPR-FR-BUTS: apply the row at `at` to the Flow file
/// `flow_id`, with one validation and one write of the whole file. A failure
/// is not retryable, writes nothing, and records no progress.
pub(super) fn apply_flow_row<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project: &ProjectState,
    flow_id: &str,
    proposal: &MapPlanProposal,
    at: usize,
) -> Applied {
    let Ok(root) = project.require_root() else {
        return Applied::Refused(no_project());
    };
    let settings = match load_settings(&root) {
        Ok(settings) => settings,
        Err(e) => return Applied::Refused(error(&e.code, &e.message)),
    };
    let mut doc = match crate::delivery::source::publish::read_valid_flow(&root, flow_id) {
        Ok(doc) => doc,
        Err(e) => {
            let message = e.report.as_ref().map(report_message).unwrap_or(e.message);
            return failed(ERR_FLOW_INVALID, message);
        }
    };
    let outcome = match super::flow_rows::apply_to_document(&mut doc, &settings, proposal, at) {
        Ok(outcome) => outcome,
        Err(row_error) => {
            log(app, "refused", &row_error.code);
            return Applied::Failed(row_error, None);
        }
    };
    let body = match serde_json::to_string_pretty(&doc) {
        Ok(body) => body,
        Err(_) => return failed(ERR_FLOW_WRITE_FAILED, "The Flow could not be written.".into()),
    };
    // MPR-FR-BUTS, FGV-FR-02: the result is validated before the write.
    let report = crate::flow_validation::validate(&body);
    if !report.valid {
        log(app, "invalid", ERR_FLOW_INVALID);
        return failed(ERR_FLOW_INVALID, report_message(&report));
    }
    // MPR-FR-GZSQ: the stories file of a new feature is written before the
    // Flow, so the Flow never names a file that is not on disk.
    if let Some(file) = &outcome.file {
        if let Err(reason) =
            crate::artifacts::save_artifact_contents_blocking(app, &file.path, &file.body)
        {
            log(app, "file_write_failed", ERR_FLOW_WRITE_FAILED);
            return failed(ERR_FLOW_WRITE_FAILED, reason);
        }
    }
    if let Err(reason) =
        crate::artifacts::save_artifact_contents_blocking(app, flow_id, &format!("{body}\n"))
    {
        log(app, "write_failed", ERR_FLOW_WRITE_FAILED);
        return failed(ERR_FLOW_WRITE_FAILED, reason);
    }
    log(app, "written", "");
    Applied::Done(Box::new(outcome.result))
}

/// One record of a Flow write. It names the outcome and the code, and never an
/// item name or a path inside the plan.
fn log<R: tauri::Runtime>(app: &tauri::AppHandle<R>, outcome: &str, code: &str) {
    let fields = crate::log_fields! { "outcome" => outcome, "code" => code };
    if outcome == "written" {
        crate::logging::log_info(app, &BUFFER, &[Domain::Backend], "map plan flow row", fields);
    } else {
        crate::logging::log_warn(app, &BUFFER, &[Domain::Backend], "map plan flow row", fields);
    }
}
