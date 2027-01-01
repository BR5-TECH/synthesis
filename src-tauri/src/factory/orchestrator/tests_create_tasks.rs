//! The tests of the unpublished tasks of a feature and of the action
//! that makes their tasks (`FOR-factory-orchestrator.md` FOR-FR-KZHC to
//! FOR-FR-YVYL), with the fake tracker of `GDP-github-delivery-plan.md` and the
//! fake seam.

use super::model::{ApprovalState, FeatureTasksAnswer, TaskOrder, UnpublishedView};
use super::ops_control::get_state_impl;
use super::ops_create_tasks::{add_feature_tasks_impl, CreateTasks};
use super::ops_go_tasks::go_feature_tasks_impl;
use super::ops_items::link_task_text_impl;
use super::ops_publish::{record_unpublished_task, set_task_order};
use super::store::{home, load, UnpublishedTask};
use super::tests_fake::{flow_harness, FakeEffects, FLOW};
use crate::delivery::github::load_plan_impl;
use crate::delivery::github::tests::fake::{listen, Harness};
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::events::FACTORY_CHANGED;
use crate::factory::FactoryError;
use crate::logging::BUFFER;

/// The plan of `Harness::github_plan`: epic `issue-1`, feature `issue-2`
/// that cites `A-1`, and task `issue-3`. The calls of the fake are cleared.
pub(in crate::factory::orchestrator) fn github() -> Harness {
    let h = Harness::github_plan();
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::Github,
        ..DeliverySettings::default()
    });
    h.fake.lock().issues.iter_mut().find(|i| i.number == 2).unwrap().body =
        "Given a story.\n\nHLD: A-1".into();
    load_plan_impl(&h.handle(), true).unwrap();
    h.fake.lock().calls.clear();
    h
}

/// A task with the name `name` and the prompt `prompt`. Answers its id.
pub(in crate::factory::orchestrator) fn task(h: &Harness, name: &str, prompt: &str) -> String {
    let root = h.root();
    let created = crate::tasks::create_task_impl(&root, Some(name), None).unwrap();
    crate::tasks::save_task_file_impl(&root, &created.task.id, &created.file, prompt).unwrap();
    created.task.id
}

fn pair(feature_id: &str, task_id: &str) -> UnpublishedTask {
    UnpublishedTask::new(feature_id, task_id)
}

fn view(feature_id: &str, task_id: &str) -> UnpublishedView {
    UnpublishedView::of(&pair(feature_id, task_id))
}

fn unpublished(h: &Harness, fx: &FakeEffects) -> Vec<UnpublishedView> {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap().unpublished
}

/// A task that is an unpublished task of the feature.
pub(in crate::factory::orchestrator) fn change(
    h: &Harness,
    fx: &FakeEffects,
    feature: &str,
    name: &str,
    prompt: &str,
) -> String {
    let id = task(h, name, prompt);
    record_unpublished_task(&h.handle(), &BUFFER, fx, feature, &id).unwrap();
    id
}

/// The order as the frontend sends it.
pub(in crate::factory::orchestrator) fn waits(task_id: &str, after: &[&str]) -> TaskOrder {
    serde_json::from_value(serde_json::json!({ "taskId": task_id, "after": after })).unwrap()
}

/// The action with the revision of the plan now.
fn create(
    h: &Harness,
    fx: &FakeEffects,
    feature_id: &str,
    order: &[TaskOrder],
    approve: bool,
) -> Result<FeatureTasksAnswer, FactoryError> {
    let app = h.handle();
    let revision = get_state_impl(&app, &BUFFER, fx).unwrap().plan_revision;
    let args = CreateTasks { feature_id, plan_revision: &revision, order, only: None, approve };
    add_feature_tasks_impl(&app, &BUFFER, fx, args)
}

pub(in crate::factory::orchestrator) fn approval(
    h: &Harness,
    fx: &FakeEffects,
    id: &str,
) -> ApprovalState {
    let state = get_state_impl(&h.handle(), &BUFFER, fx).unwrap();
    state.items.iter().find(|i| i.item_id == id).unwrap().approval
}

