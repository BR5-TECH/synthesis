//! The Tauri commands of the orchestrator (`FOR-factory-orchestrator.md`),
//! the decision inbox (`DIB-decision-inbox.md`), spend and limits
//! (`SPL-spend-and-limits.md`), and the task coverage check
//! (`TCV-task-coverage.md`). Each one is a thin shell over its `_impl`
//! function, which a test drives with a fake seam.

use crate::runtime::AppHandle;

use crate::conversation::DecisionContext;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::{AutonomyLevel, Focus, MergeRule, ShelfTarget};

use super::brief::model::FactoryBrief;
use super::brief::ops as brief;
use super::coverage::model::TaskCoverage;
use super::decided::Author;
use super::hld::TaskText;
use super::inbox::accept::{AcceptedItem, Chosen};
use super::inbox::model::InboxItem;
use super::merge_rule::model::MergeReason;
use super::orchestrator::effects::LiveEffects;
use super::orchestrator::go::model::{Go, GoAnswer, GoPreview, GoScope, Seen};
use super::orchestrator::model::{
    AutonomyScope, FactoryItem, FactoryState, FeatureStories, FeatureTasksAnswer, Hold,
    PauseReason, ProfileRole, ProposalDecision, QueueChange, QueuePreview, StartResult, TaskOrder,
};
use super::orchestrator::ops_create_tasks::CreateTasks;
use super::orchestrator::ops_shelf::ShelfNote;
use super::orchestrator::ready::{self, ApprovalAnswer, ReadyEffect};
use super::orchestrator::{ops_adhoc, ops_control, ops_holds, ops_items, ops_shelf};
use super::spend::model::{Spend, SpendLimit, SpendScope};
use super::FactoryError;

/// CTL-FR-XMCN: the author, whose decisions go into the decision record.
fn author(
    app: &AppHandle,
    decided_at: Option<DecisionContext>,
) -> Author<'_, crate::runtime::AppRuntime> {
    Author { app, buffer: &BUFFER, effects: &LiveEffects, place: decided_at.into() }
}

/// FOR contract surface: `"get factory state"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_factory_state(app: AppHandle) -> Result<FactoryState, FactoryError> {
    ops_control::get_state_impl(&app, &BUFFER, &LiveEffects)
}

/// FOR-FR-QIHM: `"approve factory item (item_id, plan_revision)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn approve_factory_item(
    app: AppHandle,
    item_id: String,
    plan_revision: String,
    decided_at: Option<DecisionContext>,
) -> Result<ApprovalAnswer, FactoryError> {
    author(&app, decided_at).approve(&item_id, &plan_revision)
}

/// FOR-FR-WGVT: `"revoke factory approval (item_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn revoke_factory_approval(
    app: AppHandle,
    item_id: String,
) -> Result<ApprovalAnswer, FactoryError> {
    author(&app, None).revoke(&item_id)
}

/// FOR-FR-MNAD: `"get ready effect (item_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_ready_effect(app: AppHandle, item_id: String) -> Result<ReadyEffect, FactoryError> {
    ready::effect_impl(&app, &BUFFER, &LiveEffects, &item_id)
}

/// FOR-FR-SDXP: `"link task (item_id, task_text)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn link_task_text(
    app: AppHandle,
    item_id: String,
    task_text: TaskText,
) -> Result<FactoryItem, FactoryError> {
    ops_items::link_task_text_impl(&app, &BUFFER, &LiveEffects, &item_id, task_text)
}

/// FOR-FR-NVRM to FOR-FR-YVYL: `"create feature tasks (feature_id,
/// plan_revision, order, approve)"`. Only the author's surface calls it
/// (FOR-FR-PSZE): no agent tool reaches it.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn add_feature_tasks(
    app: AppHandle,
    feature_id: String,
    plan_revision: String,
    order: Vec<TaskOrder>,
    approve: bool,
) -> Result<FeatureTasksAnswer, FactoryError> {
    author(&app, None).create_tasks(CreateTasks {
        feature_id: &feature_id,
        plan_revision: &plan_revision,
        order: &order,
        only: None,
        approve,
    })
}

/// FOR-FR-GXWP: `"go feature tasks (feature_id, task_ids, approve)"`. Only the
/// author's surface calls it (FOR-FR-PSZE): no agent tool reaches it.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn go_feature_tasks(
    app: AppHandle,
    feature_id: String,
    task_ids: Vec<String>,
    approve: bool,
    decided_at: Option<DecisionContext>,
) -> Result<FeatureTasksAnswer, FactoryError> {
    author(&app, decided_at).go_tasks(&feature_id, &task_ids, approve)
}

/// FOR-FR-UBZD: `"preview factory go (scope, order)"`. It writes nothing.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn preview_factory_go(
    app: AppHandle,
    scope: GoScope,
    order: Vec<TaskOrder>,
) -> Result<GoPreview, FactoryError> {
    super::orchestrator::go::preview::preview_impl(&app, &BUFFER, &LiveEffects, &scope, &order)
}

