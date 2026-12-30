//! DRT-FR-VPGK, DRT-FR-NVXD: another text of one open difference, after the author
//! asked for it. It decides nothing.

use tauri::{AppHandle, Runtime};

use super::answers::texts_too_long;
use super::deciding::act_lock;
use super::hld_edits::first_that_does_not_fit;
use super::model::{Answer, AnswerKey, DifferenceState, Kind, Recommended};
use super::{emit_changed, unknown_check, unknown_difference, update};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::store::home;
use crate::factory::settings::project_root;
use crate::factory::FactoryError;
use crate::logging::LogBuffer;

/// DRT refusals.
pub const ERR_BAD_REVISION: &str = "bad_revision";
pub const ERR_ALREADY_DECIDED: &str = "already_decided";
pub const ERR_BAD_EDIT: &str = "bad_edit";

/// What changes. At least one part is present.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Revision {
    pub statement: Option<String>,
    pub answer: Option<(AnswerKey, Answer)>,
    pub recommended: Option<Recommended>,
}

fn bad(message: impl Into<String>) -> FactoryError {
    FactoryError::new(ERR_BAD_REVISION, message)
}

/// DRF-FR-LZMS, DRF-FR-OCRO: the shape of a revision.
fn checked(mut revision: Revision) -> Result<Revision, FactoryError> {
    if revision == Revision::default() {
        return Err(bad("Give at least one of `statement`, `answer`, and `recommended`."));
    }
    let blank = |text: &str| text.trim().is_empty();
    if revision.statement.as_deref().is_some_and(blank) {
        return Err(bad("The `statement` is blank."));
    }
    if revision.recommended.as_ref().is_some_and(|r| blank(&r.reason)) {
        return Err(bad("The `reason` of `recommended` is blank."));
    }
    if let Some((_, answer)) = &mut revision.answer {
        answer.work = answer.work.take().filter(|work| !blank(work));
        if blank(&answer.label) || blank(&answer.consequence) {
            return Err(bad("The `answer` needs a `label` and a `consequence`."));
        }
        if answer.edits.is_empty() && answer.work.is_none() {
            return Err(bad("The `answer` needs an effect: `edits` of the HLD, `work`, or both."));
        }
    }
    let answer = revision.answer.as_ref().map(|(_, answer)| answer);
    let reason = revision.recommended.as_ref().map(|r| r.reason.as_str()).unwrap_or_default();
    let statement = revision.statement.as_deref().unwrap_or_default();
    let long = texts_too_long(("", statement), answer.as_slice(), reason);
    match long.first() {
        Some(problem) => Err(bad(format!("Write less: {problem}."))),
        None => Ok(revision),
    }
}

/// DRF-FR-KVRJ: whether the agent writes a new text of this difference now, because the
/// author asked for it on the page.
pub fn is_asked_for<R: Runtime>(app: &AppHandle<R>, check_id: &str, id: &str) -> bool {
    let Ok((_, file)) = super::load_home(app) else { return false };
    file.check(check_id).and_then(|check| check.difference(id)).is_some_and(|d| d.rewriting)
}

/// DRT-FR-VPGK: change one open difference.
pub fn revise_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    check_id: &str,
    id: &str,
    revision: Revision,
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "revise_drift");
    let run = || {
        let root = project_root(app)?;
        let home = home(app)?;
        let mut revision = checked(revision)?;
        let lock = act_lock(&home);
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        update(&home, |file| {
            let check = file.check_mut(check_id).ok_or_else(unknown_check)?;
            let found = check.difference_mut(id).ok_or_else(unknown_difference)?;
            if found.state != DifferenceState::Open {
                let message = "The author decided this difference already.";
                return Err(FactoryError::new(ERR_ALREADY_DECIDED, message));
            }
            if let Some((_, answer)) = &mut revision.answer {
                if let Some((at, reason)) = first_that_does_not_fit(&root, &mut answer.edits) {
                    let message = format!("Edit {} does not match: {reason}.", at + 1);
                    return Err(FactoryError::new(ERR_BAD_EDIT, message));
                }
            }
            if let Some(statement) = &revision.statement {
                found.statement = statement.trim().to_string();
            }
            match revision.answer.take() {
                Some((AnswerKey::Design, answer)) => found.answers.design = answer,
                Some((AnswerKey::Built, answer)) => found.answers.built = answer,
                None => {}
            }
            if let Some(recommended) = revision.recommended.take() {
                found.recommended = Some(recommended);
            }
            // DRF-FR-TESQ: an answer that now edits the HLD is not small any more.
            if found.kind == Kind::Small && !found.can_be_small() {
                found.kind = Kind::YourCall;
            }
            // DRF-FR-ODFD: the author decides on the new text.
            found.refresh_basis();
            Ok(())
        })
    };
    run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "check_id" => check_id });
    emit_changed(app, check_id);
    Ok(())
}
