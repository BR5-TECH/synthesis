//! `FDS-factory-discussions.md`: the agent threads beside each Factory
//! surface. A thread is a project-level discussion with the owner kind
//! `factory` (CMS-FR-RPSZ), so it uses the records, the turns, the agent
//! groups, and the skills of each other discussion. This module adds what is
//! Factory-only: the role slot of each surface, the prompt of each slot, the
//! Sees list, and the routing of a comment that addresses no agent.

pub mod change_feature;
pub mod routing;
pub mod sees;

#[cfg(test)]
mod tests;

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::comments::{self, DiscussionTarget, FactorySelection, FactorySlot, FactorySurface};
use crate::logging::LogBuffer;
use crate::project::OpenProject as _;

use super::orchestrator::effects::FactoryEffects;
use super::orchestrator::oplog::Op;
use super::orchestrator::roles::{resolve_stored, roster};
use super::FactoryError;
use sees::{assemble, Reader, SeesEntry};

/// FDS-FR-FEAD: the prompt of the `floor` slot.
pub const FACTORY_FLOOR_PROMPT_TEMPLATE: &str =
    include_str!("../../../../resources/prompts/factory-floor.md");
/// FDS-FR-FEAD: the prompt of the `planning` slot.
pub const FACTORY_PLANNING_PROMPT_TEMPLATE: &str =
    include_str!("../../../../resources/prompts/factory-planning.md");
/// FDS-FR-FEAD: the prompt of the `reconcile` slot.
pub const FACTORY_RECONCILE_PROMPT_TEMPLATE: &str =
    include_str!("../../../../resources/prompts/factory-reconcile.md");

/// FDS contract surface: `invalid_factory_target`.
pub const ERR_INVALID_FACTORY_TARGET: &str = comments::ERR_INVALID_FACTORY_TARGET;

/// CVL-FR-HIBK, FDS-FR-FEAD: the prompt of a slot.
pub fn prompt_template(slot: FactorySlot) -> &'static str {
    match slot {
        FactorySlot::Floor => FACTORY_FLOOR_PROMPT_TEMPLATE,
        FactorySlot::Planning => FACTORY_PLANNING_PROMPT_TEMPLATE,
        FactorySlot::Reconcile => FACTORY_RECONCILE_PROMPT_TEMPLATE,
    }
}

/// FDS contract surface: the agent of a slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotAgent {
    pub id: String,
    pub nickname: String,
}

/// FDS contract surface `Sees`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sees {
    pub slot: FactorySlot,
    pub agent: Option<SlotAgent>,
    pub entries: Vec<SeesEntry>,
}

/// FDS-FR-DIKX, FDS-FR-YEGZ: the agent of `slot` in the open project, or
/// `None` where the slot names an agent that is deleted, disabled, or not
/// available, or where the roster has no available agent.
pub fn slot_agent<R: Runtime>(app: &AppHandle<R>, slot: FactorySlot) -> Option<SlotAgent> {
    let root = super::settings::project_root(app).ok()?;
    let record = super::settings::read_record(&root).ok()?;
    let key = app.open_project_state().map(|p| p.slot_key()).unwrap_or_default();
    let agents = roster(app, &root, &key);
    let roles = resolve_stored(app, &record.roles, &agents);
    let id = match slot {
        FactorySlot::Floor => roles.floor,
        FactorySlot::Planning => roles.planning,
        FactorySlot::Reconcile => roles.reconcile,
    }?;
    agents
        .into_iter()
        .find(|a| a.agent.id == id)
        .map(|a| SlotAgent { id: a.agent.id, nickname: a.agent.nickname })
}

/// FDS-FR-WLNJ: the surface and the subject of a `factory` target, or
/// `invalid_factory_target`.
pub fn factory_parts(
    target: &DiscussionTarget,
) -> Result<(FactorySurface, Option<&str>), FactoryError> {
    comments::validate_factory_target(target)
        .map_err(|_| FactoryError::new(ERR_INVALID_FACTORY_TARGET, invalid_message()))?;
    match target {
        DiscussionTarget::Factory { surface, subject } => Ok((*surface, subject.as_deref())),
        _ => Err(FactoryError::new(ERR_INVALID_FACTORY_TARGET, invalid_message())),
    }
}

fn invalid_message() -> &'static str {
    "The Factory target is not valid: the surface does not match its subject."
}

/// FDS-FR-CNWP: the first comment of a thread that the open opens. A
/// discussion is never created empty (CMS-FR-14), so Synthesis opens it with
/// one line that names the surface.
pub fn opening_line(surface: FactorySurface, subject: Option<&str>) -> String {
    let what = match surface {
        FactorySurface::Floor => "the Factory Floor".to_string(),
        FactorySurface::Batch => "the batch decision".to_string(),
        FactorySurface::Reconcile => "Reconcile".to_string(),
        other => {
            format!("the {} {}", other.as_str().replace('_', " "), subject.unwrap_or_default())
        }
    };
    format!("This is the discussion of {}.", what.trim_end())
}

/// FDS-FR-CNWP: `open_factory_discussion(target)` on the calling thread.
pub fn open_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    target: &DiscussionTarget,
) -> Result<comments::Discussion, FactoryError> {
    let op = Op::start(app, buffer, "open_factory_discussion");
    let run = || {
        let (surface, subject) = factory_parts(target)?;
        let store = app
            .open_project_state()
            .and_then(|p| p.require_store().ok())
            .ok_or_else(FactoryError::no_project)?;
        let by = comments::Participant::synthesis();
        let at = crate::notes::now_rfc3339();
        let (discussion, created) = comments::open_factory_discussion_in(
            &store,
            target,
            &opening_line(surface, subject),
            comments::Stamp { by: &by, at: &at },
        )
        .map_err(|e| FactoryError::new(&e, "The Factory discussion could not be opened."))?;
        if created {
            comments::emit_discussion_changed(app, &discussion);
        }
        Ok((surface, discussion, created))
    };
    let (surface, discussion, created) = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "surface" => surface.as_str(), "created" => created });
    Ok(discussion)
}

/// FDS-FR-NGPJ: `get_factory_discussion_context(target, selection)` on the
/// calling thread.
pub fn context_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    target: &DiscussionTarget,
    selection: &FactorySelection,
) -> Result<Sees, FactoryError> {
    let op = Op::start(app, buffer, "get_factory_discussion_context");
    let run = || {
        let (surface, subject) = factory_parts(target)?;
        super::settings::project_root(app)?;
        let reader = Reader::new(app, effects);
        let entries = assemble(&reader, surface, subject, selection);
        let slot = surface.slot();
        Ok((
            surface,
            Sees {
                slot,
                agent: slot_agent(app, slot),
                entries: entries.into_iter().map(|a| a.entry).collect(),
            },
        ))
    };
    let (surface, sees) = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "surface" => surface.as_str(),
        "entries" => sees.entries.len(),
        "agent" => sees.agent.is_some(),
    });
    Ok(sees)
}
