//! The operations on one item: FOR-FR-QIHM (approve), FOR-FR-WGVT (revoke),
//! FOR-FR-SDXP (link a change request), FOR-FR-KNKB and FOR-FR-TFKN (profiles),
//! FOR-FR-EXVF (stories), and FOR-FR-ZNDW (`record_hld_review`).

use std::collections::BTreeMap;

use tauri::{AppHandle, Runtime};

use crate::delivery::github::edits::GithubDeliveryEdit;
use crate::factory::error::{
    ERR_DELIVERED_OUTSIDE, ERR_NOT_APPROVABLE, ERR_NOT_A_FEATURE, ERR_NO_CHANGE_REQUEST,
    ERR_UNKNOWN_CHANGE, ERR_UNKNOWN_DRAFT,
};
use crate::factory::hld::index::read_index;
use crate::factory::hld::{ChangeRequestRef, HldIndex};
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::logging::LogBuffer;

use super::effects::FactoryEffects;
use super::events::emit_if_changed;
use super::fingerprint::{adhoc_fingerprint, fingerprint_of, stories_of};
use super::model::{FactoryItem, FeatureStories, ProfileRole};
use super::oplog::Op;
use super::plan::PlanSource;
use super::snapshot::Snapshot;
use super::status::change_request_of;
use super::store::{update, Approval, ChangeLink, HldReview, ProfileOverride, StateFile};

pub(super) fn not_approvable() -> FactoryError {
    FactoryError::new(ERR_NOT_APPROVABLE, "This kind of item takes no approval.")
}

/// The item of the snapshot, or `unknown_item`.
pub(super) fn item_of(snapshot: &Snapshot, item_id: &str) -> Result<FactoryItem, FactoryError> {
    snapshot.view.item(item_id).cloned().ok_or_else(FactoryError::unknown_item)
}

/// The HLD index of the project.
fn index_of(snapshot: &Snapshot) -> HldIndex {
    read_index(&snapshot.root, &snapshot.settings).0
}

/// FOR-FR-NYEM, FOR-FR-ZNDW: the current text hash of each HLD feature the
/// item cites, own or of its feature (per `HLI-hld-index.md`).
fn hld_hashes(snapshot: &Snapshot, index: &HldIndex, item_id: &str) -> BTreeMap<String, String> {
    snapshot
        .plan
        .state(item_id)
        .map(|s| s.hld.clone())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| index.feature(&id).map(|(_, f)| (id, f.text_hash.clone())))
        .collect()
}

/// Write a change, read the statuses again, emit, and ask the orchestrator to
/// start what is due.
pub(super) fn after_change<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: Snapshot,
    item_id: &str,
) -> Result<FactoryItem, FactoryError> {
    let store = super::store::load(&snapshot.home)?;
    let snapshot = snapshot.with_store(store);
    emit_if_changed(app, &snapshot, true);
    super::recompute::schedule(app);
    item_of(&snapshot, item_id)
}

/// FOR-FR-NYEM, FOR-FR-QIHM: the approval that the item takes now, or why it
/// takes none. It writes nothing.
pub(super) fn approval_of(snapshot: &Snapshot, item_id: &str) -> Result<Approval, FactoryError> {
    let (fingerprint, hld_hashes) = match snapshot.store.adhoc_item(item_id) {
        // FOR-FR-HYDQ: an ad-hoc item has a draft, no feature, and no HLD
        // citation. A deleted draft is `unknown_draft`.
        Some(adhoc) => {
            require_known(snapshot, &ChangeRequestRef::Draft { draft_id: adhoc.draft_id.clone() })?;
            (adhoc_fingerprint(&snapshot.root, adhoc), BTreeMap::new())
        }
        None => {
            let item = snapshot.plan.item(item_id).ok_or_else(FactoryError::unknown_item)?;
            if item.kind.is_container() && item.kind != Kind::Feature {
                return Err(not_approvable());
            }
            // FOR-FR-RBYU: work delivered outside the Factory takes no approval.
            if snapshot.view.item(item_id).is_some_and(|i| i.delivered_outside) {
                return Err(FactoryError::new(
                    ERR_DELIVERED_OUTSIDE,
                    "GitHub reports this item as done, so it takes no approval.",
                ));
            }
            let leaf = matches!(item.kind, Kind::Task | Kind::Defect);
            if leaf
                && change_request_of(item, snapshot.plan.state(item_id), &snapshot.store).is_none()
            {
                return Err(FactoryError::new(
                    ERR_NO_CHANGE_REQUEST,
                    "The item has no change request.",
                ));
            }
            let fingerprint = fingerprint_of(&snapshot.root, &snapshot.plan, &snapshot.store, item)
                .ok_or_else(not_approvable)?;
            (fingerprint, hld_hashes(snapshot, &index_of(snapshot), item_id))
        }
    };
    Ok(Approval {
        item_id: item_id.to_string(),
        fingerprint,
        hld_hashes,
        at: crate::notes::now_rfc3339(),
    })
}