fn number(item_id: Option<&String>) -> u64 {
    item_id.unwrap().trim_start_matches("issue-").parse().unwrap()
}

// FOR-FR-KZHC, FOR-FR-OBVS, FOR-FR-KXZU: a record is kept in the Factory
// state, a second record of the same pair adds nothing, and the state
// returns it. A new record emits "factory changed", and the same one again
// emits nothing.
#[test]
fn a_task_is_recorded_once_for_its_feature() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let id = task(&h, "Coverage", "What the system must do.");
    let seen = listen(&app, FACTORY_CHANGED);
    for _ in 0..2 {
        record_unpublished_task(&app, &BUFFER, &fx, "issue-2", &id).unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
    assert_eq!(load(&home(&app).unwrap()).unwrap().unpublished, vec![pair("issue-2", &id)]);
    assert_eq!(unpublished(&h, &fx), vec![view("issue-2", &id)]);
    assert!(h.fake.writes().is_empty(), "{:?}", h.fake.writes());
}

// FOR-FR-OBVS, FOR-FR-MDXF: the state leaves out a record whose task is not
// active, whose task does not exist, or whose task a plan item links. The pass
// after an archive tells the surfaces, though no status changed.
#[test]
fn the_state_leaves_out_a_task_that_is_gone_archived_or_linked() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let kept = task(&h, "Kept", "Kept.");
    let archived = task(&h, "Archived", "Archived.");
    let linked = task(&h, "Linked", "Linked.");
    for id in [&kept, &archived, &linked, &"d-missing".to_string()] {
        record_unpublished_task(&app, &BUFFER, &fx, "issue-2", id).unwrap();
    }
    let pass = || super::recompute::recompute_impl(&app, &BUFFER, &fx);
    pass();
    let seen = listen(&app, FACTORY_CHANGED);
    pass();
    assert_eq!(seen.lock().unwrap().len(), 0);
    crate::tasks::set_task_status_impl(&h.root(), &archived, crate::tasks::TaskStatus::Archived)
        .unwrap();
    pass();
    assert_eq!(seen.lock().unwrap().len(), 1);
    let task_text = TaskText::Task { task_id: linked.clone() };
    link_task_text_impl(&app, &BUFFER, &fx, "issue-3", task_text).unwrap();
    assert_eq!(unpublished(&h, &fx), vec![view("issue-2", &kept)]);
}

// FOR-FR-NVRM, FOR-FR-UTFO: each refusal comes before the first write.
#[test]
fn a_create_refuses_before_it_writes() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let a = change(&h, &fx, "issue-2", "A", "Text.");
    let b = change(&h, &fx, "issue-2", "B", "Text.");
    let other = task(&h, "Other", "Text.");
    let cycle = [waits(&a, &[&b]), waits(&b, &[&a])];
    let rows: [(&str, &str, &[TaskOrder]); 4] = [
        ("unknown_item", "issue-99", &[]),
        ("not_a_feature", "issue-3", &[]),
        ("unknown_task", "issue-2", &[waits(&other, &[])]),
        ("order_cycle", "issue-2", &cycle),
    ];
    for (code, feature, order) in rows {
        assert_eq!(create(&h, &fx, feature, order, true).unwrap_err().code, code);
    }
    let old = CreateTasks {
        feature_id: "issue-2",
        plan_revision: "old",
        order: &[],
        only: None,
        approve: true,
    };
    assert_eq!(add_feature_tasks_impl(&app, &BUFFER, &fx, old).unwrap_err().code, "stale_plan");
    assert!(h.fake.writes().is_empty(), "{:?}", h.fake.writes());
    assert_eq!(unpublished(&h, &fx), vec![view("issue-2", &a), view("issue-2", &b)]);

    h.fake.lock().issues.iter_mut().find(|i| i.number == 2).unwrap().state = "closed".into();
    load_plan_impl(&app, true).unwrap();
    assert_eq!(create(&h, &fx, "issue-2", &[], true).unwrap_err().code, "delivered_outside");
}

