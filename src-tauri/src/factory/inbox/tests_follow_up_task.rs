//! The task of an accepted follow-up of a Factory run
//! (`RNF-run-notes-and-follow-ups.md` RNF-FR-GWOJ).

use super::tests_adapters::started_t1;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::model::{ApprovalState, FactoryItem, ItemStatus};
use crate::factory::orchestrator::ops_control::get_state_impl;
use crate::factory::orchestrator::recompute::recompute_impl;
use crate::factory::orchestrator::store::{home, load, update, StateFile};
use crate::factory::orchestrator::tests_fake::FakeEffects;
use crate::graduation::{
    decide_follow_up_with, record_follow_up, FollowUpDecision, FollowUpInput, FollowUpKind,
    GraduationRun,
};
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::AutonomyLevel;

/// The feature `f1` with its approved task `t1`, whose run `run-1` proposed one
/// follow-up for each title: `f1`, `f2`, and so on.
fn proposed(titles: &[&str]) -> (Harness, FakeEffects) {
    let (h, fx) = started_t1();
    let mut run = GraduationRun::new_for_test("run-1", "d1", "2026-01-01T00:00:00Z");
    crate::graduation::save_run(&h.handle(), &mut run).unwrap();
    for title in titles {
        let input = FollowUpInput {
            kind: FollowUpKind::Task,
            title: title.to_string(),
            description: format!("Do {title}."),
            reason: "It is not part of this task.".into(),
        };
        record_follow_up(&h.handle(), "run-1", input, "work", 1).unwrap();
    }
    (h, fx)
}

fn decide(
    h: &Harness,
    fx: &FakeEffects,
    id: &str,
    decision: FollowUpDecision,
) -> Result<String, String> {
    let run = decide_follow_up_with(&h.handle(), fx, "run-1", id, decision, None)?;
    Ok(run.follow_ups.iter().find(|f| f.id == id).unwrap().task_id.clone().unwrap())
}

/// The plan item of a task.
fn item_of(h: &Harness, fx: &FakeEffects, task_id: &str) -> Option<FactoryItem> {
    let text = Some(TaskText::Task { task_id: task_id.to_string() });
    let state = get_state_impl(&h.handle(), &BUFFER, fx).unwrap();
    state.items.into_iter().find(|i| i.task_text == text)
}

/// The items that have a level of their own.
fn levels(h: &Harness) -> Vec<(String, AutonomyLevel)> {
    let record = crate::factory::settings::read_record(&h.root()).unwrap();
    record.item_autonomy.into_iter().map(|m| (m.item_id, m.level)).collect()
}

// RNF-FR-GWOJ, RNF-FR-MBVE: the task of a run of a task under a feature is
// recorded as an unpublished task of that feature, once, and waits for the task
// of the run while that one is open; a run of no Factory item records none.
#[test]
fn the_task_of_a_factory_run_is_a_task_of_its_feature() {
    for (finished, after) in [(false, &["t1"][..]), (true, &[])] {
        let (h, fx) = started_t1();
        let app = h.handle();
        let set = |state: &mut StateFile| {
            state.task_mut("t1").merged = finished;
            Ok(())
        };
        update(&home(&app).unwrap(), set).unwrap();
        let feature = crate::graduation::record_task(&app, &fx, "run-1", "task-9");
        assert_eq!(feature.as_deref(), Some("f1"));
        let recorded = load(&home(&app).unwrap()).unwrap().unpublished;
        assert_eq!(recorded.len(), 1);
        assert_eq!(
            (recorded[0].feature_id.as_str(), recorded[0].task_id.as_str()),
            ("f1", "task-9")
        );
        assert_eq!(recorded[0].after, after);
        assert!(crate::graduation::record_task(&app, &fx, "run-x", "task-10").is_none());
    }
}

