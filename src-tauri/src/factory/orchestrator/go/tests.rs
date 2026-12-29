//! The tests of a Go on the plan (`FOR-factory-orchestrator.md` FOR-FR-UBZD to
//! FOR-FR-RJSG), with the fake tracker and the fake seam.

use std::collections::BTreeSet;

use super::super::model::{ApprovalState, FactoryState, Hold, ItemStatus};
use super::super::ops_control::{get_state_impl, pause_impl};
use super::super::ops_items::{approve_impl, link_task_text_impl};
use super::super::ops_publish::set_task_order;
use super::super::ops_shelf::{set_shelf_impl, ShelfNote};
use super::super::start::{start_due, start_factory_runs_impl};
use super::super::store::{home, load};
use super::super::tests_create_tasks::{blockers, change, github, two_features, waits};
use super::super::tests_fake::{flow_harness, FakeEffects};
use super::model::{Go, GoAnswer, GoPreview, GoScope, GoStep, LeftOutReason, WaitKind};
use super::preview::preview_impl;
use super::run::go_impl;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::model::PauseReason;
use crate::factory::FactoryError;
use crate::graduation::GraduationRunState;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::{AutonomyLevel, MergeRule, ShelfTarget};

pub fn state(h: &Harness, fx: &FakeEffects) -> FactoryState {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap()
}

pub fn seen_now(h: &Harness, fx: &FakeEffects, scope: &GoScope) -> GoPreview {
    preview_impl(&h.handle(), &BUFFER, fx, scope, &[]).unwrap()
}

/// The Go of a preview, with nothing cleared.
pub fn go_of(scope: &GoScope, preview: &GoPreview) -> Go {
    Go {
        scope: scope.clone(),
        plan_revision: preview.plan_revision.clone(),
        seen: preview.seen.clone(),
        order: Vec::new(),
        hold: Vec::new(),
        merge_rule: None,
    }
}

pub fn go(h: &Harness, fx: &FakeEffects, go: Go) -> Result<GoAnswer, FactoryError> {
    go_impl(&h.handle(), &BUFFER, fx, go, false)
}

fn feature(id: &str) -> GoScope {
    GoScope::Feature { item_id: id.into() }
}

fn link(h: &Harness, fx: &FakeEffects, ids: &[&str]) {
    for id in ids {
        let task_text = TaskText::Openspec { change: format!("c-{id}") };
        link_task_text_impl(&h.handle(), &BUFFER, fx, id, task_text).unwrap();
    }
}

fn ids<T>(items: &[T], id: impl Fn(&T) -> &str) -> Vec<String> {
    items.iter().map(|i| id(i).to_string()).collect()
}

fn statuses(state: &FactoryState, ids: &[&str]) -> Vec<ItemStatus> {
    ids.iter().map(|id| state.items.iter().find(|i| i.item_id == *id).unwrap().status).collect()
}

// FOR-FR-UBZD, FOR-FR-URID, FOR-FR-MPXG, FOR-FR-FVUV: a Go on a feature approves
// it and its tasks, sets the level of the feature, and then the ready issue
// starts on its own. The waiting one does not.
#[test]
fn a_go_on_a_feature_lets_it_run() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    link(&h, &fx, &["t1", "t2"]);
    let before = state(&h, &fx);
    let shown = seen_now(&h, &fx, &feature("f1"));
    assert_eq!(state(&h, &fx), before, "a preview writes nothing");
    assert_eq!(ids(&shown.seen, |s| &s.id), ["f1", "t1", "t2"]);
    assert_eq!(shown.approves, ["f1", "t1", "t2"]);
    assert_eq!(shown.starts_now, ["t1"]);
    assert_eq!(shown.waits.len(), 1);
    let on = &shown.waits[0].on[0];
    assert_eq!(
        (shown.waits[0].id.as_str(), on.kind, on.label.as_str()),
        ("t2", WaitKind::Item, "T1")
    );
    assert!(shown.creates.is_empty() && shown.left_out.is_empty());
    assert_eq!(shown.level_before, before.autonomy.project);

    let mut request = go_of(&feature("f1"), &shown);
    request.merge_rule = Some(MergeRule::WhenGreen);
    let answer = go(&h, &fx, request).unwrap();
    assert!(answer.complete, "{:?}", answer.error);
    assert_eq!(statuses(&answer.state, &["t1", "t2"]), [ItemStatus::Ready, ItemStatus::Waiting]);
    assert_eq!(answer.state.autonomy.items.len(), 1);
    assert_eq!(answer.state.autonomy.items[0].item_id, "f1");
    assert_eq!(answer.state.autonomy.items[0].level, AutonomyLevel::NextGate);
    assert_eq!(answer.state.autonomy.project, before.autonomy.project);
    assert_eq!(answer.state.merge_rule.features[0].rule, MergeRule::WhenGreen);
    assert!(answer.state.gos.is_empty());
    assert_eq!(start_due(&h.handle(), &BUFFER, &fx).unwrap(), ["t1"]);
}

