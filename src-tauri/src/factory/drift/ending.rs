//! DRF-FR-HAVS, DRF-FR-AOBZ: the end of a check that an agent started. The
//! application writes one comment for the agent alone into the Dashboard
//! conversation, and it starts one turn, in which the agent answers the author.

use tauri::{AppHandle, Runtime};

use super::model::{Cause, StoredCheck};
use crate::comments::DiscussionTarget;
use crate::conversation::answering::{write_request, DRIFT_LEAD};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::FactoryError;
use crate::graduation::GraduationRunState;
use crate::logging::BUFFER;

/// How much of the request the comment repeats, in characters.
const MAX_REQUEST_SHOWN: usize = 600;

/// DRF-FR-HAVS: whether the end of the run starts a turn. A check that the author
/// started or discarded starts none.
pub fn tells_the_agent(check: &StoredCheck, run: GraduationRunState) -> bool {
    check.cause == Cause::Agent
        && matches!(run, GraduationRunState::Completed | GraduationRunState::Failed)
}

/// DRF-FR-HAVS: the comment. It holds counts, and the words of the request. `known_open`
/// is the count of `DriftFile::known_open` (DRF-FR-BVEA).
pub fn end_body(check: &StoredCheck, known_open: usize, run: GraduationRunState) -> String {
    let (open, parts) = (check.open_counts(), check.part_counts());
    let end = match check.end {
        Some(end) => end.as_str(),
        None if run == GraduationRunState::Failed => "failed",
        None => "unknown",
    };
    let request = crate::comments::one_line(&check.request, MAX_REQUEST_SHOWN);
    let known = match known_open {
        0 => "0".to_string(),
        count => format!("{count}. So what the check compared does not agree"),
    };
    format!(
        "{DRIFT_LEAD}\n\n\
         - Check: `{}`\n\
         - The request that you wrote: \"{request}\"\n\
         - End: `{end}`\n\
         - Differences that wait for the author: {} old_text, {} missing_work, {} missing_test, {} your_call, {} small\n\
         - Known differences that it found again and that the author did not settle: {known}\n\
         - Promises that open work of the plan holds: {}\n\
         - Parts: {} of {} checked, {} left\n\n\
         Answer the author now. The author sees the differences on a card of this conversation. \
         Read them with `read_drift`, and follow \"When a check ended\" of the built-in skill `drift-check`.",
        check.id,
        open.old_text,
        open.missing_work,
        open.missing_test,
        open.your_call,
        open.small,
        check.planned,
        parts.checked,
        parts.total,
        parts.left,
    )
}

/// Write the comment and start the turn. It runs beside the end of the run, so it
/// never delays or fails it.
pub fn tell_later<R: Runtime>(app: &AppHandle<R>, check: &StoredCheck, run: GraduationRunState) {
    if !tells_the_agent(check, run) {
        return;
    }
    let (app, check) = (app.clone(), check.clone());
    let work = move || {
        let op = Op::start(&app, &BUFFER, "tell_drift_end");
        let tell = || {
            let floor = DiscussionTarget::floor();
            let thread = crate::factory::discussions::open_impl(&app, &BUFFER, &floor)?;
            let known_open = super::load_home(&app)?.1.known_open(&check).count;
            let body = end_body(&check, known_open, run);
            let (thread, comment_id) = write_request(&app, &thread.id, body)
                .ok_or_else(FactoryError::state_unavailable)?;
            crate::factory::discussions::routing::dispatch_slot_turn(&app, &thread, &comment_id)
                .map_err(|reason| FactoryError::passed_on(&reason))
        };
        match tell() {
            Ok(_) => op.done(crate::log_fields! { "check_id" => &check.id }),
            // DRF-FR-AOBZ: the differences wait in the decision inbox.
            Err(e) => drop(op.refuse(e)),
        }
    };
    // A test reads the conversation right after the end, so it runs in line there.
    #[cfg(test)]
    work();
    #[cfg(not(test))]
    drop(crate::project_scope::context::thread_spawn(work));
}
