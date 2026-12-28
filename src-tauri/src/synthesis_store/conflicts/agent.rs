//! CFR-FR-CKAE: tell the default agent about new conflicts, in the Dashboard
//! conversation. The agent reads them with its tools and suggests answers. The text
//! of the comment holds a count and nothing of the content.

use crate::comments::{self, DiscussionTarget, FactorySurface, Participant};
use crate::factory::maintainer::wake::EVENT_LEAD;
use crate::log_fields;
use crate::logging::{self, Domain};
use crate::project::OpenProject as _;

/// The line of the comment that names the event. The surface skill names its first
/// words.
pub fn event_text(new: usize) -> String {
    let what = if new == 1 { "One thing" } else { "Several things" };
    format!(
        "{EVENT_LEAD}\n\n- {what} of the project on the `synthesis` branch: two people changed the same ({new}). Read them with `read_conflicts`, and suggest answers."
    )
}

/// Start one turn for the conflicts that a join brought. A project whose agent cannot
/// answer has a complete panel without it.
pub fn wake<R: tauri::Runtime>(app: &tauri::AppHandle<R>, new: usize) {
    let started = start(app, new);
    logging::log_info(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        "a join brought new conflicts",
        log_fields! { "new" => new, "agent" => started.is_ok() },
    );
}

fn start<R: tauri::Runtime>(app: &tauri::AppHandle<R>, new: usize) -> Result<String, String> {
    let surface = FactorySurface::Floor;
    crate::factory::discussions::slot_agent(app, surface.slot()).ok_or("no agent")?;
    let store = app.open_project_state().ok_or("no project open")?.require_store()?;
    let target = DiscussionTarget::Factory { surface, subject: None };
    let (by, at) = (Participant::synthesis(), crate::notes::now_rfc3339());
    let line = crate::factory::discussions::opening_line(surface, None);
    let stamp = || comments::Stamp { by: &by, at: &at };
    let (thread, _) = comments::open_factory_discussion_in(&store, &target, &line, stamp())?;
    let comment_id = crate::notes::new_note_id();
    let thread = comments::append_agent_comment_with(
        &store,
        thread.log_ref(),
        &thread.id,
        comment_id.clone(),
        event_text(new),
        Vec::new(),
        stamp(),
    )?;
    comments::emit_discussion_changed(app, &thread);
    crate::factory::discussions::routing::dispatch_slot_turn(app, &thread, &comment_id)
}