// FOR-FR-RQEB, FOR-FR-GCCA: a Go on a feature starts its item again after a
// discard, also where no slot was free at first. An approval alone
// does not.
#[test]
fn a_go_starts_a_discarded_item_again() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    link(&h, &fx, &["t1", "t2"]);
    let scope = feature("f1");
    let start = || start_due(&h.handle(), &BUFFER, &fx).unwrap();
    assert!(go(&h, &fx, go_of(&scope, &seen_now(&h, &fx, &scope))).unwrap().complete);
    assert_eq!(start(), ["t1"]);
    fx.set_run("run-1", GraduationRunState::Discarded);
    h.write("openspec/changes/c-t1/proposal.md", "Another text.\n");
    let changed = state(&h, &fx);
    assert_eq!(statuses(&changed, &["t1"]), [ItemStatus::NotApproved]);
    approve_impl(&h.handle(), &BUFFER, &fx, "t1", &changed.plan_revision).unwrap();
    assert!(start().is_empty(), "an approval starts nothing after a discard");

    let shown = seen_now(&h, &fx, &scope);
    assert_eq!(shown.starts_now, ["t1"]);
    *fx.slots.lock().unwrap() = Some(0);
    assert!(go(&h, &fx, go_of(&scope, &shown)).unwrap().complete);
    assert!(start().is_empty());
    *fx.slots.lock().unwrap() = None;
    assert_eq!(start(), ["t1"]);
}

// FOR-FR-URID, FOR-FR-RUMU, FMR-FR-FJRP: what a Go leaves out, with the reason,
// for each scope. A wider scope takes no merge rule.
#[test]
fn a_go_names_what_it_leaves_out() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let left = |scope: &GoScope| -> Vec<(String, LeftOutReason)> {
        seen_now(&h, &fx, scope).left_out.into_iter().map(|l| (l.id, l.reason)).collect()
    };
    let milestone = GoScope::Milestone { item_id: "m1".into() };
    let release = GoScope::Release { name: "1.0".into() };
    let items = GoScope::Items { item_ids: vec!["t1".into(), "d1".into()] };
    use LeftOutReason::{NoTaskText, Shelved};
    assert_eq!(left(&milestone), [("t1".to_string(), NoTaskText), ("t2".to_string(), NoTaskText)]);
    link(&h, &fx, &["t1", "t2"]);
    assert_eq!(left(&items), [("d1".to_string(), NoTaskText)]);
    // The feature that holds a chosen task is approved with it.
    assert_eq!(seen_now(&h, &fx, &items).approves, ["f1", "t1"]);
    assert_eq!(left(&release), []);
    let shelf = ShelfTarget::Item { item_id: "f1".into() };
    set_shelf_impl(&h.handle(), &BUFFER, &fx, shelf, Some(ShelfNote::default())).unwrap();
    let shown = seen_now(&h, &fx, &release);
    assert!(shown.seen.is_empty() && shown.approves.is_empty());
    assert_eq!(left(&release), [("f1".to_string(), Shelved)]);

    let mut request = go_of(&milestone, &shown);
    request.merge_rule = Some(MergeRule::Ask);
    assert_eq!(go(&h, &fx, request).unwrap_err().code, "not_a_feature");
    let unknown = preview_impl(&h.handle(), &BUFFER, &fx, &feature("t1"), &[]).unwrap_err();
    assert_eq!(unknown.code, "unknown_item");
}

