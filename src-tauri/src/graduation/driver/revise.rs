//! What a review that asks for changes does to a run: the next pass, or the
//! rest for the author (`../ai/GRL-graduation-loop.md` GRL-FR-GQAB,
//! GRL-FR-ARPX).

use super::drive::Step;
use super::turns::rest_for_author;
use super::verdicts::compose_instruction;
use super::*;
use crate::graduation::ReviewFinding;

/// AWK-FR-EDVC: a `ready` review left a conflict marker, so the verdict is one
/// that asks for the paths to be settled.
pub(super) fn revise_for_markers<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    paths: Vec<String>,
) -> Step {
    let mut verdict = ReviewVerdict {
        prior_findings: run
            .observability
            .passes
            .last()
            .map(|record| record.prior_findings.clone())
            .unwrap_or_default(),
        verdict: ReviewOutcome::Revise,
        rationale: "A conflict marker still stands in a path Git could not merge.".to_string(),
        findings: vec![ReviewFinding {
            id: None,
            kind: None,
            severity: ReviewSeverity::Critical,
            description: format!("A conflict marker still stands in {}.", paths.join(", ")),
            affected_files: paths,
            correction: "Settle each of these paths so that one version stands and no conflict marker remains."
                .to_string(),
        }],
    };
    let pass = run.pass();
    run.checkpoint.record_findings(pass, &mut verdict, false);
    revise_or_rest(app, run, &verdict)
}

/// GRL-FR-GQAB / GRL-FR-ARPX: a review that asked for changes starts the next
/// pass while the budget holds one, and rests the run for the author where it
/// does not.
///
/// A merge run reaches this from a `ready` review too, where the apply found a
/// conflict marker the review missed (GRL-FR-NDHW). The findings of `verdict`
/// are in the findings ledger already.
pub(super) fn revise_or_rest<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    verdict: &ReviewVerdict,
) -> Step {
    // GRL-FR-GQAB: the open findings travel whole into the next work turn.
    let instruction = compose_instruction(run.checkpoint.open_findings());
    // GXD-FR-WRVH: the findings join the run's review history, with the pass of
    // the review that found them.
    let pass = run.pass();
    run.checkpoint.review_history.extend(
        verdict
            .findings
            .iter()
            .map(|finding| ReviewHistoryEntry { pass, finding: finding.clone() }),
    );
    let at = crate::notes::now_rfc3339();
    run.observability.settle_pass(verdict, false, Some(instruction.clone()), at);
    run.checkpoint.loop_instruction = Some(instruction);

    if run.pass() >= run.checkpoint.pass_limit.max(1) {
        rest_for_author(app, run);
        return Step::Stop;
    }
    // GRL-FR-ARPX: this is the one place a pass advances.
    run.checkpoint.pass = run.pass() + 1;
    let _ = crate::graduation::save_run_logged(app, run, "drive::revise_or_rest");
    let _ = transitions::enter_stage(
        app,
        run,
        observability::GraduationVisualStage::Working,
        observability::StageReason::ReviewRevision,
    );
    Step::Continue
}
