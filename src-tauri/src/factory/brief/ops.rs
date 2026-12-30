//! The operations of the brief on the open project: FBR-FR-JZNK to
//! FBR-FR-NDQR.

use tauri::{AppHandle, Runtime};

use crate::factory::error::{ERR_FOCUS_TOO_LONG, ERR_UNKNOWN_PROPOSAL};
use crate::factory::hld::analysis::{gaps, HldGaps, PlanView};
use crate::factory::hld::index::read_index;
use crate::factory::hld::specs::list_specification_links;
use crate::factory::inbox::{adapters, reads};
use crate::factory::orchestrator::effects::FactoryEffects;
use crate::factory::orchestrator::facts::OrchestratorFacts;
use crate::factory::orchestrator::model::{FactoryItemKind, ItemStatus, ProposalDecision};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::plan::PlanSource;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::store::{home, update};
use crate::factory::settings::{change_record, project_root};
use crate::factory::FactoryError;
use crate::logging::LogBuffer;
use crate::project_scope::events::EmitToProject as _;
use crate::project_settings::factory_settings::{focus_ok, Focus};

use super::model::{ChangeSet, FactoryBrief, FocusProposal, NoteRef, Reminders, UnsetSlot};
use super::{derive, journal, outside};

/// FBR-FR-MUUW: `"factory brief changed"`, payload `{}`.
pub const FACTORY_BRIEF_CHANGED: &str = "factory-brief-changed";

/// FBR-FR-AOZH: how far back the first brief of a project looks.
const FIRST_DAYS: i64 = 7;

fn days_ago(days: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    crate::notes::format_rfc3339_utc(now - days * 86_400)
}

/// FBR-FR-HWAJ, HLI-FR-AZCB: the gap analysis, less the shelf. An HLD file that
/// is there and does not read is a fault.
fn hld_gaps<R: Runtime>(app: &AppHandle<R>, snapshot: &Snapshot) -> Result<HldGaps, &'static str> {
    let (index, unreadable) = read_index(&snapshot.root, &snapshot.settings);
    if !unreadable.is_empty() {
        return Err("unreadable");
    }
    let plan = PlanView { document: &snapshot.plan.document, states: &snapshot.plan.states };
    let facts = OrchestratorFacts::of(snapshot);
    let links = list_specification_links(app, &snapshot.root);
    Ok(gaps(&index, &plan, &facts, &links).without_shelf(&snapshot.settings.shelf))
}

/// FBR-FR-HWAJ: the reminders, or the error kind of the source that did not
/// read.
fn reminders<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
) -> Result<Reminders, &'static str> {
    let gaps = hld_gaps(app, snapshot)?;
    let entries = reads::run_entries(app, snapshot)?;
    let mut change_sets: Vec<ChangeSet> = Vec::new();
    for change in snapshot.unpublished().iter().filter(|u| u.item_id.is_none()) {
        match change_sets.iter_mut().find(|c| c.item_id == change.feature_id) {
            Some(set) => set.count += 1,
            None => change_sets.push(ChangeSet { item_id: change.feature_id.clone(), count: 1 }),
        }
    }
    let today = crate::notes::now_rfc3339()[..10].to_string();
    Ok(Reminders {
        unplanned: gaps.unplanned.len(),
        changed_since_planned: gaps.changed_since_planned.len(),
        off_hld_specifications: gaps.off_hld_specifications.len(),
        change_sets,
        notes: adapters::unread_warnings(snapshot, &entries)
            .into_iter()
            .map(|(item_id, run_id, note_id)| NoteRef { run_id, note_id, item_id })
            .collect(),
        shelf_due: snapshot
            .settings
            .shelf
            .iter()
            .filter(|e| e.until.as_ref().is_some_and(|day| *day <= today))
            .cloned()
            .collect(),
        features_to_close: features_to_close(snapshot),
    })
}

/// FBR-FR-MWKJ. A closed ticket and a Project `Status` of `Done` both say that the
/// tracker shows the feature as done.
fn features_to_close(snapshot: &Snapshot) -> Vec<String> {
    if snapshot.plan.source != PlanSource::Github {
        return Vec::new();
    }
    let delivered = snapshot.view.items.iter().filter(|i| {
        i.kind == FactoryItemKind::Feature
            && i.status == ItemStatus::Merged
            && !i.delivered_outside
            && !snapshot.plan.done_on_tracker.contains(&i.item_id)
    });
    delivered.map(|i| i.item_id.clone()).collect()
}