// FOR-FR-LPUN, FOR-FR-UTFO: a Go on something that changed since the author read
// it is refused before the first write, and names it.
#[test]
fn a_changed_scope_is_refused_and_writes_nothing() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    link(&h, &fx, &["t1", "t2"]);
    let shown = seen_now(&h, &fx, &feature("f1"));
    h.write("openspec/changes/c-t2/proposal.md", "Another text.\n");
    let before = state(&h, &fx);
    let refused = go(&h, &fx, go_of(&feature("f1"), &shown)).unwrap_err();
    assert_eq!((refused.code.as_str(), refused.key.as_deref()), ("scope_changed", Some("t2")));
    let mut stale = go_of(&feature("f1"), &seen_now(&h, &fx, &feature("f1")));
    stale.plan_revision = "old".into();
    assert_eq!(go(&h, &fx, stale).unwrap_err().code, "stale_plan");
    assert_eq!(state(&h, &fx), before);
}

// FOR-FR-IKPU: what the author cleared, and what enters the scope later, is not
// approved, so it does not start.
#[test]
fn a_go_approves_only_what_the_author_saw() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    link(&h, &fx, &["t1"]);
    let shown = seen_now(&h, &fx, &feature("f1"));
    assert_eq!(ids(&shown.seen, |s| &s.id), ["f1", "t1"]);
    assert!(go(&h, &fx, go_of(&feature("f1"), &shown)).unwrap().complete);
    link(&h, &fx, &["t2"]);
    let now = state(&h, &fx);
    let late = now.items.iter().find(|i| i.item_id == "t2").unwrap();
    assert_eq!((late.approval, late.status), (ApprovalState::Proposed, ItemStatus::NotApproved));
    assert_eq!(late.level, AutonomyLevel::NextGate);
}

// FOR-FR-RJSG, FOR-FR-RGWB: a Go stores the holds before the approvals, and it
// does not end a pause.
#[test]
fn a_go_keeps_the_holds_and_the_pause() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    link(&h, &fx, &["t1", "t2", "d1"]);
    pause_impl(&h.handle(), &BUFFER, &fx, PauseReason::Author).unwrap();
    let scope = GoScope::Items { item_ids: vec!["t1".into(), "d1".into()] };
    let mut request = go_of(&scope, &seen_now(&h, &fx, &scope));
    request.hold = vec![Hold { item_id: "d1".into(), until: vec!["t1".into()], ..Hold::default() }];
    let answer = go(&h, &fx, request).unwrap();
    assert!(answer.complete);
    assert_eq!(statuses(&answer.state, &["t1", "d1"]), [ItemStatus::Ready, ItemStatus::Held]);
    assert!(answer.state.paused.is_some());
    assert!(start_due(&h.handle(), &BUFFER, &fx).unwrap().is_empty());
}