/// FOR-FR-MPXG: `"go factory (scope, plan_revision, seen, order, hold,
/// merge_rule)"`. Only the author's surface calls it (FOR-FR-PSZE): no agent
/// tool reaches it.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn go_factory(
    app: AppHandle,
    scope: GoScope,
    plan_revision: String,
    seen: Vec<Seen>,
    order: Vec<TaskOrder>,
    hold: Vec<Hold>,
    merge_rule: Option<MergeRule>,
    decided_at: Option<DecisionContext>,
) -> Result<GoAnswer, FactoryError> {
    let go = Go { scope, plan_revision, seen, order, hold, merge_rule };
    author(&app, decided_at).go(go)
}

/// FMR-FR-FJRP: `"set factory merge rule (scope, rule)"`. No agent tool reaches
/// it (FMR-FR-KDIX).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_factory_merge_rule(
    app: AppHandle,
    scope: AutonomyScope,
    rule: Option<MergeRule>,
) -> Result<FactoryState, FactoryError> {
    super::merge_rule::ops::set_rule_impl(&app, &BUFFER, &LiveEffects, scope, rule)
}

/// FMR-FR-QHIS: `"merge factory item (item_id, expected_head,
/// accept_reasons)"`. No agent tool reaches it (FMR-FR-KDIX).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn merge_factory_item(
    app: AppHandle,
    item_id: String,
    expected_head: String,
    accept_reasons: Vec<MergeReason>,
    decided_at: Option<DecisionContext>,
) -> Result<FactoryItem, FactoryError> {
    author(&app, decided_at).merge(&item_id, &expected_head, accept_reasons)
}

/// FOR-FR-YVJQ: `"set factory shelf (target, entry)"`. No agent tool reaches
/// it.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_factory_shelf(
    app: AppHandle,
    target: ShelfTarget,
    entry: Option<ShelfNote>,
) -> Result<FactoryState, FactoryError> {
    ops_shelf::set_shelf_impl(&app, &BUFFER, &LiveEffects, target, entry)
}

/// FOR-FR-DQKL: `"add factory adhoc item (task id, name, openspec change)"`.
/// Only the author's surface calls it (FOR-FR-XWNB): no agent tool reaches it.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn add_factory_adhoc_item(
    app: AppHandle,
    task_id: String,
    name: String,
    openspec_change: Option<String>,
) -> Result<FactoryItem, FactoryError> {
    ops_adhoc::add_adhoc_impl(&app, &BUFFER, &LiveEffects, &task_id, &name, openspec_change)
}

/// FOR-FR-MSQP: `"set factory autonomy (scope, level)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_factory_autonomy(
    app: AppHandle,
    scope: AutonomyScope,
    level: Option<AutonomyLevel>,
) -> Result<FactoryState, FactoryError> {
    ops_control::set_autonomy_impl(&app, &BUFFER, &LiveEffects, scope, level)
}

/// FOR-FR-OEMA: `"start factory runs (item_ids, hold)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn start_factory_runs(
    app: AppHandle,
    item_ids: Vec<String>,
    hold: Vec<Hold>,
    decided_at: Option<DecisionContext>,
) -> Result<StartResult, FactoryError> {
    let result = author(&app, decided_at).start_runs(item_ids, hold)?;
    super::orchestrator::recompute::schedule(&app);
    Ok(result)
}

/// FOR-FR-SDCO: `"release factory hold (item_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn release_factory_hold(app: AppHandle, item_id: String) -> Result<FactoryState, FactoryError> {
    ops_holds::release_hold_impl(&app, &BUFFER, &LiveEffects, &item_id)
}

/// FOR-FR-EMCT, FOR-FR-KDSM: what a restart and a send back answer.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestartedItem {
    pub run_id: String,
}

/// FOR-FR-EMCT: `"restart factory item (item_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn restart_factory_item(
    app: AppHandle,
    item_id: String,
    decided_at: Option<DecisionContext>,
) -> Result<RestartedItem, FactoryError> {
    let restarted = author(&app, decided_at).restart(&item_id);
    // FOR-FR-AQZL: a refused start can leave a discarded run.
    super::orchestrator::recompute::schedule(&app);
    restarted.map(|run_id| RestartedItem { run_id })
}

/// FOR-FR-KDSM: `"send back factory item (item_id, instruction)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn send_back_factory_item(
    app: AppHandle,
    item_id: String,
    instruction: String,
    decided_at: Option<DecisionContext>,
) -> Result<RestartedItem, FactoryError> {
    let run_id = author(&app, decided_at).send_back(&item_id, &instruction)?;
    super::orchestrator::recompute::schedule(&app);
    Ok(RestartedItem { run_id })
}

/// FOR-FR-QJMR: `"pause factory (reason)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn pause_factory(app: AppHandle, reason: PauseReason) -> Result<FactoryState, FactoryError> {
    ops_control::pause_impl(&app, &BUFFER, &LiveEffects, reason)
}