/// FBR-FR-KWYU: the role slots with no agent of their own.
fn setup<R: Runtime>(app: &AppHandle<R>, snapshot: &Snapshot) -> Vec<UnsetSlot> {
    let slots = &snapshot.settings.roles;
    let now = snapshot.roles(app);
    [
        ("planning", &slots.planning, now.planning),
        ("floor", &slots.floor, now.floor),
        ("reconcile", &slots.reconcile, now.reconcile),
        ("architecture", &slots.architecture, now.architecture),
    ]
    .into_iter()
    .filter(|(_, own, _)| own.is_none())
    .map(|(slot, _, agent_id)| UnsetSlot { slot, agent_id })
    .collect()
}

/// FBR-FR-JZNK: the brief of a snapshot. `fault` takes each part whose source
/// did not read, with its error kind (FBR-FR-UENR).
pub fn brief_of<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
    since: Option<&str>,
    fault: &dyn Fn(&'static str, &str),
) -> FactoryBrief {
    let since = since
        .map(str::to_string)
        .or_else(|| snapshot.store.last_visit.clone())
        .unwrap_or_else(|| days_ago(FIRST_DAYS));
    let document = &snapshot.plan.document;
    let view = &snapshot.view;
    let waits = derive::waits(&crate::factory::inbox::ops::inbox_of(app, snapshot));
    let focus = snapshot.settings.focus.as_ref();
    let changed = match journal::read(&snapshot.home) {
        Ok(records) => Some(derive::changed(&records, &since)),
        Err(e) => {
            fault("changed", &e.code);
            None
        }
    };
    let merges = outside::outside_merges(
        snapshot.root.path(),
        &since,
        &snapshot.store,
        &list_specification_links(app, &snapshot.root),
    );
    if merges.is_none() {
        fault("outside", "no_default_branch");
    }
    let maintainer = crate::factory::maintainer::ops::list_actions(app, None, Some(&since))
        .map_err(|e| fault("maintainer", &e.code))
        .ok();
    let reminders = reminders(app, snapshot).map_err(|kind| fault("reminders", kind)).ok();
    FactoryBrief {
        focus: focus.map(|f| derive::focus_view(f, document, &view.items)),
        focus_proposal: snapshot.store.focus_proposal.clone(),
        changed,
        running: derive::running(&view.items),
        stuck: derive::stuck(document, &view.items),
        next: derive::next(
            document,
            &view.items,
            &view.order,
            &snapshot.unpublished(),
            focus.map(|f| f.item_ids.as_slice()).unwrap_or_default(),
            &waits,
        ),
        waits,
        outside: merges,
        maintainer,
        reminders,
        setup: setup(app, snapshot),
        since,
    }
}

/// FBR-FR-JZNK: `get_factory_brief(since?)`.
pub fn get_brief_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    since: Option<&str>,
) -> Result<FactoryBrief, FactoryError> {
    let op = Op::start(app, buffer, "get_factory_brief");
    let snapshot = Snapshot::take(app, effects).map_err(|e| op.refuse(e))?;
    let brief = brief_of(app, &snapshot, since, &|part, kind| {
        op.note(
            "factory brief part not read",
            crate::log_fields! { "part" => part, "error_kind" => kind },
        )
    });
    op.done(crate::log_fields! {
        "changed" => brief.changed.as_ref().map_or(0, Vec::len),
        "running" => brief.running.len(),
        "stuck" => brief.stuck.len(),
        "next" => brief.next.len(),
        "outside" => brief.outside.as_ref().map_or(0, Vec::len),
        "setup" => brief.setup.len(),
    });
    Ok(brief)
}

/// FBR-FR-ESSI: `mark_factory_brief_seen(at)`. An earlier instant changes
/// nothing.
pub fn mark_seen_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    at: &str,
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "mark_factory_brief_seen");
    let moved = home(app)
        .and_then(|home| {
            update(&home, |state| {
                let later = state.last_visit.as_deref().is_none_or(|last| at > last);
                if later {
                    state.last_visit = Some(at.to_string());
                }
                Ok(later)
            })
        })
        .map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "moved" => moved });
    Ok(())
}

