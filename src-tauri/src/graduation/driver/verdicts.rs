//! Reading a review's answer, and what the next work turn is told of it
//! (`GRL-graduation-loop.md` GRL-FR-VIAT, GRL-FR-AKGT, GRL-FR-VLZG,
//! GRL-FR-ECES, GRL-FR-BBYM, GRL-FR-GQAB).

use super::*;
use crate::graduation::{BehaviorCheck, FindingRecord, PriorCheck, PriorRefusal};

/// GRL-FR-VIAT: the verdict object of an answer, whatever it says.
fn parsed(execution: &AgentExecution) -> Option<ReviewVerdict> {
    let result = execution.response.as_ref()?.result.as_ref()?;
    serde_json::from_value(serde_json::Value::Object(result.clone())).ok()
}

/// GRL-FR-HXQP: the refusal of a review answer whose re-check of the open
/// findings is wrong. An answer that is no verdict has none here.
pub(super) fn prior_refusal(
    run: &GraduationRun,
    execution: &AgentExecution,
) -> Option<PriorRefusal> {
    if execution.process_outcome != ProcessOutcome::Completed {
        return None;
    }
    run.checkpoint.check_prior_findings(&parsed(execution)?).err()
}

/// GRL-FR-VIAT, GRL-FR-AKGT, GRL-FR-VLZG: the verdict a review turn answered
/// with, or `None` where the application refuses it.
pub(super) fn read_verdict(
    run: &GraduationRun,
    execution: &AgentExecution,
) -> Option<ReviewVerdict> {
    let verdict = parsed(execution)?;
    if verdict.rationale.trim().is_empty() {
        return None;
    }
    run.checkpoint.check_prior_findings(&verdict).ok()?;
    let to_correct = !verdict.findings.is_empty()
        || verdict.prior_findings.iter().any(PriorCheck::is_unresolved);
    match verdict.verdict {
        ReviewOutcome::Ready if !verdict.findings.is_empty() => None,
        ReviewOutcome::Revise if !to_correct => None,
        _ => Some(verdict),
    }
}

/// GRL-FR-FRNJ / GRL-FR-ECES: the run summary a `ready` verdict carries, read
/// on its own after the verdict.
///
/// A summary that is absent, blank in a field, or of another shape is dropped.
/// The verdict, its correction count and the run's next step do not change. A
/// `revise` verdict carries no summary.
pub(super) fn read_run_summary<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    verdict: &ReviewVerdict,
    execution: &AgentExecution,
) -> Option<crate::graduation::RunSummary> {
    if verdict.verdict != ReviewOutcome::Ready {
        return None;
    }
    let raw = execution.response.as_ref()?.result.as_ref()?.get("summary")?;
    let summary = crate::graduation::RunSummary::read(raw);
    if summary.is_none() {
        logging::log_info(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation dropped a run summary it could not read",
            log_fields! { "run_id" => run.id.clone() },
        );
    }
    summary
}

/// GRL-FR-BBYM: the behaviors a `ready` verdict carries, read on their own
/// after the verdict. Empty where it gives none, or none that can be read.
pub(super) fn read_behaviors<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    verdict: &ReviewVerdict,
    execution: &AgentExecution,
) -> Vec<BehaviorCheck> {
    let result = execution.response.as_ref().and_then(|r| r.result.as_ref());
    let raw = result.and_then(|r| r.get("behaviors")).filter(|raw| !raw.is_null());
    let Some(raw) = raw.filter(|_| verdict.verdict == ReviewOutcome::Ready) else {
        return Vec::new();
    };
    BehaviorCheck::read_list(raw).unwrap_or_else(|| {
        logging::log_info(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation dropped a list of behaviors it could not read",
            log_fields! { "run_id" => run.id.clone() },
        );
        Vec::new()
    })
}

/// GRL-FR-GQAB: findings of the open finding set, in its order, each with its
/// ID, and an unresolved one with the reviewer's note.
pub(crate) fn compose_instruction<'a>(
    findings: impl IntoIterator<Item = &'a FindingRecord>,
) -> String {
    let mut out = String::from("The review asked for these changes.\n");
    for (index, record) in findings.into_iter().enumerate() {
        let finding = &record.finding;
        out.push_str(&format!(
            "\n{}. {} [{}] {}\n   Correction: {}\n",
            index + 1,
            record.id(),
            finding.severity.as_str(),
            finding.description,
            finding.correction
        ));
        if !finding.affected_files.is_empty() {
            out.push_str(&format!("   Files: {}\n", finding.affected_files.join(", ")));
        }
        if let Some(note) = record.note.as_deref() {
            out.push_str(&format!("   Still wrong after a later review: {note}\n"));
        }
    }
    out
}
