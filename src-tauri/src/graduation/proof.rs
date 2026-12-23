//! Proof of delivery (`POD-proof-of-delivery.md`).
//!
//! After a `ready` review a run of a draft makes one more agent turn, the proof
//! step, that writes one HTML page about the work. The host stores that page
//! beside the source draft of the run (DRS-FR-SIMY), so the proof outlives the
//! branch of the run. The proof is evidence, not a gate: a step that fails
//! records a missing page and never takes committed work back. No agent
//! receives the page (POD-FR-DEGH).
//!
//! The turn itself is driven from `driver::proof_step`, through the one dispatch
//! seam. This module holds what the step decides about a run, [`status`] what a
//! tab shows of a proof, and [`commands`] the commands.

use super::*;

pub mod commands;
pub mod git;
pub mod publish;
pub mod status;

#[cfg(test)]
mod tests;

pub use commands::*;
pub use status::{ProofStatus, ProofStatusState};

/// POD-FR-AKZX: the page of the run is not missing.
pub const ERR_PROOF_NOT_MISSING: &str = "proof_not_missing";
/// POD-FR-AKZX: the branch of the run no longer exists.
pub const ERR_PROOF_TARGET_GONE: &str = "proof_target_gone";
/// POD-FR-AKZX: another run holds the queue of the run.
pub const ERR_QUEUE_BUSY: &str = "queue_busy";
/// POD-FR-AKZX: the run has no source draft.
pub const ERR_PROOF_NO_DRAFT: &str = "proof_no_draft";
/// POD-FR-AKZX: the draft holds the proof of a run that was created later.
pub const ERR_PROOF_SUPERSEDED: &str = "proof_superseded";
/// POD-FR-PVYT, POD-FR-PPPU, POD-FR-QNZY: the page is not saved.
pub const ERR_PROOF_NOT_SAVED: &str = "proof_not_saved";
/// POD-FR-PVYT: the draft holds the proof of another run.
pub const ERR_PROOF_REPLACED: &str = "proof_replaced";
/// POD-FR-REEG: the proof is not yet on this machine.
pub const ERR_PROOF_NOT_HERE: &str = "proof_not_here";
/// POD-FR-PPPU: the repository has no GitHub Pages site.
pub const ERR_PAGES_NOT_CONFIGURED: &str = "pages_not_configured";

/// POD-FR-LWJV: whether the proof step applies to the kind of `run`. It applies
/// to a draft run on a stream and to an OpenSpec apply run, and to no direct,
/// merge, pull, PR summary, propose, or rework run. The run also needs a source
/// draft ([`source_draft`]).
pub fn applies_to(run: &GraduationRun) -> bool {
    if run.is_direct() || run.is_merge() || run.is_pull() || run.is_pr_summary() {
        return false;
    }
    match run.openspec.as_ref() {
        None => true,
        Some(_) => run.is_change_apply(),
    }
}

/// POD-FR-WMGJ: the source draft of `run`, the draft that keeps its proof, or
/// `None` where the step does not apply to the run or the draft is not in the
/// project.
pub fn source_draft<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Option<String> {
    if !applies_to(run) {
        return None;
    }
    let id = match change_of(app, run) {
        Some(change) => propose_draft(app, run, &change)?,
        None => run.input.draft_id.clone(),
    };
    let root = crate::factory::settings::project_root(app).ok()?;
    crate::drafts::draft_dir(&root, &id).ok().map(|_| id)
}

/// POD-FR-WMGJ, POD-FR-YQXC: the OpenSpec change that `run` proves: the change
/// of an apply run, also for a send-back run that corrects one.
pub fn change_of<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Option<String> {
    let queue = crate::graduation::queue::project_queue(app);
    change_among(queue.as_ref().map_or(&[], |queue| &queue.runs), run)
}

/// [`change_of`] over the runs of the project. A send-back run carries no
/// `openspec` data (GRD-FR-VKEN), so the walk follows the runs it corrects. The
/// count of runs bounds the walk.
pub fn change_among(runs: &[GraduationRun], run: &GraduationRun) -> Option<String> {
    let mut at = run;
    for _ in 0..=runs.len() {
        if at.is_change_apply() {
            return at.openspec.as_ref().map(|data| data.change.clone());
        }
        let from = at.sent_back_from_run_id.as_deref()?;
        at = runs.iter().find(|other| other.id == from)?;
    }
    None
}