/// FOR-FR-QIHM: an approval of a changed scope replaces the old one.
/// FOR-FR-ZNDW: its HLD hashes are the latest, so the earlier reviews of the
/// item end.
pub(super) fn put_approval(state: &mut StateFile, approval: Approval) {
    state.approvals.retain(|a| a.item_id != approval.item_id);
    state.reviews.retain(|r| r.item_id != approval.item_id);
    state.approvals.push(approval);
}

/// FOR-FR-QIHM: `approve_factory_item(item_id, plan_revision)`.
pub fn approve_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    plan_revision: &str,
) -> Result<FactoryItem, FactoryError> {
    approve_at(app, buffer, effects, item_id, Some(plan_revision))
}

/// [`approve_impl`], which with no revision approves the item of the plan as
/// it is now (FOR-FR-JNUT: the edit of the status made the plan current).
pub(super) fn approve_at<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    plan_revision: Option<&str>,
) -> Result<FactoryItem, FactoryError> {
    let op = Op::start(app, buffer, "approve_factory_item");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        if let Some(revision) = plan_revision {
            snapshot.plan.require_revision(revision)?;
        }
        let approval = approval_of(&snapshot, item_id)?;
        update(&snapshot.home, |state| {
            put_approval(state, approval);
            Ok(())
        })?;
        after_change(app, snapshot, item_id)
    };
    let item = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "item_id" => item_id, "hld" => item.hld.len() });
    Ok(item)
}

/// FOR-FR-WGVT: `revoke_factory_approval(item_id)`. A run that started goes
/// on; the status function keeps the items of the feature from new starts.
pub fn revoke_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
) -> Result<FactoryItem, FactoryError> {
    let op = Op::start(app, buffer, "revoke_factory_approval");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        item_of(&snapshot, item_id)?;
        update(&snapshot.home, |state| {
            state.approvals.retain(|a| a.item_id != item_id);
            // FOR-FR-WGVT: the accepted start of the item ends.
            state.accepted_starts.retain(|id| id != item_id);
            Ok(())
        })?;
        after_change(app, snapshot, item_id)
    };
    let item = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "item_id" => item_id });
    Ok(item)
}

/// FOR-FR-SDXP: the plan's own draft link: a `draftId` in the Flow file, or
/// the `link_draft` edit of a GitHub plan.
pub(super) fn link_draft<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
    item_id: &str,
    draft_id: &str,
) -> Result<(), FactoryError> {
    match &snapshot.plan.source {
        PlanSource::File { flow_id } => {
            let mut document = snapshot.plan.document.clone();
            let item = document
                .items
                .iter_mut()
                .find(|i| i.id == item_id)
                .ok_or_else(FactoryError::unknown_item)?;
            item.draft_id = Some(draft_id.to_string());
            super::queue_change::write_flow(app, flow_id, &document)
        }
        PlanSource::Github => crate::delivery::github::edits::apply_edit_impl(
            app,
            GithubDeliveryEdit::LinkDraft {
                item_id: item_id.to_string(),
                draft_id: draft_id.to_string(),
            },
        )
        .map(|_| ())
        .map_err(FactoryError::from_delivery),
        PlanSource::None => Err(FactoryError::unknown_item()),
    }
}

/// FOR-FR-HUXS: refuse a change request that is not in the project. An
/// OpenSpec change is a folder in `openspec/changes/`, and a draft is a draft
/// of the active worktree.
pub(super) fn require_known(
    snapshot: &Snapshot,
    change_request: &ChangeRequestRef,
) -> Result<(), FactoryError> {
    match change_request {
        ChangeRequestRef::Draft { draft_id } => {
            if crate::drafts::draft_dir(&snapshot.root, draft_id).is_err() {
                return Err(FactoryError::new(ERR_UNKNOWN_DRAFT, "No draft has this id."));
            }
        }
        ChangeRequestRef::Openspec { change } => {
            if !crate::openspec::change::valid_change_name(change) {
                return Err(FactoryError::passed_on("invalid_change_name"));
            }
            let known = crate::fs::resolve_under(
                snapshot.root.path(),
                format!("{}/{change}", super::fingerprint::OPENSPEC_CHANGES),
            )
            .is_ok_and(|dir| snapshot.root.is_dir(dir));
            if !known {
                return Err(FactoryError::new(
                    ERR_UNKNOWN_CHANGE,
                    "No OpenSpec change of the project has this name.",
                ));
            }
        }
    }
    Ok(())
}