// FOR-FR-URID, FOR-FR-MPXG, FOR-FR-LPUN: tasks that are not in the plan get their
// tasks, in the order that the author set. The preview says what starts with
// that order.
#[test]
fn a_go_creates_the_tasks_in_their_order() {
    let h = github();
    let fx = FakeEffects::default();
    let a = change(&h, &fx, "issue-2", "First", "What the first does.");
    let b = change(&h, &fx, "issue-2", "Second", "What the second does.");
    let scope = feature("issue-2");
    let plain = seen_now(&h, &fx, &scope);
    assert_eq!(ids(&plain.creates, |c| &c.id), [a.clone(), b.clone()]);
    assert_eq!(plain.starts_now, [a.clone(), b.clone()]);
    let order = vec![waits(&b, &[&a])];
    let shown = preview_impl(&h.handle(), &BUFFER, &fx, &scope, &order).unwrap();
    assert_eq!(shown.starts_now, std::slice::from_ref(&a));
    assert_eq!(shown.waits[0].on[0].id.as_deref(), Some(a.as_str()));
    assert_eq!(shown.waits[0].on[0].label, "First");
    let left: BTreeSet<_> = shown.left_out.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(left, BTreeSet::from(["issue-3"]), "a task that is not in the plan");
    assert!(h.fake.writes().is_empty(), "a preview writes nothing");

    // FOR-FR-WKUE: the author clears the first one, and the second one waits for it.
    let mut orphan = go_of(&scope, &shown);
    orphan.order = order.clone();
    orphan.seen.retain(|s| s.id != a);
    let refused = go(&h, &fx, orphan).unwrap_err();
    assert_eq!((refused.code.as_str(), refused.key), ("waits_for_left_out", Some(b.clone())));
    let mut headless = go_of(&scope, &shown);
    headless.seen.retain(|s| s.id != "issue-2");
    assert_eq!(go(&h, &fx, headless).unwrap_err().code, "waits_for_left_out");
    assert!(h.fake.writes().is_empty());

    let mut request = go_of(&scope, &shown);
    request.order = order;
    let answer = go(&h, &fx, request).unwrap();
    assert!(answer.complete, "{:?}", answer.error);
    assert!(answer.state.unpublished.is_empty());
    let plan_item = |task: &str| {
        let wanted = Some(TaskText::Task { task_id: task.to_string() });
        answer.state.items.iter().find(|i| i.task_text == wanted).unwrap().clone()
    };
    assert_eq!(
        (plan_item(&a).status, plan_item(&b).status),
        (ItemStatus::Ready, ItemStatus::Waiting)
    );
    assert_eq!(plan_item(&b).waits_on, [plan_item(&a).item_id]);
}

// FOR-FR-IKPU: a cleared task gets no task, and the others do.
#[test]
fn a_cleared_task_stays_as_it_was() {
    let h = github();
    let fx = FakeEffects::default();
    let a = change(&h, &fx, "issue-2", "First", "What the first does.");
    let b = change(&h, &fx, "issue-2", "Second", "What the second does.");
    let scope = feature("issue-2");
    let mut request = go_of(&scope, &seen_now(&h, &fx, &scope));
    request.seen.retain(|s| s.id != b);
    let answer = go(&h, &fx, request).unwrap();
    assert!(answer.complete);
    assert_eq!(ids(&answer.state.unpublished, |u| &u.task_id), [b]);
    assert!(answer.state.items.iter().any(|i| {
        i.task_text == Some(TaskText::Task { task_id: a.clone() })
            && i.approval == ApprovalState::Approved
    }));
}

// FOR-FR-TNRU, FOR-FR-FVUV: a Go that stops in the middle keeps its place,
// approves nothing before the tasks exist, and continues with no second task.
#[test]
fn the_same_go_continues_after_a_failure() {
    let h = github();
    let fx = FakeEffects::default();
    change(&h, &fx, "issue-2", "First", "What the first does.");
    change(&h, &fx, "issue-2", "Second", "What the second does.");
    let scope = feature("issue-2");
    let request = go_of(&scope, &seen_now(&h, &fx, &scope));
    {
        let mut fake = h.fake.lock();
        fake.writes_before_failure = Some(fake.writes + 3);
    }
    let stopped = go(&h, &fx, request.clone()).unwrap();
    assert!(!stopped.complete);
    assert_eq!(stopped.step, Some(GoStep::Tasks));
    assert!(stopped.error.is_some());
    assert_eq!(stopped.state.gos.len(), 1);
    assert!(stopped.state.items.iter().all(|i| i.approval == ApprovalState::Proposed));
    assert!(stopped.state.autonomy.items.is_empty(), "the level is last");
    // FOR-FR-KXZU: the state holds no text of the author.
    let text = serde_json::to_string(&load(&home(&h.handle()).unwrap()).unwrap().gos).unwrap();
    assert!(!text.contains("What the"), "{text}");

    h.fake.lock().writes_before_failure = None;
    let done = go(&h, &fx, request).unwrap();
    assert!(done.complete, "{:?}", done.error);
    assert!(done.state.gos.is_empty());
    let created = h.fake.lock().issues.iter().filter(|i| i.title == "First").count();
    let second = h.fake.lock().issues.iter().filter(|i| i.title == "Second").count();
    assert_eq!((created, second), (1, 1));
}