/// POD-FR-WMGJ: the draft of the newest propose run that wrote `change`, the
/// change of `run`: on the stream of `run`, or with its commit at the head of
/// that stream.
fn propose_draft<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    change: &str,
) -> Option<String> {
    let queue = crate::graduation::queue::project_queue(app)?;
    let mut candidates: Vec<&GraduationRun> = queue
        .runs
        .iter()
        .filter(|other| {
            other.state != GraduationRunState::Discarded
                && !other.commits.is_empty()
                && !other.input.draft_id.is_empty()
                && other.openspec.as_ref().is_some_and(|data| {
                    data.phase == crate::graduation::openspec_start::PHASE_PROPOSE
                        && data.change == change
                })
        })
        .collect();
    candidates.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let head = crate::graduation::target_worktree(app, run);
    candidates
        .into_iter()
        .find(|other| {
            other.stream_id == run.stream_id
                || head.as_deref().is_some_and(|worktree| git::head_holds(worktree, other))
        })
        .map(|other| other.input.draft_id.clone())
}

/// POD-FR-AUVH: the test switch of the proof step.
///
/// The scripted suites of the loop predate the proof step and script each turn
/// they expect, so in a test build the step is off unless a test manages this
/// switch. `Some(on)` sets the step on or off. `None` reads the project setting
/// as production does.
#[cfg(test)]
pub struct ProofSwitch(pub Option<bool>);

/// POD-FR-AUVH: whether the project setting `proofOfDelivery` is on. A store
/// that cannot be read takes the default, `true`, and the cause is logged.
pub fn setting_on<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    #[cfg(test)]
    match app.try_state::<ProofSwitch>().map(|switch| switch.0) {
        Some(Some(on)) => return on,
        Some(None) => {}
        None => return false,
    }
    let read = crate::factory::settings::project_root(app)
        .and_then(|root| crate::factory::settings::read_record(&root));
    match read {
        Ok(record) => record.proof_of_delivery,
        Err(error) => {
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "proof of delivery read no setting and used the default",
                log_fields! { "code" => error.code },
            );
            true
        }
    }
}

/// POD-FR-LWJV, POD-FR-AUVH, POD-FR-JUWC: the source draft of the proof step
/// that `run` makes after the commit of its `ready` review, or `None` where it
/// makes no step.
pub fn step_applies<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Option<String> {
    if !setting_on(app) {
        return None;
    }
    let draft_id = source_draft(app, run);
    if draft_id.is_none() && applies_to(run) {
        let message = "proof of delivery makes no step";
        let fields = log_fields! { "reason" => "no_source_draft" };
        log_step(app, crate::logging::LogLevel::Info, message, &run.id, fields);
    }
    draft_id
}

/// POD-FR-IRCO: whether `bytes` start with an HTML document type or an `html`
/// element. Leading white space and a byte order mark are skipped, and the
/// names are compared without case.
pub fn is_html(bytes: &[u8]) -> bool {
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let start = text.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(text.len());
    let head: Vec<u8> = text[start..].iter().take(16).map(u8::to_ascii_lowercase).collect();
    let opens = |prefix: &[u8]| head.starts_with(prefix);
    if opens(b"<!doctype") {
        return head.get(9).is_some_and(|b| b.is_ascii_whitespace())
            && head[9..].iter().skip_while(|b| b.is_ascii_whitespace()).take(4).eq(b"html");
    }
    opens(b"<html") && head.get(5).is_some_and(|b| *b == b'>' || b.is_ascii_whitespace())
}

/// POD-FR-DSXH: the commit message of a published page.
pub fn proof_message(run: &GraduationRun) -> String {
    format!("Proof of delivery: {}", run.listing_name())
}

/// POD-FR-JFLC: one record of the step in the application log. It names the
/// run and the outcome, never the page text, a path of the change set, or a
/// token.
pub(crate) fn log_step<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    level: crate::logging::LogLevel,
    message: &str,
    run_id: &str,
    mut fields: crate::logging::Fields,
) {
    fields.insert("run_id".to_string(), run_id.into());
    logging::log(app, &BUFFER, level, &[Domain::Ai, Domain::Backend], message, fields);
}