/// FOR-FR-SDXP: `link_change_request(item_id, change_request)`.
pub fn link_change_request_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    change_request: ChangeRequestRef,
) -> Result<FactoryItem, FactoryError> {
    let op = Op::start(app, buffer, "link_change_request");
    let kind = match &change_request {
        ChangeRequestRef::Draft { .. } => "draft",
        ChangeRequestRef::Openspec { .. } => "openspec",
    };
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        // FOR-FR-SDXP: the draft of an ad-hoc item is fixed at its creation.
        if snapshot.store.adhoc_item(item_id).is_some() {
            return Err(not_approvable());
        }
        let item = snapshot.plan.item(item_id).ok_or_else(FactoryError::unknown_item)?;
        if item.kind.is_container() {
            return Err(not_approvable());
        }
        // FOR-FR-HUXS: a refused link writes nothing.
        require_known(&snapshot, &change_request)?;
        match &change_request {
            ChangeRequestRef::Draft { draft_id } => {
                link_draft(app, &snapshot, item_id, draft_id)?;
                // The draft link stands alone: an OpenSpec link would take its
                // place (FOR-FR-VZGN).
                update(&snapshot.home, |state| {
                    state.change_links.retain(|c| c.item_id != item_id);
                    Ok(())
                })?;
            }
            ChangeRequestRef::Openspec { change } => {
                update(&snapshot.home, |state| {
                    state.change_links.retain(|c| c.item_id != item_id);
                    state
                        .change_links
                        .push(ChangeLink { item_id: item_id.to_string(), change: change.clone() });
                    Ok(())
                })?;
            }
        }
        // The draft link changed the plan, so the plan is read again.
        let snapshot = Snapshot::take(app, effects)?;
        emit_if_changed(app, &snapshot, true);
        super::recompute::schedule(app);
        item_of(&snapshot, item_id)
    };
    let item = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "item_id" => item_id, "kind" => kind });
    Ok(item)
}

/// FOR-FR-KNKB, FOR-FR-TFKN: `set_factory_item_profile(item_id, role,
/// profile)`. It keeps the approval and adds no gate.
pub fn set_profile_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    role: ProfileRole,
    profile: Option<String>,
) -> Result<FactoryItem, FactoryError> {
    let op = Op::start(app, buffer, "set_factory_item_profile");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        // FOR-FR-KNKB: an ad-hoc item takes a profile as a task does.
        if snapshot.store.adhoc_item(item_id).is_none() {
            let item = snapshot.plan.item(item_id).ok_or_else(FactoryError::unknown_item)?;
            if item.kind.is_container() {
                return Err(not_approvable());
            }
        }
        let profile = profile.clone().map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        update(&snapshot.home, |state| {
            let mut profiles = state.profiles_of(item_id);
            match role {
                ProfileRole::Implementation => profiles.implementation = profile.clone(),
                ProfileRole::Review => profiles.review = profile.clone(),
            }
            state.profiles.retain(|p| p.item_id != item_id);
            if profiles.implementation.is_some() || profiles.review.is_some() {
                state.profiles.push(ProfileOverride { item_id: item_id.to_string(), profiles });
            }
            Ok(())
        })?;
        let store = super::store::load(&snapshot.home)?;
        let snapshot = snapshot.with_store(store);
        emit_if_changed(app, &snapshot, true);
        item_of(&snapshot, item_id)
    };
    let item = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "item_id" => item_id, "set" => profile.is_some() });
    Ok(item)
}

/// FOR-FR-EXVF: `load_feature_stories(item_id)`.
pub fn load_stories_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    item_id: &str,
) -> Result<FeatureStories, FactoryError> {
    let op = Op::start(app, buffer, "load_feature_stories");
    let run = || {
        let root = crate::factory::settings::project_root(app)?;
        let plan = super::plan::read_plan(app)?;
        let item = plan.item(item_id).ok_or_else(FactoryError::unknown_item)?;
        if item.kind != Kind::Feature {
            return Err(FactoryError::new(ERR_NOT_A_FEATURE, "The item is not a feature."));
        }
        Ok(stories_of(&root, &plan.source, item))
    };
    let stories = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "item_id" => item_id, "bytes" => stories.text.len() });
    Ok(stories)
}

/// FOR-FR-ZNDW: in-process `record_hld_review(item_ids)`. It stores the
/// current text hash of each HLD feature each item cites, and keeps each
/// approval and each fingerprint. An id that the plan does not hold is
/// skipped.
pub fn record_hld_review<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_ids: &[String],
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "record_hld_review");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        let index = index_of(&snapshot);
        let at = crate::notes::now_rfc3339();
        let reviews: Vec<HldReview> = item_ids
            .iter()
            .filter(|id| snapshot.plan.item(id).is_some())
            .map(|id| HldReview {
                item_id: id.clone(),
                hld_hashes: hld_hashes(&snapshot, &index, id),
                at: at.clone(),
            })
            .collect();
        let count = reviews.len();
        update(&snapshot.home, |state| {
            for review in reviews {
                state.reviews.retain(|r| r.item_id != review.item_id);
                state.reviews.push(review);
            }
            Ok(())
        })?;
        Ok(count)
    };
    let count = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "items" => count });
    super::recompute::schedule(app);
    Ok(())
}