// FOR-FR-NVRM, FOR-FR-EWIO, FOR-FR-LLEM, FOR-FR-FDHE, FOR-FR-HJIP, FOR-FR-NYEM: one action
// makes each task under the feature, with the prompt and the HLD line as its
// body, links its task, writes the order as an edge, and approves the feature
// and the tasks. The records then go, and the surfaces read the state again.
#[test]
fn one_action_creates_orders_and_approves_the_tasks() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let second = change(&h, &fx, "issue-2", "Show it", "Show.");
    let first = change(&h, &fx, "issue-2", "Check it", "## Intent\n\nCheck the tasks.\n");
    // The stored order holds where the author sends none. An id that names
    // nothing has no effect.
    let after = vec![first.clone(), "d-gone".to_string()];
    set_task_order(&app, &BUFFER, &fx, &second, after).unwrap();
    assert_eq!(unpublished(&h, &fx)[0].after, std::slice::from_ref(&first));
    let seen = listen(&app, FACTORY_CHANGED);
    let shares = crate::synthesis_store::tests::ShareLog::install(&app);
    let answer = create(&h, &fx, "issue-2", &[], true).unwrap();
    assert!(answer.complete && answer.error.is_none() && answer.status_error.is_none());
    // SBY-FR-XOMT: a task that goes into the plan is shared.
    assert_eq!(shares.take(), [first.as_str(), second.as_str()]);
    let tasks: Vec<&str> = answer.tasks.iter().map(|t| t.task_id.as_str()).collect();
    assert_eq!(tasks, [first.as_str(), second.as_str()], "in the order of the work");
    let (one, two) =
        (number(answer.tasks[0].item_id.as_ref()), number(answer.tasks[1].item_id.as_ref()));
    {
        let s = h.fake.lock();
        let made = |n: u64| s.issues.iter().find(|i| i.number == n).unwrap();
        assert_eq!(made(one).title, "Check it");
        assert_eq!(made(one).body, "## Intent\n\nCheck the tasks.\n\nFrom the HLD: A-1");
        assert_eq!(made(one).issue_type.as_deref(), Some("Task"));
        assert_eq!(made(one).parent.as_ref().map(|p| p.number), Some(2));
        let blockers: Vec<u64> = made(two).blocked_by.iter().map(|b| b.number).collect();
        assert_eq!(blockers, [one]);
    }
    let state = get_state_impl(&app, &BUFFER, &fx).unwrap();
    for (plan_item, task_id) in [(one, &first), (two, &second)] {
        let item = state.items.iter().find(|i| i.item_id == format!("issue-{plan_item}")).unwrap();
        let wanted = TaskText::Task { task_id: task_id.clone() };
        assert_eq!(item.task_text, Some(wanted));
        assert_eq!(item.approval, ApprovalState::Approved);
    }
    assert_eq!(approval(&h, &fx, "issue-2"), ApprovalState::Approved);
    assert!(load(&home(&app).unwrap()).unwrap().unpublished.is_empty());
    assert!(!seen.lock().unwrap().is_empty());
    assert_eq!(create(&h, &fx, "issue-2", &[], true).unwrap_err().code, "nothing_to_create");
}

// FOR-FR-FDHE: with `approve` false, nothing is approved, and the order of the
// author takes the place of the stored one. It can name a task of the plan.
#[test]
fn the_author_can_create_without_an_approval() {
    let h = github();
    let fx = FakeEffects::default();
    let id = change(&h, &fx, "issue-2", "A", "Text.");
    let answer = create(&h, &fx, "issue-2", &[waits(&id, &["issue-3"])], false).unwrap();
    let plan_item = answer.tasks[0].item_id.clone().unwrap();
    assert_eq!(approval(&h, &fx, &plan_item), ApprovalState::Proposed);
    assert_eq!(approval(&h, &fx, "issue-2"), ApprovalState::Proposed);
    let state = get_state_impl(&h.handle(), &BUFFER, &fx).unwrap();
    let item = state.items.iter().find(|i| i.item_id == plan_item).unwrap();
    assert_eq!(item.waits_on, ["issue-3"]);
}

