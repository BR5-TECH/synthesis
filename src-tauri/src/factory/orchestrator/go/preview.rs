//! FOR-FR-UBZD: `preview_factory_go(scope, order)`.

use tauri::{AppHandle, Runtime};

use crate::factory::FactoryError;
use crate::flow_validation::model::{Hierarchy, Kind};
use crate::logging::LogBuffer;
use crate::project_settings::factory_settings::{AutonomyLevel, MergeRule};

use super::super::effects::FactoryEffects;
use super::super::model::ChangeRequestOrder;
use super::super::oplog::Op;
use super::super::snapshot::Snapshot;
use super::super::status::level_of;
use super::cover::{cover, of_release};
use super::model::{GoPreview, GoScope};
use super::package;

/// FOR-FR-FVUV: the plan items that take the level of a Go. The feature or
/// the defect of a package has no plan item before the Go makes it.
pub fn level_targets(
    snapshot: &Snapshot,
    scope: &GoScope,
    made: Option<&str>,
) -> Vec<String> {
    let plan = &snapshot.plan;
    match scope {
        GoScope::Package { .. } => made.map(str::to_string).into_iter().collect(),
        GoScope::Feature { item_id } | GoScope::Milestone { item_id } => vec![item_id.clone()],
        GoScope::Release { name } => {
            let mut out = of_release(plan, name, Kind::Milestone);
            out.extend(of_release(plan, name, Kind::Defect));
            out
        }
        // An ad-hoc item has no place in the plan, so it has no level.
        GoScope::Items { item_ids } => {
            item_ids.iter().filter(|id| plan.item(id).is_some()).cloned().collect()
        }
    }
}

/// FMR-FR-LXII: the merge rule that holds for the scope now.
fn merge_rule_of(snapshot: &Snapshot, feature: Option<&str>) -> MergeRule {
    let rules = &snapshot.settings.feature_merge_rules;
    let own = feature.and_then(|id| rules.iter().find(|r| r.item_id == id)).map(|r| r.rule);
    own.unwrap_or(snapshot.settings.merge_rule)
}

pub fn preview<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
    scope: &GoScope,
    order: &[ChangeRequestOrder],
) -> Result<GoPreview, FactoryError> {
    let found = cover(app, snapshot, scope, order)?;
    let feature = match (scope, package::parts(scope)) {
        (GoScope::Feature { item_id }, _) => Some(item_id.clone()),
        (_, Some((discussion, proposal, row, _))) => {
            crate::map_plan::made_item(&package::proposal_of(app, discussion, proposal)?, row)
        }
        _ => None,
    };
    let targets = level_targets(snapshot, scope, feature.as_deref());
    let hierarchy = Hierarchy::new(&snapshot.plan.document.items);
    let level = |id: &String| {
        level_of(&hierarchy, id, snapshot.settings.autonomy, &snapshot.settings.item_autonomy)
    };
    // A scope of several items has one level where each of them has it.
    let levels: Vec<AutonomyLevel> = targets.iter().map(level).collect();
    let level_before = match levels.first() {
        Some(first) if levels.iter().all(|l| l == first) => *first,
        _ => snapshot.settings.autonomy,
    };
    Ok(GoPreview {
        scope: scope.stored(),
        plan_revision: snapshot.plan.revision.clone(),
        makes: package::made_by(app, snapshot, scope)?,
        seen: found.seen,
        approves: found.approves,
        creates: found.creates,
        starts_now: found.starts_now,
        waits: found.waits,
        left_out: found.left_out,
        overlaps: found.overlaps,
        merge_rule: merge_rule_of(snapshot, feature.as_deref()),
        level_before,
    })
}

pub fn preview_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    scope: &GoScope,
    order: &[ChangeRequestOrder],
) -> Result<GoPreview, FactoryError> {
    let op = Op::start(app, buffer, "preview_factory_go");
    let run = || preview(app, &Snapshot::take(app, effects)?, scope, order);
    let answer = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "scope" => scope.name(),
        "seen" => answer.seen.len(),
        "creates" => answer.creates.len(),
        "starts" => answer.starts_now.len(),
        "left_out" => answer.left_out.len(),
    });
    Ok(answer)
}
