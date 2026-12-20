//! Proof of delivery (`POD-proof-of-delivery.md`).
//!
//! After a `ready` review a run makes one more agent turn, the proof step, that
//! writes one HTML page about the work. The host commits that page alone on the
//! branch of the run. The proof is evidence, not a gate: a step that fails
//! records a missing page and never takes committed work back.
//!
//! The turn itself is driven from `driver::proof_step`, through the one dispatch
//! seam. This module holds what the step decides about a run, the Git writes of
//! the page, and the three commands.

use super::*;

pub mod commands;
pub mod git;
pub mod publish;

#[cfg(test)]
mod tests;

pub use commands::*;

/// POD-FR-AKZX: the page of the run is not missing.
pub const ERR_PROOF_NOT_MISSING: &str = "proof_not_missing";
/// POD-FR-AKZX: the branch of the run no longer exists.
pub const ERR_PROOF_TARGET_GONE: &str = "proof_target_gone";
/// POD-FR-AKZX: another run holds the queue of the run.
pub const ERR_QUEUE_BUSY: &str = "queue_busy";
/// POD-FR-PVYT, POD-FR-PPPU: the page of the run is not saved.
pub const ERR_PROOF_NOT_SAVED: &str = "proof_not_saved";
/// POD-FR-PPPU: the repository has no GitHub Pages site.
pub const ERR_PAGES_NOT_CONFIGURED: &str = "pages_not_configured";

/// POD-FR-LWJV: whether the proof step applies to the kind of `run`. It applies
/// to a draft run, a direct run, and an OpenSpec apply run, and to no merge,
/// pull, PR summary, propose, or rework run.
pub fn applies_to(run: &GraduationRun) -> bool {
    if run.is_merge() || run.is_pull() || run.is_pr_summary() {
        return false;
    }
    match run.openspec.as_ref() {
        None => true,
        Some(_) => run.is_change_apply(),
    }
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

/// POD-FR-LWJV, POD-FR-AUVH, POD-FR-JUWC: whether the run makes a proof step
/// after the commit of its `ready` review.
pub fn step_applies<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) -> bool {
    applies_to(run) && setting_on(app)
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

/// POD-FR-JZRN: the commit message of the page.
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