// FOR-FR-LPUN, FOR-FR-TNRU: a text that changes between the two halves of a Go
// is not approved.
#[test]
fn a_change_in_the_middle_of_a_go_stops_the_approval() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    link(&h, &fx, &["t1", "t2"]);
    let request = go_of(&feature("f1"), &seen_now(&h, &fx, &feature("f1")));
    // The first half of the same Go, as the state keeps it after a failure.
    let record = super::model::GoRecord {
        scope: request.scope.clone(),
        seen: request.seen.clone(),
        made: Vec::new(),
        step: GoStep::Approvals,
        error: Some("github_unreachable".into()),
    };
    let home = home(&h.handle()).unwrap();
    super::super::store::update(&home, |s| {
        s.gos.push(record);
        Ok(())
    })
    .unwrap();
    h.write("openspec/changes/c-t2/proposal.md", "Another text.\n");
    let answer = go(&h, &fx, request).unwrap();
    assert!(!answer.complete);
    let error = answer.error.unwrap();
    assert_eq!((error.code.as_str(), error.id.as_deref()), ("scope_changed", Some("t2")));
    let t2 = answer.state.items.iter().find(|i| i.item_id == "t2").unwrap();
    assert_eq!(t2.approval, ApprovalState::Proposed);
    assert!(answer.state.autonomy.items.is_empty());
    // A new Go with what the author reads now replaces it.
    let again = go_of(&feature("f1"), &seen_now(&h, &fx, &feature("f1")));
    assert!(go(&h, &fx, again).unwrap().complete);
}

// FOR-FR-YVJQ: the shelf keeps the approval, and takes only what exists and what
// is within its limits.
#[test]
fn the_shelf_holds_an_item_and_keeps_its_approval() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    link(&h, &fx, &["t1"]);
    for id in ["f1", "t1"] {
        let revision = state(&h, &fx).plan_revision;
        approve_impl(&app, &BUFFER, &fx, id, &revision).unwrap();
    }
    let item = |id: &str| ShelfTarget::Item { item_id: id.into() };
    let set = |target: ShelfTarget, entry: Option<ShelfNote>| {
        set_shelf_impl(&app, &BUFFER, &fx, target, entry)
    };
    let note = |note: &str, until: &str| {
        Some(ShelfNote { note: Some(note.into()), until: Some(until.into()) })
    };
    let on = set(item("m1"), note(" After the audit ", "2027-02-01")).unwrap();
    assert_eq!(statuses(&on, &["f1", "t1"]), [ItemStatus::Shelved, ItemStatus::Shelved]);
    assert_eq!(on.shelf[0].note.as_deref(), Some("After the audit"));
    assert_eq!(on.shelf[0].until.as_deref(), Some("2027-02-01"));
    let long = "x".repeat(201);
    let hld = ShelfTarget::HldFeature { feature_id: "A-9".into() };
    for (target, entry, code) in [
        (item("m1"), note(&long, ""), "note_too_long"),
        (item("m1"), note("", "2027-02-30"), "date_invalid"),
        (item("AH-1"), note("", ""), "unknown_item"),
        (hld, note("", ""), "unknown_item"),
    ] {
        assert_eq!(set(target, entry).unwrap_err().code, code);
    }
    assert_eq!(state(&h, &fx).shelf, on.shelf, "a refusal writes nothing");
    let off = set(item("m1"), None).unwrap();
    assert!(off.shelf.is_empty());
    assert_eq!(statuses(&off, &["t1"]), [ItemStatus::Ready]);
}