/// FOR-FR-CEUR: `"resume factory"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn resume_factory(
    app: AppHandle,
    decided_at: Option<DecisionContext>,
) -> Result<FactoryState, FactoryError> {
    author(&app, decided_at).resume()
}

/// FOR-FR-KNKB: `"set factory item profile (item_id, role, profile)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_factory_item_profile(
    app: AppHandle,
    item_id: String,
    role: ProfileRole,
    profile: Option<String>,
) -> Result<FactoryItem, FactoryError> {
    ops_items::set_profile_impl(&app, &BUFFER, &LiveEffects, &item_id, role, profile)
}

/// FOR-FR-EXVF: `"load feature stories (item_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_feature_stories(
    app: AppHandle,
    item_id: String,
) -> Result<FeatureStories, FactoryError> {
    ops_items::load_stories_impl(&app, &BUFFER, &item_id)
}

/// FOR-FR-DBTP: `"preview queue change (change)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn preview_queue_change(
    app: AppHandle,
    change: QueueChange,
) -> Result<QueuePreview, FactoryError> {
    ops_control::preview_impl(&app, &BUFFER, &LiveEffects, change)
}

/// FOR-FR-TCQT: `"apply queue change (change, plan_revision)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn apply_queue_change(
    app: AppHandle,
    change: QueueChange,
    plan_revision: String,
) -> Result<FactoryState, FactoryError> {
    author(&app, None).change_queue(change, &plan_revision)
}

/// FOR-FR-JNZO: `"decide queue proposal (proposal_id, decision, plan_revision)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn decide_queue_proposal(
    app: AppHandle,
    proposal_id: String,
    decision: ProposalDecision,
    plan_revision: String,
    decided_at: Option<DecisionContext>,
) -> Result<FactoryState, FactoryError> {
    author(&app, decided_at).decide_queue(&proposal_id, decision, &plan_revision)
}

/// DIB-FR-EEKX: `"accept inbox recommendations (items)"`. No agent tool reaches it
/// (DIB-FR-GBVX).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn accept_inbox_recommendations(
    app: AppHandle,
    items: Vec<Chosen>,
) -> Result<Vec<AcceptedItem>, FactoryError> {
    author(&app, None).accept_inbox(&items)
}

/// DIB-FR-YYFM: `"reject inbox item (id, basis)"`. No agent tool reaches it
/// (DIB-FR-GBVX).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn reject_inbox_item(
    app: AppHandle,
    id: String,
    basis: String,
    decided_at: Option<DecisionContext>,
) -> Result<(), FactoryError> {
    author(&app, decided_at).reject_inbox(&id, &basis)
}

/// DIB-FR-RPGJ: `"list factory inbox"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_factory_inbox(app: AppHandle) -> Result<Vec<InboxItem>, FactoryError> {
    // EDN-FR-DLXK: an edit that waited for a task that is gone waits for the author.
    crate::prompt_proposals::reopen_all_orphans(&app);
    super::inbox::ops::list_impl(&app, &BUFFER, &LiveEffects)
}

/// SPL-FR-TNGS: `"load factory spend (scope)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_factory_spend(app: AppHandle, scope: SpendScope) -> Result<Spend, FactoryError> {
    super::spend::ops::load_impl(&app, &BUFFER, scope)
}

/// SPL-FR-OPOU: `"set factory limit (scope, limit)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_factory_limit(
    app: AppHandle,
    scope: SpendScope,
    limit: Option<SpendLimit>,
    decided_at: Option<DecisionContext>,
) -> Result<Spend, FactoryError> {
    author(&app, decided_at).set_limit(scope, limit)
}

/// TCV-FR-YUSN: `"load task coverage"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_task_coverage(app: AppHandle) -> Result<Vec<TaskCoverage>, FactoryError> {
    super::coverage::load_impl(&app, &BUFFER, &LiveEffects)
}

/// FBR-FR-JZNK: `"get factory brief (since)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_factory_brief(
    app: AppHandle,
    since: Option<String>,
) -> Result<FactoryBrief, FactoryError> {
    brief::get_brief_impl(&app, &BUFFER, &LiveEffects, since.as_deref())
}

/// FBR-FR-ESSI: `"mark factory brief seen (at)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn mark_factory_brief_seen(app: AppHandle, at: String) -> Result<(), FactoryError> {
    brief::mark_seen_impl(&app, &BUFFER, &at)
}

/// FBR-FR-BJEJ: `"set factory focus (focus)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_factory_focus(
    app: AppHandle,
    focus: Option<Focus>,
    decided_at: Option<DecisionContext>,
) -> Result<FactoryBrief, FactoryError> {
    author(&app, decided_at).set_focus(focus)
}

/// FBR-FR-LIII: `"decide focus proposal (proposal_id, decision)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn decide_focus_proposal(
    app: AppHandle,
    proposal_id: String,
    decision: ProposalDecision,
    decided_at: Option<DecisionContext>,
) -> Result<FactoryBrief, FactoryError> {
    author(&app, decided_at).decide_focus(&proposal_id, decision)
}
