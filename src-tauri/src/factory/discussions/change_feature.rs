//! AGC-FR-GLYA: the feature that a draft is a change request of, as a turn of
//! the discussion of that draft reads it. It reads and changes nothing.

use tauri::{AppHandle, Runtime};

use crate::factory::hld::ChangeRequestRef;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::ops_items::load_stories_impl;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::flow_validation::model::Kind;
use crate::logging::BUFFER;

/// The feature of a change request, with its stories and one line for each
/// other change request of the feature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeFeature {
    pub id: String,
    pub name: String,
    pub stories: String,
    pub siblings: Vec<String>,
}

/// The feature of the draft, or `None` where it belongs to none or the Factory
/// state cannot be read.
pub fn change_feature<R: Runtime>(app: &AppHandle<R>, draft_id: &str) -> Option<ChangeFeature> {
    let snapshot = Snapshot::take(app, &LiveEffects).ok()?;
    let id = feature_of(&snapshot, draft_id)?;
    let name = snapshot.plan.item(&id).map(|i| i.name.clone()).unwrap_or_default();
    let stories = load_stories_impl(app, &BUFFER, &id).map(|s| s.text).unwrap_or_default();
    let siblings = siblings(&snapshot, &id, draft_id);
    Some(ChangeFeature { id, name, stories, siblings })
}

/// The feature that the draft is a change request of: of an unpublished one, or
/// of the task that takes the draft.
fn feature_of(snapshot: &Snapshot, draft_id: &str) -> Option<String> {
    if let Some(record) = snapshot.unpublished().into_iter().find(|u| u.draft_id == draft_id) {
        return Some(record.feature_id);
    }
    let item = snapshot.view.items.iter().find(|i| {
        matches!(&i.change_request, Some(ChangeRequestRef::Draft { draft_id: d }) if d == draft_id)
    })?;
    let parent = snapshot.plan.item(&item.item_id)?.parent_id.clone()?;
    (snapshot.plan.item(&parent)?.kind == Kind::Feature).then_some(parent)
}

/// One line for each other change request of the feature.
fn siblings(snapshot: &Snapshot, feature_id: &str, draft_id: &str) -> Vec<String> {
    let name = |id: &str| {
        crate::drafts::read_draft_record(&snapshot.root, id)
            .map(|r| r.name)
            .unwrap_or_else(|_| id.to_string())
    };
    let unpublished = snapshot.unpublished();
    let mut lines: Vec<String> = Vec::new();
    for u in unpublished.iter().filter(|u| u.feature_id == feature_id && u.draft_id != draft_id) {
        let mut line = format!("- change {} \"{}\", no task yet", u.draft_id, name(&u.draft_id));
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
        let Some(ChangeRequestRef::Draft { draft_id: id }) = &item.change_request else { continue };
        if !under || id == draft_id || unpublished.iter().any(|u| u.draft_id == *id) {
            continue;
        }
        let mut line = format!("- change {id} \"{}\", task {}", name(id), item.item_id);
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
        attach_change_request, record_unpublished_change_request, set_change_request_order,
    };
    use crate::factory::orchestrator::tests_fake::flow_harness;

    // AGC-FR-GLYA: a change request of a feature, with a task or with none, names
    // its feature, the stories, and the others with their order. Another draft
    // belongs to no feature.
    #[test]
    fn a_change_request_knows_its_feature() {
        let h = flow_harness();
        let (app, root) = (h.handle(), h.root());
        let draft = |name: &str| {
            crate::drafts::create_draft_impl(&root, Some(name), None).unwrap().draft.id
        };
        let (one, two, plan_item, other) =
            (draft("One"), draft("Two"), draft("Task"), draft("Other"));
        for id in [&one, &two] {
            record_unpublished_change_request(&app, &BUFFER, &LiveEffects, "f1", id).unwrap();
        }
        set_change_request_order(
            &app,
            &BUFFER,
            &LiveEffects,
            &two,
            vec!["d-dropped".into(), one.clone()],
        )
        .unwrap();
        attach_change_request(&app, &BUFFER, &LiveEffects, "t1", &plan_item).unwrap();
        let of_one = change_feature(&app, &one).unwrap();
        assert_eq!((of_one.id.as_str(), of_one.name.as_str()), ("f1", "Secret feature"));
        assert!(of_one.stories.contains("Given a story"));
        let lines = [
            format!("- change {two} \"Two\", no task yet, after {one}"),
            format!("- change {plan_item} \"Task\", task t1"),
        ];
        assert_eq!(of_one.siblings, lines);
        let of_task = change_feature(&app, &plan_item).unwrap();
        assert_eq!(of_task.siblings[0], format!("- change {one} \"One\", no task yet"));
        assert_eq!(change_feature(&app, &other), None);
    }
}