// DIB-FR-UJNE, FOR-FR-UBZD, FOR-FR-FVUV: a Go on an ad-hoc item approves its
// changed text and starts it, because no level holds for it. While the Factory
// is paused it stays ready.
#[test]
fn a_go_on_an_adhoc_item_starts_it() {
    use super::super::ops_adhoc::add_adhoc_impl;
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let task = crate::tasks::create_task_impl(&h.root(), Some("Work"), None).unwrap();
    let item = add_adhoc_impl(&app, &BUFFER, &fx, &task.task.id, "Fix", None).unwrap().item_id;
    crate::tasks::save_task_file_impl(&h.root(), &task.task.id, &task.file, "New").unwrap();
    let scope = GoScope::Items { item_ids: vec![item.clone()] };
    let shown = seen_now(&h, &fx, &scope);
    assert_eq!((&shown.approves, &shown.starts_now), (&vec![item.clone()], &vec![item.clone()]));
    pause_impl(&app, &BUFFER, &fx, PauseReason::Author).unwrap();
    let paused = go(&h, &fx, go_of(&scope, &shown)).unwrap();
    assert!(paused.complete, "{:?}", paused.error);
    assert_eq!(statuses(&paused.state, &[&item]), [ItemStatus::Ready]);
    assert!(paused.state.autonomy.items.is_empty(), "it has no place in the plan");
    super::super::ops_control::resume_impl(&app, &BUFFER, &fx).unwrap();
    let again = go(&h, &fx, go_of(&scope, &seen_now(&h, &fx, &scope))).unwrap();
    assert_eq!(statuses(&again.state, &[&item]), [ItemStatus::Running]);
}

// FOR-FR-FVUV: the level goes to the milestone, to each milestone and each own
// defect of a release, and to each item of a list. Then the ready work starts.
#[test]
fn each_scope_sets_the_level_that_lets_it_run() {
    let release = GoScope::Release { name: "1.0".into() };
    let items = GoScope::Items { item_ids: vec!["t1".into(), "d1".into()] };
    for (scope, levels, starts) in [
        (GoScope::Milestone { item_id: "m1".into() }, vec!["m1"], vec!["t1"]),
        (release, vec!["d1", "m1"], vec!["d1", "t1"]),
        (items, vec!["d1", "t1"], vec!["d1", "t1"]),
    ] {
        let h = flow_harness();
        let fx = FakeEffects::default();
        let mut body = super::super::tests_fake::plan_body();
        body["items"][4]["release"] = "1.0".into();
        h.write(super::super::tests_fake::FLOW, &body.to_string());
        link(&h, &fx, &["t1", "t2", "d1"]);
        let answer = go(&h, &fx, go_of(&scope, &seen_now(&h, &fx, &scope))).unwrap();
        assert!(answer.complete, "{scope:?}: {:?}", answer.error);
        let mut set = ids(&answer.state.autonomy.items, |i| &i.item_id);
        set.sort();
        assert_eq!(set, levels, "{scope:?}");
        let mut started = start_due(&h.handle(), &BUFFER, &fx).unwrap();
        started.sort();
        assert_eq!(started, starts, "{scope:?}");
    }
}

// FOR-FR-TNRU: while a Go runs, another one is refused and writes nothing. A Go
// that panicked holds nothing.
#[test]
fn one_go_runs_at_a_time() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    link(&h, &fx, &["t1"]);
    let request = go_of(&feature("f1"), &seen_now(&h, &fx, &feature("f1")));
    let before = state(&h, &fx);
    let lock = super::super::store::go_lock_for(&home(&h.handle()).unwrap().project_key);
    {
        let _running = lock.lock().unwrap();
        assert_eq!(go(&h, &fx, request.clone()).unwrap_err().code, "go_in_progress");
        assert_eq!(state(&h, &fx), before);
    }
    let held = lock.clone();
    let panicked = std::thread::spawn(move || {
        let _held = held.lock().unwrap();
        panic!("a Go that panics");
    });
    assert!(panicked.join().is_err());
    assert!(go(&h, &fx, request).unwrap().complete);
}