// FOR-FR-JWAH, FOR-FR-FDHE, FOR-FR-OBVS, FOR-FR-LLEM, FOR-FR-AXWL: the action
// can stop at each write. The answer and the state name what exists, nothing is
// approved before the last edge exists, and the same call again ends it with two
// tasks and each edge once. A Ready status that GitHub does not take stops
// nothing: the approvals stay, and the answer carries the error.
#[test]
fn a_create_that_stops_continues_and_makes_no_second_task() {
    let mut stops = Vec::new();
    for writes in 0.. {
        let h = github();
        let fx = FakeEffects::default();
        let a = change(&h, &fx, "issue-2", "A", "Text.");
        let b = change(&h, &fx, "issue-2", "B", "Text.");
        let before = h.fake.lock().issues.len();
        let order = [waits(&b, &[&a, "issue-3"])];
        {
            let mut s = h.fake.lock();
            s.writes_before_failure = Some(s.writes + writes);
        }
        let answer = create(&h, &fx, "issue-2", &order, true).unwrap();
        h.fake.lock().writes_before_failure = None;
        let wire = serde_json::to_value(&answer).unwrap();
        if answer.complete {
            assert!(wire["statusError"]["code"].is_string(), "{wire}");
            assert_eq!(wire["error"], serde_json::Value::Null);
            for id in ["issue-2"]
                .into_iter()
                .chain(answer.tasks.iter().filter_map(|t| t.item_id.as_deref()))
            {
                assert_eq!(approval(&h, &fx, id), ApprovalState::Approved, "{id}");
            }
            assert!(unpublished(&h, &fx).is_empty());
            break;
        }
        // The task that the failure is about, or none for an edge.
        stops.push(wire["error"]["taskId"].as_str().map(|id| if id == a { "a" } else { "b" }));
        assert_eq!(approval(&h, &fx, "issue-2"), ApprovalState::Proposed, "after {writes} writes");
        let held = serde_json::to_value(unpublished(&h, &fx)).unwrap();
        for (at, task_id) in [&a, &b].into_iter().enumerate() {
            assert_eq!(held[at]["taskId"], serde_json::json!(task_id), "after {writes} writes");
            assert_eq!(held[at]["itemId"], wire["tasks"][at]["itemId"], "after {writes} writes");
        }
        load_plan_impl(&h.handle(), true).unwrap();
        let again = create(&h, &fx, "issue-2", &[], true).unwrap();
        assert!(again.complete, "after {writes} writes: {:?}", again.error);
        let s = h.fake.lock();
        assert_eq!(s.issues.len(), before + 2, "after {writes} writes");
        let edges: usize = s.issues.iter().map(|i| i.blocked_by.len()).sum();
        assert_eq!(edges, 2, "after {writes} writes");
    }
    // Each task takes three writes, and each edge takes one.
    let (a, b) = (Some("a"), Some("b"));
    assert_eq!(stops, [a, a, a, b, b, b, None, None]);
}

// FOR-FR-JWAH, GDP-FR-LQWE: GitHub made the issue and its answer was lost. The
// same call again finds that issue, also where the author renamed the task.
#[test]
fn a_lost_answer_makes_no_second_task() {
    let h = github();
    let fx = FakeEffects::default();
    let id = change(&h, &fx, "issue-2", "A", "Text.");
    let before = h.fake.lock().issues.len();
    h.fake.lock().create_lost = true;
    let answer = create(&h, &fx, "issue-2", &[], true).unwrap();
    assert_eq!(answer.error.unwrap().code, "github_outcome_unknown");
    crate::tasks::rename_task_impl(&h.root(), &id, "B").unwrap();
    assert!(create(&h, &fx, "issue-2", &[], true).unwrap().complete);
    assert_eq!(h.fake.lock().issues.len(), before + 1);
}

