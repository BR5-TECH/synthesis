//! A message of the author from a review turn reaches a work turn
//! (`RBU-run-branch-update.md` RBU-FR-TRVF, RBU-FR-LCAZ). A review turn has no
//! tool to update the branch and changes no file.

use super::*;
use crate::graduation::steering::{self, STATE_DELIVERED};
use crate::implementation_agents::SteeringSender;

/// The turn kind of a message that the author submitted during a review turn.
const REVIEW: &str = "review";

/// RBU-FR-TRVF: a review turn ended, so each message it did not read is
/// delivered. The caller writes the run next.
pub(crate) fn deliver_rest<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) {
    if run_can_update(run) {
        steering::deliver_queued_of_author(app, &run.id, REVIEW);
    }
}

/// The messages from a review turn that no work turn carried.
fn waiting(run: &GraduationRun) -> Vec<String> {
    let handed = &run.checkpoint.branch_update.handed_over;
    steering::delivered_for(run, REVIEW)
        .into_iter()
        .filter(|entry| entry.by == SteeringSender::Author && entry.state == STATE_DELIVERED)
        .filter(|entry| entry.turn_kind == REVIEW && !handed.contains(&entry.id))
        .map(|entry| entry.id.clone())
        .collect()
}

/// A work turn is dispatched, and its input carries each delivered message.
pub(crate) fn carried(run: &mut GraduationRun) {
    if run_can_update(run) {
        let ids = waiting(run);
        run.checkpoint.branch_update.handed_over.extend(ids);
    }
}

/// RBU-FR-LCAZ: whether a review that would end the loop gives way to a work
/// turn of the same pass. Where it does, the run is set up for that turn.
pub(crate) fn return_to_work<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) -> bool {
    if !run_can_update(run) || waiting(run).is_empty() {
        return false;
    }
    run.checkpoint.loop_instruction = None;
    run.checkpoint.resume = run.checkpoint.branch_update.work_session.clone();
    log(app, &run.id, "graduation gave a message from a review to a work turn", "handed_over");
    true
}

/// RBU-FR-UAVE, RBU-FR-LCAZ: the answer of a work turn was accepted. Its
/// session is the one a later hand over continues.
pub(crate) fn accepted(run: &mut GraduationRun, session: Option<GraduationResumeRef>) {
    if run_can_update(run) {
        run.checkpoint.branch_update.idle_updates = 0;
        run.checkpoint.branch_update.work_session = session;
    }
}