// FOR-FR-URID, FOR-FR-FVUV: a feature with a level of its own keeps it under a Go
// on its milestone, so the preview does not say that its work starts.
#[test]
fn a_nearer_level_is_not_said_to_start() {
    use super::super::ops_control::set_autonomy_impl;
    let h = flow_harness();
    let fx = FakeEffects::default();
    link(&h, &fx, &["t1", "t2"]);
    let own = crate::factory::orchestrator::model::AutonomyScope::Item { item_id: "f1".into() };
    set_autonomy_impl(&h.handle(), &BUFFER, &fx, own, Some(AutonomyLevel::Step)).unwrap();
    let milestone = GoScope::Milestone { item_id: "m1".into() };
    let shown = seen_now(&h, &fx, &milestone);
    assert!(shown.starts_now.is_empty());
    let waits = |at: usize| {
        let wait = &shown.waits[at];
        (wait.id.as_str(), wait.on.iter().map(|w| w.kind).collect::<Vec<_>>())
    };
    assert_eq!(waits(0), ("t1", vec![WaitKind::Author]));
    assert_eq!(waits(1), ("t2", vec![WaitKind::Item, WaitKind::Author]));
    assert_eq!(seen_now(&h, &fx, &feature("f1")).starts_now, ["t1"]);
    assert!(go(&h, &fx, go_of(&milestone, &shown)).unwrap().complete);
    assert!(start_due(&h.handle(), &BUFFER, &fx).unwrap().is_empty());
    // FOR-FR-RQEB: nor after a discard.
    start_factory_runs_impl(&h.handle(), &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    fx.set_run("run-1", GraduationRunState::Discarded);
    assert!(go(&h, &fx, go_of(&milestone, &seen_now(&h, &fx, &milestone))).unwrap().complete);
    assert!(start_due(&h.handle(), &BUFFER, &fx).unwrap().is_empty());
}

// FOR-FR-RQTB, FOR-FR-WKUE, FOR-FR-URID: two features of a milestone wait for
// each other's work. Each task waits for its own blocker, whatever feature comes
// first. A Go on one of them alone is refused, and its preview says why. A cycle
// is refused before the first write.
#[test]
fn a_go_keeps_the_order_between_two_features() {
    let h = two_features();
    let fx = FakeEffects::default();
    let a1 = change(&h, &fx, "f1", "A1", "Text.");
    let a2 = change(&h, &fx, "f1", "A2", "Text.");
    let b1 = change(&h, &fx, "f2", "B1", "Text.");
    let b2 = change(&h, &fx, "f2", "B2", "Text.");
    let order = |id: &str, after: &str| {
        set_task_order(&h.handle(), &BUFFER, &fx, id, vec![after.to_string()]).unwrap();
    };
    order(&a1, &b1);
    order(&b2, &a1);
    order(&a2, &b2);
    let file = || h.root().read_text(h.root().path().join(super::super::tests_fake::FLOW)).unwrap();
    let before = file();

    let alone = seen_now(&h, &fx, &feature("f2"));
    assert_eq!(alone.starts_now, std::slice::from_ref(&b1));
    let wait = &alone.waits.iter().find(|w| w.id == b2).unwrap().on[0];
    assert_eq!((wait.id.as_deref(), wait.label.as_str()), (Some(a1.as_str()), "A1"));
    let refused = go(&h, &fx, go_of(&feature("f2"), &alone)).unwrap_err();
    assert_eq!((refused.code.as_str(), refused.key), ("waits_for_left_out", Some(b2.clone())));

    let both = GoScope::Milestone { item_id: "m1".into() };
    order(&b1, &a2);
    let cycle = go(&h, &fx, go_of(&both, &seen_now(&h, &fx, &both))).unwrap_err();
    assert_eq!(cycle.code, "order_cycle");
    assert_eq!(file(), before);
    set_task_order(&h.handle(), &BUFFER, &fx, &b1, Vec::new()).unwrap();

    let answer = go(&h, &fx, go_of(&both, &seen_now(&h, &fx, &both))).unwrap();
    assert!(answer.complete, "{:?}", answer.error);
    let plan_item = |task: &str| {
        let wanted = Some(TaskText::Task { task_id: task.to_string() });
        answer.state.items.iter().find(|i| i.task_text == wanted).unwrap().item_id.clone()
    };
    for (id, blocker) in [(&a1, &b1), (&b2, &a1), (&a2, &b2)] {
        assert_eq!(blockers(&h, &plan_item(id)), [plan_item(blocker)]);
    }
    assert!(blockers(&h, &plan_item(&b1)).is_empty());
}
