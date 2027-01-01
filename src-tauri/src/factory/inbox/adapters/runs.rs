//! DIB-FR-VRDP, DIB-FR-IJDO, DIB-FR-OVFP: the adapters `run_questions`,
//! `failed_runs`, and `merges`. Their source is the latest run of each
//! Factory item (per FOR-FR-BMDX).

use crate::factory::orchestrator::model::{FactoryItem, ItemStatus};
use crate::factory::orchestrator::status::{latest_run, RunFact};
use crate::graduation::{GraduationEscalationRoute, GraduationRun, GraduationRunState};

use super::{name_of, AdapterInputs, InboundItem, LiveQuestion};
use crate::factory::inbox::model::InboxKind;
use crate::factory::merge_rule::model::{MergeColor, MergeState};
use crate::project_settings::factory_settings::MergeRule;

/// DIB-FR-VRDP: the open tool-form escalation of a run record, where the run
/// is `working` or `reviewing` (per GXD-FR-QPXW).
pub fn live_question_of(run: &GraduationRun) -> Option<LiveQuestion> {
    if !matches!(run.state, GraduationRunState::Working | GraduationRunState::Reviewing) {
        return None;
    }
    let escalation = run.escalation.as_ref()?;
    (escalation.route == GraduationEscalationRoute::Tool)
        .then(|| LiveQuestion { live_until: escalation.live_until.clone() })
}

/// The item of one run, with the fields that every run item has.
pub(super) fn run_item(
    inputs: &AdapterInputs<'_>,
    kind: InboxKind,
    item: &FactoryItem,
    run_id: String,
    since: String,
) -> InboundItem {
    let mut entry = InboundItem::new(
        kind,
        Some(run_id.clone()),
        name_of(inputs.base.document, &item.item_id),
        since,
    );
    entry.item_id = Some(item.item_id.clone());
    entry.item_ids = vec![item.item_id.clone()];
    entry.feature_ids = item.linked.clone();
    entry.run_id = Some(run_id);
    entry
}

/// The items in `status`, each with its latest run that counts.
fn with_runs<'a>(
    inputs: &'a AdapterInputs<'_>,
    status: ItemStatus,
) -> impl Iterator<Item = (&'a FactoryItem, String, &'a RunFact)> + 'a {
    let base = inputs.base;
    base.items.iter().filter(move |i| i.status == status).filter_map(move |item| {
        latest_run(base.store, &item.item_id, base.runs).map(|(id, run)| (item, id, run))
    })
}

fn question(
    inputs: &AdapterInputs<'_>,
    item: &FactoryItem,
    run_id: String,
    run: &RunFact,
    live_until: Option<String>,
) -> InboundItem {
    let since = run.asked_at.clone().unwrap_or_else(|| run.updated_at.clone());
    let mut entry = run_item(inputs, InboxKind::RunQuestion, item, run_id, since);
    entry.asked_by = run.asked_by.clone();
    entry.live_until = live_until;
    entry
}

/// DIB-FR-VRDP: a run question for each item in `awaiting_author`, and for
/// each item whose latest run holds an open tool-form escalation.
pub fn run_questions(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let mut out: Vec<InboundItem> = with_runs(inputs, ItemStatus::AwaitingAuthor)
        .map(|(item, run_id, run)| question(inputs, item, run_id, run, None))
        .collect();
    let base = inputs.base;
    for item in base.items.iter().filter(|i| i.status != ItemStatus::AwaitingAuthor) {
        let Some((run_id, run)) = latest_run(base.store, &item.item_id, base.runs) else {
            continue;
        };
        if !matches!(run.state, GraduationRunState::Working | GraduationRunState::Reviewing) {
            continue;
        }
        let Some(live) = inputs.live_questions.get(&run_id) else { continue };
        let live_until = live.live_until.clone();
        out.push(question(inputs, item, run_id, run, live_until));
    }
    out
}

/// DIB-FR-IJDO: a failed run for each item in `failed`, with the count of
/// items that wait on it.
pub fn failed_runs(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    with_runs(inputs, ItemStatus::Failed)
        .map(|(item, run_id, run)| {
            let mut entry =
                run_item(inputs, InboxKind::FailedRun, item, run_id, run.updated_at.clone());
            entry.waiting_count =
                inputs.base.items.iter().filter(|i| i.waits_on.contains(&item.item_id)).count();
            entry
        })
        .collect()
}

/// DIB-FR-OVFP: whether the merge needs the author: it is not green, or it is
/// green and the rule asks.
fn needs_author(merge: &MergeState) -> bool {
    match merge.state {
        MergeColor::NotGreen => true,
        MergeColor::Green => merge.rule == MergeRule::Ask,
        MergeColor::Pending => false,
    }
}

/// DIB-FR-OVFP: a merge for each item in `awaiting_merge` that needs the author,
/// with the review verdict and the proof.
pub fn merges(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    with_runs(inputs, ItemStatus::AwaitingMerge)
        .filter(|(item, _, _)| item.merge.as_ref().is_none_or(needs_author))
        .map(|(item, run_id, run)| {
            let mut entry =
                run_item(inputs, InboxKind::Merge, item, run_id, run.updated_at.clone());
            entry.review_verdict = run.review_verdict.clone();
            entry.review_count = Some(run.review_count);
            entry.proof_attached = Some(run.proof_saved);
            entry.pull_request_state = run.pull_request.as_ref().map(|p| p.state);
            entry.merge = item.merge.clone();
            entry
        })
        .collect()
}