// GDP-FR-LQWE: GitHub refused the first attempt and made nothing. A later task
// with the same title has its own task, so a retry does not take it.
#[test]
fn a_retry_does_not_take_the_task_of_another_change() {
    use crate::tasks::{set_task_status_impl, TaskStatus};
    let h = github();
    let fx = FakeEffects::default();
    let first = change(&h, &fx, "issue-2", "A", "Text.");
    {
        let mut s = h.fake.lock();
        s.writes_before_failure = Some(s.writes);
    }
    assert!(!create(&h, &fx, "issue-2", &[], true).unwrap().complete);
    h.fake.lock().writes_before_failure = None;
    set_task_status_impl(&h.root(), &first, TaskStatus::Archived).unwrap();
    change(&h, &fx, "issue-2", "A", "Text.");
    let other = create(&h, &fx, "issue-2", &[], true).unwrap();
    assert!(other.complete);
    set_task_status_impl(&h.root(), &first, TaskStatus::Active).unwrap();
    crate::tasks::rename_task_impl(&h.root(), &first, "B").unwrap();
    let again = create(&h, &fx, "issue-2", &[], true).unwrap();
    assert!(again.complete, "{:?}", again.error);
    assert_ne!(again.tasks[0].item_id, other.tasks[0].item_id);
}

// FOR-FR-GXWP: a go for named tasks leaves the other tasks and the feature as
// they are. It can stop at each write, and the same call again ends it with one
// plan item. A task that is not of the feature is refused before the first write.
#[test]
fn a_go_for_named_tasks_continues_and_touches_nothing_else() {
    for writes in 0.. {
        let h = github();
        let fx = FakeEffects::default();
        let other = change(&h, &fx, "issue-2", "Other", "Text.");
        let id = change(&h, &fx, "issue-2", "A", "Text.");
        set_task_order(&h.handle(), &BUFFER, &fx, &id, vec!["issue-3".into()]).unwrap();
        let before = h.fake.lock().issues.len();
        let go =
            |ids: &[String]| go_feature_tasks_impl(&h.handle(), &BUFFER, &fx, "issue-2", ids, true);
        let strange = [id.clone(), "d-missing".to_string()];
        assert_eq!(go(&strange).unwrap_err().code, "unknown_task");
        assert!(h.fake.writes().is_empty());
        {
            let mut s = h.fake.lock();
            s.writes_before_failure = Some(s.writes + writes);
        }
        let ids = [id.clone()];
        let first = go(&ids).unwrap();
        h.fake.lock().writes_before_failure = None;
        load_plan_impl(&h.handle(), true).unwrap();
        let answer = if first.complete { first.clone() } else { go(&ids).unwrap() };
        assert!(answer.complete, "after {writes} writes: {:?}", answer.error);
        let item = answer.tasks[0].item_id.clone().unwrap();
        assert_eq!(h.fake.lock().issues.len(), before + 1, "after {writes} writes");
        assert_eq!(approval(&h, &fx, &item), ApprovalState::Approved);
        assert_eq!(approval(&h, &fx, "issue-2"), ApprovalState::Proposed);
        assert_eq!(unpublished(&h, &fx), vec![view("issue-2", &other)]);
        let state = get_state_impl(&h.handle(), &BUFFER, &fx).unwrap();
        let made = state.items.iter().find(|i| i.item_id == item).unwrap();
        assert_eq!(made.waits_on, ["issue-3"]);
        if first.complete {
            break;
        }
    }
}