fn emit_changed<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit_project(FACTORY_BRIEF_CHANGED, serde_json::json!({}));
}

fn focus_too_long() -> FactoryError {
    FactoryError::new(
        ERR_FOCUS_TOO_LONG,
        "A focus holds at most 500 characters and names at most 10 items.",
    )
}

/// FBR-FR-BJEJ: store the focus. An empty text removes it.
fn store_focus<R: Runtime>(app: &AppHandle<R>, focus: Option<Focus>) -> Result<(), FactoryError> {
    let focus = focus
        .map(|f| Focus { text: f.text.trim().to_string(), item_ids: f.item_ids })
        .filter(|f| !f.text.is_empty());
    if focus.as_ref().is_some_and(|f| !focus_ok(f)) {
        return Err(focus_too_long());
    }
    change_record(&project_root(app)?, |record| {
        record.focus = focus;
        Ok(())
    })
}

/// FBR-FR-BJEJ: `set_factory_focus(focus)`.
pub fn set_focus_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    focus: Option<Focus>,
) -> Result<FactoryBrief, FactoryError> {
    let op = Op::start(app, buffer, "set_factory_focus");
    let items = focus.as_ref().map_or(0, |f| f.item_ids.len());
    store_focus(app, focus).map_err(|e| op.refuse(e))?;
    emit_changed(app);
    op.done(crate::log_fields! { "items" => items });
    get_brief_impl(app, buffer, effects, None)
}

/// FBR-FR-LIII: in-process `record_focus_proposal(proposal)`. A newer proposal
/// replaces the one that waits. Answers the proposal id.
pub fn record_focus_proposal<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    focus: Focus,
    agent_id: &str,
    comment_ref: &str,
) -> Result<String, FactoryError> {
    let op = Op::start(app, buffer, "record_focus_proposal");
    let id = format!("fp{:x}", crate::stamp::unique_nanos());
    let run = || {
        if !focus_ok(&focus) {
            return Err(focus_too_long());
        }
        let proposal = FocusProposal {
            id: id.clone(),
            text: focus.text.trim().to_string(),
            item_ids: focus.item_ids.clone(),
            agent_id: agent_id.to_string(),
            comment_ref: comment_ref.to_string(),
            at: crate::notes::now_rfc3339(),
        };
        update(&home(app)?, |state| {
            state.focus_proposal = Some(proposal);
            Ok(())
        })
    };
    run().map_err(|e| op.refuse(e))?;
    emit_changed(app);
    crate::factory::orchestrator::recompute::schedule(app);
    op.done(crate::log_fields! { "proposal_id" => &id });
    Ok(id)
}

/// FBR-FR-LIII: `decide_focus_proposal(proposal_id, decision)`.
pub fn decide_focus_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    proposal_id: &str,
    decision: ProposalDecision,
) -> Result<FactoryBrief, FactoryError> {
    let op = Op::start(app, buffer, "decide_focus_proposal");
    let run = || {
        let home = home(app)?;
        let waiting = crate::factory::orchestrator::store::load(&home)?.focus_proposal;
        let proposal = waiting.filter(|p| p.id == proposal_id).ok_or_else(|| {
            FactoryError::new(ERR_UNKNOWN_PROPOSAL, "No focus proposal has this id.")
        })?;
        if decision == ProposalDecision::Accept {
            store_focus(app, Some(Focus { text: proposal.text, item_ids: proposal.item_ids }))?;
        }
        update(&home, |state| {
            // A newer proposal that came meanwhile stays.
            if state.focus_proposal.as_ref().is_some_and(|p| p.id == proposal_id) {
                state.focus_proposal = None;
            }
            Ok(())
        })
    };
    run().map_err(|e| op.refuse(e))?;
    emit_changed(app);
    crate::factory::orchestrator::recompute::schedule(app);
    op.done(crate::log_fields! {
        "proposal_id" => proposal_id,
        "accepted" => decision == ProposalDecision::Accept,
    });
    get_brief_impl(app, buffer, effects, None)
}
