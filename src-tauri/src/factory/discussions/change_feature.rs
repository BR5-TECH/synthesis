//! AGC-FR-GLYA: the feature that a task belongs to, as a turn of the
//! discussion of that task reads it. It reads and changes nothing.

use tauri::{AppHandle, Runtime};

use crate::factory::hld::TaskText;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::ops_items::load_stories_impl;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::flow_validation::model::Kind;
use crate::logging::BUFFER;

/// The feature of a task, with its stories and one line for each
/// other task of the feature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeFeature {
    pub id: String,
    pub name: String,
    pub stories: String,
    pub siblings: Vec<String>,
}

/// The feature of the task, or `None` where it belongs to none or the Factory
/// state cannot be read.
pub fn change_feature<R: Runtime>(app: &AppHandle<R>, task_id: &str) -> Option<ChangeFeature> {
    let snapshot = Snapshot::take(app, &LiveEffects).ok()?;
    let id = feature_of(&snapshot, task_id)?;
    let name = snapshot.plan.item(&id).map(|i| i.name.clone()).unwrap_or_default();
    let stories = load_stories_impl(app, &BUFFER, &id).map(|s| s.text).unwrap_or_default();
    let siblings = siblings(&snapshot, &id, task_id);
    Some(ChangeFeature { id, name, stories, siblings })
}

/// The feature that the task belongs to: from the record of an unpublished
/// task, or from the plan item that links the task.
fn feature_of(snapshot: &Snapshot, task_id: &str) -> Option<String> {
    if let Some(record) = snapshot.unpublished().into_iter().find(|u| u.task_id == task_id) {
        return Some(record.feature_id);
    }
    let item =
        snapshot.view.items.iter().find(
            |i| matches!(&i.task_text, Some(TaskText::Task { task_id: d }) if d == task_id),
        )?;
    let parent = snapshot.plan.item(&item.item_id)?.parent_id.clone()?;
    (snapshot.plan.item(&parent)?.kind == Kind::Feature).then_some(parent)
}

/// One line for each other task of the feature.
fn siblings(snapshot: &Snapshot, feature_id: &str, task_id: &str) -> Vec<String> {
    let name = |id: &str| {
        crate::tasks::read_task_record(&snapshot.root, id)
            .map(|r| r.name)
            .unwrap_or_else(|_| id.to_string())
    };
    let unpublished = snapshot.unpublished();
    let mut lines: Vec<String> = Vec::new();
    for u in unpublished.iter().filter(|u| u.feature_id == feature_id && u.task_id != task_id) {
        let mut line = format!("- task {} \"{}\", not in the plan", u.task_id, name(&u.task_id));
        let after = snapshot.order_of(u);
        if !after.is_empty() {
            line.push_str(&format!(", after {}", after.join(", ")));
        }
        lines.push(line);
    }
    for item in snapshot.view.items.iter() {
        let under = snapshot
            .plan
            .item(&item.item_id)
            .is_some_and(|i| i.parent_id.as_deref() == Some(feature_id));
        let Some(TaskText::Task { task_id: id }) = &item.task_text else { continue };
        if !under || id == task_id || unpublished.iter().any(|u| u.task_id == *id) {
            continue;
        }
        let mut line = format!("- task {id} \"{}\", plan item {}", name(id), item.item_id);
        if !item.waits_on.is_empty() {
            line.push_str(&format!(", after {}", item.waits_on.join(", ")));
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factory::orchestrator::ops_publish::{
        attach_task, record_unpublished_task, set_task_order,
    };
    use crate::factory::orchestrator::tests_fake::flow_harness;

    // AGC-FR-GLYA: a task of a feature, with a task or with none, names
    // its feature, the stories, and the others with their order. Another task
    // belongs to no feature.
    #[test]
    fn a_task_knows_its_feature() {
        let h = flow_harness();
        let (app, root) = (h.handle(), h.root());
        let task =
            |name: &str| crate::tasks::create_task_impl(&root, Some(name), None).unwrap().task.id;
        let (one, two, plan_item, other) = (task("One"), task("Two"), task("Task"), task("Other"));
        for id in [&one, &two] {
            record_unpublished_task(&app, &BUFFER, &LiveEffects, "f1", id).unwrap();
        }
        set_task_order(&app, &BUFFER, &LiveEffects, &two, vec!["d-dropped".into(), one.clone()])
            .unwrap();
        attach_task(&app, &BUFFER, &LiveEffects, "t1", &plan_item).unwrap();
        let of_one = change_feature(&app, &one).unwrap();
        assert_eq!((of_one.id.as_str(), of_one.name.as_str()), ("f1", "Secret feature"));
        assert!(of_one.stories.contains("Given a story"));
        let lines = [
            format!("- task {two} \"Two\", not in the plan, after {one}"),
            format!("- task {plan_item} \"Task\", plan item t1"),
        ];
        assert_eq!(of_one.siblings, lines);
        let of_task = change_feature(&app, &plan_item).unwrap();
        assert_eq!(of_task.siblings[0], format!("- task {one} \"One\", not in the plan"));
        assert_eq!(change_feature(&app, &other), None);
    }
}