// FOR-FR-YVYL, FOR-FR-LLEM, FOR-FR-FDHE, FOR-FR-NVRM: a Flow plan takes all
// tasks and edges, and approves them. A refusal leaves the file as it was.
#[test]
fn a_flow_plan_takes_the_tasks_and_the_edges() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let a = change(&h, &fx, "f1", "A", "First paragraph.\n\nMore.");
    let b = change(&h, &fx, "f1", "B", "Text.");
    let file = || h.root().read_text(h.root().path().join(FLOW)).unwrap();
    let before = file();
    let cycle = [waits(&a, &[&b]), waits(&b, &[&a])];
    assert_eq!(create(&h, &fx, "f1", &cycle, true).unwrap_err().code, "order_cycle");
    assert_eq!(file(), before);
    let answer = create(&h, &fx, "f1", &[waits(&b, &[&a, "t2"])], true).unwrap();
    assert!(answer.complete);
    let ids: Vec<String> = answer.tasks.iter().filter_map(|t| t.item_id.clone()).collect();
    let doc = crate::flow_validation::model::parse_valid(&file()).unwrap();
    let item = |id: &str| doc.items.iter().find(|i| i.id == id).unwrap();
    assert_eq!(item(&ids[0]).description.as_deref(), Some("First paragraph."));
    assert_eq!(item(&ids[0]).parent_id.as_deref(), Some("f1"));
    assert_eq!(item(&ids[0]).task_id.as_deref(), Some(a.as_str()));
    assert_eq!(item(&ids[0]).hld.as_deref(), Some(&["A-1".to_string()][..]));
    let into: Vec<&str> =
        doc.edges.iter().filter(|e| e.to == ids[1]).map(|e| e.from.as_str()).collect();
    assert_eq!(into, [ids[0].as_str(), "t2"]);
    for id in &ids {
        assert_eq!(approval(&h, &fx, id), ApprovalState::Approved);
    }
    assert!(unpublished(&h, &fx).is_empty());
}

// FOR-FR-VGKX, FOR-FR-NVRM, FOR-FR-LLEM, FOR-FR-HJIP: a task can wait
// for one of another feature. With no task there, the action is refused and the
// order stays. With a task, the edge comes from that task.
#[test]
fn an_order_between_two_features_becomes_an_edge() {
    let h = two_features();
    let fx = FakeEffects::default();
    let first = change(&h, &fx, "f1", "First", "Text.");
    let later = change(&h, &fx, "f2", "Later", "Text.");
    set_task_order(&h.handle(), &BUFFER, &fx, &later, vec![first.clone()]).unwrap();

    let refused = create(&h, &fx, "f2", &[], true).unwrap_err();
    assert_eq!((refused.code.as_str(), refused.key), ("waits_for_left_out", Some(later.clone())));
    let all = unpublished(&h, &fx);
    assert_eq!(all.iter().find(|u| u.task_id == later).unwrap().after, [first]);

    let plan_item = create(&h, &fx, "f1", &[], true).unwrap().tasks[0].item_id.clone().unwrap();
    // The surfaces send back the order that they read.
    let all = unpublished(&h, &fx);
    assert_eq!(all[0].after, std::slice::from_ref(&plan_item));
    let made = create(&h, &fx, "f2", &[], true).unwrap().tasks[0].item_id.clone().unwrap();
    assert_eq!(blockers(&h, &made), [plan_item]);
}

/// The Flow plan of the tests with one more feature, `f2`, in the milestone.
pub(in crate::factory::orchestrator) fn two_features() -> Harness {
    let h = flow_harness();
    let mut body = super::tests_fake::plan_body();
    let feature =
        serde_json::json!({ "id": "f2", "kind": "feature", "name": "F2", "parentId": "m1" });
    body["items"].as_array_mut().unwrap().push(feature);
    h.write(FLOW, &body.to_string());
    h
}

/// The items that the Flow plan names as blockers of `item`.
pub(in crate::factory::orchestrator) fn blockers(h: &Harness, item: &str) -> Vec<String> {
    let file = h.root().read_text(h.root().path().join(FLOW)).unwrap();
    let doc = crate::flow_validation::model::parse_valid(&file).unwrap();
    doc.edges.iter().filter(|e| e.to == item).map(|e| e.from.clone()).collect()
}