// RNF-FR-UYGH, RNF-FR-MBVE, FOR-FR-GXWP: one go puts the follow-up in the plan,
// approves it, and lets it alone run on its own. It starts when the task that
// proposed it is merged, and not before.
#[test]
fn a_go_on_a_follow_up_starts_it_after_its_origin() {
    let (h, fx) = proposed(&["Cache", "Index"]);
    let app = h.handle();
    // Another open task of the feature stays out of the go.
    let other = decide(&h, &fx, "f2", FollowUpDecision::Accept).unwrap();
    let before = fx.calls().len();
    let task = decide(&h, &fx, "f1", FollowUpDecision::Go).unwrap();
    let pass = || recompute_impl(&app, &BUFFER, &fx);
    pass();
    let item = item_of(&h, &fx, &task).expect("in the plan");
    assert_eq!((item.approval, item.status), (ApprovalState::Approved, ItemStatus::Waiting));
    assert_eq!(item.waits_on, ["t1"]);
    assert_eq!(levels(&h), [(item.item_id.clone(), AutonomyLevel::NextGate)]);
    assert!(item_of(&h, &fx, &other).is_none());
    assert_eq!(fx.calls().len(), before, "nothing starts beside its origin");

    let merge = |state: &mut StateFile| {
        state.task_mut("t1").merged = true;
        Ok(())
    };
    update(&home(&app).unwrap(), merge).unwrap();
    pass();
    assert_eq!(item_of(&h, &fx, &task).unwrap().status, ItemStatus::Running);
}

// RNF-FR-UYGH, RNF-FR-CZLT: `plan` approves nothing. The same decision again, or
// a go, continues for a follow-up whose task is not where the decision puts it,
// and makes no second task. A decision with nothing left to do is refused.
#[test]
fn a_decision_continues_for_an_accepted_follow_up() {
    let (h, fx) = proposed(&["Cache"]);
    let items = || get_state_impl(&h.handle(), &BUFFER, &fx).unwrap().items.len();
    let before = items();
    let task = decide(&h, &fx, "f1", FollowUpDecision::Accept).unwrap();
    assert!(item_of(&h, &fx, &task).is_none());
    for (decision, approval) in [
        (FollowUpDecision::Plan, ApprovalState::Proposed),
        (FollowUpDecision::Go, ApprovalState::Approved),
    ] {
        assert_eq!(decide(&h, &fx, "f1", decision).unwrap(), task);
        assert_eq!(item_of(&h, &fx, &task).unwrap().approval, approval);
        assert_eq!(items(), before + 1);
        assert_eq!(decide(&h, &fx, "f1", decision).unwrap_err(), "follow_up_decided");
    }
    // An approved task that does not run to the next gate is not where a go puts it.
    crate::factory::settings::change_record(&h.root(), |record| {
        record.item_autonomy.clear();
        Ok(())
    })
    .unwrap();
    assert_eq!(decide(&h, &fx, "f1", FollowUpDecision::Go).unwrap(), task);
    assert_eq!(levels(&h).len(), 1);
}

// FOR-FR-PASU, DIB-FR-OSKZ: a new task of a feature whose
// tasks are all merged brings the feature back to the author. It needs an
// `active` task, which the record above does not have.
#[test]
fn new_work_of_a_finished_feature_waits_for_its_go() {
    use crate::factory::inbox::model::InboxKind;
    use crate::factory::inbox::ops::list_impl;
    use crate::factory::orchestrator::ops_items::{approve_impl, link_task_text_impl};
    use crate::factory::orchestrator::ops_publish::record_unpublished_task;
    let (h, fx) = started_t1();
    let app = h.handle();
    let state = || get_state_impl(&app, &BUFFER, &fx).unwrap();
    let task_text = TaskText::Openspec { change: "c-t2".into() };
    link_task_text_impl(&app, &BUFFER, &fx, "t2", task_text).unwrap();
    approve_impl(&app, &BUFFER, &fx, "t2", &state().plan_revision).unwrap();
    update(&home(&app).unwrap(), |state| {
        state.task_mut("t1").merged = true;
        state.task_mut("t2").merged = true;
        Ok(())
    })
    .unwrap();
    let waits = || {
        let items = list_impl(&app, &BUFFER, &fx).unwrap();
        items.iter().any(|i| i.kind == InboxKind::Go && i.item_id.as_deref() == Some("f1"))
    };
    let feature = || state().items.into_iter().find(|i| i.item_id == "f1").unwrap().status;
    assert_eq!(feature(), ItemStatus::Merged);
    assert!(!waits(), "the feature is finished");
    let made = crate::tasks::create_task_impl(&h.root(), Some("Average"), None).unwrap();
    record_unpublished_task(&app, &BUFFER, &fx, "f1", &made.task.id).unwrap();
    assert!(waits(), "the new work waits for the author");
}
