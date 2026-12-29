//! The tests of `reject_inbox_item` (`DIB-decision-inbox.md` DIB-FR-YYFM to
//! DIB-FR-LQZG), on an open project with real proposals and tasks.

use tauri::Manager as _;

use super::accept::Chosen;
use super::model::{InboxItem, Recommendation, RecommendedAnswer};
use super::ops::list_impl;
use super::tests_accept::{codes, propose_hld_change};
use super::tests_adapters::started_t1;
use super::tests_run_entries::follow_up;
use crate::conversation::decisions::{read, DecisionEntry};
use crate::conversation::{DecisionKind as Kind, DecisionOutcome, Place};
use crate::delivery::github::tests::fake::{Harness, Mock};
use crate::factory::brief::ops::record_focus_proposal;
use crate::factory::decided::Author;
use crate::factory::orchestrator::go::model::GoScope;
use crate::factory::orchestrator::go::tests_package::{change, feature, propose_rows, row};
use crate::factory::orchestrator::model::{ApprovalState, ItemStatus, QueueStep};
use crate::factory::orchestrator::ops_adhoc::add_adhoc_impl;
use crate::factory::orchestrator::ops_control::{get_state_impl, record_queue_proposal};
use crate::factory::orchestrator::ops_publish::record_unpublished_task;
use crate::factory::orchestrator::store::{home, update, StateFile};
use crate::factory::orchestrator::tests_fake::FakeEffects;
use crate::factory::FactoryError;
use crate::graduation::{
    store_base, store_fs, write_queue_index, FollowUpState, GraduationRun, GraduationRunState,
    QueueIndex, QueueIndexEntry,
};
use crate::logging::BUFFER;
use crate::map_plan::{CreateMilestoneFields, DropTaskFields, NewTaskFields, RowFields, TaskItem};
use crate::project_settings::factory_settings::{Focus, ShelfTarget};
use crate::tasks::TaskStatus;

struct World {
    h: Harness,
    fx: FakeEffects,
}

impl World {
    fn new() -> Self {
        let (h, fx) = started_t1();
        h.handle().manage(crate::global_settings::GlobalSettingsStore::in_memory());
        World { h, fx }
    }

    fn list(&self) -> Vec<InboxItem> {
        list_impl(&self.h.handle(), &BUFFER, &self.fx).unwrap()
    }

    fn item(&self, id: &str) -> Option<InboxItem> {
        self.list().into_iter().find(|i| i.id == id)
    }

    fn as_author<T>(&self, why: &str, act: impl FnOnce(Author<'_, Mock>) -> T) -> T {
        let place = Place { reason: Some(why.into()), ..Place::default() };
        let app = self.h.handle();
        act(Author { app: &app, buffer: &BUFFER, effects: &self.fx, place })
    }

    fn reject_with(&self, id: &str, basis: &str, why: &str) -> Result<(), FactoryError> {
        self.as_author(why, |author| author.reject_inbox(id, basis))
    }

    fn status(&self, task_id: &str) -> TaskStatus {
        crate::tasks::task_record(&self.h.root(), task_id).unwrap().status
    }

    /// Reject the item as the list shows it now.
    fn reject(&self, id: &str, why: &str) -> Result<(), FactoryError> {
        let item = self.item(id).unwrap_or_else(|| panic!("no {id}: {:?}", self.list()));
        self.reject_with(id, &item.reject.unwrap().basis, why)
    }

    fn entries(&self) -> Vec<DecisionEntry> {
        read(&self.h.machine_store())
    }

    /// A task of the feature `f1` that is not in the plan.
    fn unpublished(&self, name: &str) -> String {
        let task = crate::tasks::create_task_impl(&self.h.root(), Some(name), None).unwrap().task;
        let app = self.h.handle();
        record_unpublished_task(&app, &BUFFER, &self.fx, "f1", &task.id).unwrap();
        task.id
    }
}

// DIB-FR-AHJO, DIB-FR-YYFM, DIB-FR-LQZG, CTL-FR-YLZL: a rejection of work of the plan
// archives the tasks that are not in the plan, puts the others on the shelf with the
// reason, and leaves the feature and its running task. It is one entry with the reason.
// What the author did not see is refused, and so is a second rejection.
#[test]
fn a_rejection_of_work_of_the_plan_loses_nothing() {
    let w = World::new();
    let task = w.unpublished("Not wanted");
    let app = w.h.handle();
    w.h.write("openspec/changes/c-t2/proposal.md", "## Why\nA reason.\n");
    let text = crate::factory::hld::TaskText::Openspec { change: "c-t2".into() };
    crate::factory::orchestrator::ops_items::link_task_text_impl(&app, &BUFFER, &w.fx, "t2", text)
        .unwrap();
    let seen = w.item("go:f1").unwrap().reject.unwrap();
    assert_eq!((seen.archives, seen.shelves), (1, 1));

    let later = w.unpublished("Came later");
    let refused = w.reject_with("go:f1", &seen.basis, "No.").unwrap_err();
    assert_eq!(refused.code, "item_changed");
    assert_eq!((w.status(&task), w.entries().len()), (TaskStatus::Active, 0));

    w.reject("go:f1", "  It is done already.  ").unwrap();
    assert_eq!((w.status(&task), w.status(&later)), (TaskStatus::Archived, TaskStatus::Archived));
    let shelf = crate::factory::settings::read_record(&w.h.root()).unwrap().shelf;
    let on_it: Vec<_> = shelf.iter().map(|e| (&e.target, e.note.as_deref())).collect();
    let t2 = ShelfTarget::Item { item_id: "t2".into() };
    assert_eq!(on_it, [(&t2, Some("It is done already."))]);
    let [entry] = &w.entries()[..] else { panic!("one act is one entry") };
    assert_eq!((entry.kind, entry.outcome), (Kind::Go, DecisionOutcome::Refused));
    assert_eq!(entry.reason.as_deref(), Some("It is done already."));
    assert_eq!(entry.inbox_id.as_deref(), Some("go:f1"));
    assert!(entry.words.ends_with(": 2 tasks archived, 1 item put on the shelf"));
    assert!(w.item("go:f1").is_none());
    assert_eq!(w.reject_with("go:f1", "any", "No.").unwrap_err().code, "item_gone");
    let state = get_state_impl(&app, &BUFFER, &w.fx).unwrap();
    let item = |id: &str| state.items.iter().find(|i| i.item_id == id).unwrap();
    assert_eq!(item("f1").approval, ApprovalState::Approved);
    assert_eq!(item("t1").status, ItemStatus::Running);
}

// DIB-FR-AHJO, DIB-FR-HNCP: the rejection of an ad-hoc item archives its task, and the
// item leaves the list.
#[test]
fn a_rejected_ad_hoc_item_goes_with_its_task() {
    let w = World::new();
    let app = w.h.handle();
    let task = crate::tasks::create_task_impl(&w.h.root(), Some("Logo"), None).unwrap().task.id;
    let item = add_adhoc_impl(&app, &BUFFER, &w.fx, &task, "Logo", None).unwrap();
    let id = format!("go:{}", item.item_id);
    w.reject(&id, "").unwrap();
    assert_eq!(w.status(&task), TaskStatus::Archived);
    assert!(w.item(&id).is_none());
    assert!(crate::factory::settings::read_record(&w.h.root()).unwrap().shelf.is_empty());
}

// DIB-FR-VDFX: a rejection that stops in the middle keeps what is done and writes the
// entry of that part. The item then names what is left, and the same act ends it.
#[test]
fn a_rejection_that_stops_goes_on_from_there() {
    let w = World::new();
    let app = w.h.handle();
    let (free, held) = (w.unpublished("Free"), w.unpublished("Held"));
    // A run that works holds the task.
    let hold = |state: GraduationRunState| {
        let mut run = GraduationRun::new_for_test("run-9", &held, "2026-01-01T00:00:00Z");
        run.state = state;
        crate::graduation::save_run(&app, &mut run).unwrap();
        let entry = QueueIndexEntry {
            run_id: run.id,
            task_id: run.input.task_id,
            state,
            ..Default::default()
        };
        let project_key = home(&app).unwrap().project_key;
        let order = QueueIndex { project_key, runs: vec![entry] };
        let (fs, base) = (store_fs(&app).unwrap(), store_base(&app).unwrap());
        write_queue_index(&fs, &base, &order).unwrap();
    };
    hold(GraduationRunState::Working);
    let refused = w.reject("go:f1", "Not now.").unwrap_err();
    assert_eq!(refused.code, crate::graduation::ERR_TASK_LOCKED);
    assert_eq!((w.status(&free), w.status(&held)), (TaskStatus::Archived, TaskStatus::Active));
    let said = || w.entries().into_iter().map(|e| (e.words, e.reason)).collect::<Vec<_>>();
    let entry = ("You rejected work of Secret feature: 1 task archived", Some("Not now."));
    let entry = (entry.0.to_string(), entry.1.map(str::to_string));
    assert_eq!(said(), std::slice::from_ref(&entry));
    assert_eq!(w.item("go:f1").unwrap().reject.unwrap().archives, 1);

    // An act that does nothing writes no entry.
    w.reject("go:f1", "Not now.").unwrap_err();
    assert_eq!(said().len(), 1);
    hold(GraduationRunState::Discarded);
    w.reject("go:f1", "Not now.").unwrap();
    assert_eq!(w.status(&held), TaskStatus::Archived);
    assert_eq!(said(), [entry.clone(), entry]);
}

// DIB-FR-TIMG, DIB-FR-XORQ, DIB-FR-LQZG: the rejection of each proposal of an agent goes
// through its owner, takes the item away, and writes one entry with the reason. A run
// question has no rejection.
#[test]
fn a_rejection_takes_the_proposal_of_an_agent_away() {
    let w = World::new();
    let app = w.h.handle();
    let hunk = propose_hld_change(&w.h);
    let revision = get_state_impl(&app, &BUFFER, &w.fx).unwrap().plan_revision;
    let step = vec![QueueStep::AddEdge { from: "d1".into(), to: "t2".into() }];
    let queue = record_queue_proposal(&app, &BUFFER, step, "a1", "c1", &revision).unwrap();
    let focus = Focus { text: "Ship it".into(), item_ids: Vec::new() };
    let focus = record_focus_proposal(&app, &BUFFER, focus, "a1", "c1").unwrap();
    let mut run = GraduationRun::new_for_test("run-1", "d1", "2026-01-01T00:00:00Z");
    run.state = GraduationRunState::Failed;
    w.fx.set_run("run-1", GraduationRunState::Failed);
    run.follow_ups = vec![follow_up("f1", FollowUpState::Proposed, "2026-02-01T00:00:00Z")];
    crate::graduation::save_run(&app, &mut run).unwrap();

    for (id, kind) in [
        (format!("hld_hunk:{hunk}"), Kind::Edits),
        (format!("queue_proposal:{queue}"), Kind::Queue),
        (format!("focus_proposal:{focus}"), Kind::Focus),
        ("follow_up:run-1:f1".to_string(), Kind::FollowUp),
    ] {
        let before = w.entries().len();
        w.reject(&id, "We do not need it.").unwrap();
        assert!(w.item(&id).is_none(), "{id}");
        let entries = w.entries();
        assert_eq!(entries.len(), before + 1, "{id}");
        let entry = entries.last().unwrap();
        assert_eq!((entry.kind, entry.outcome), (kind, DecisionOutcome::Refused), "{id}");
        assert_eq!(entry.reason.as_deref(), Some("We do not need it."), "{id}");
        assert_eq!(entry.inbox_id.as_deref(), Some(id.as_str()), "{id}");
    }
    assert!(!w.h.read("docs/HLD.md").contains("a passkey"));
    let failed = w.item("failed_run:run-1").expect("a failed run");
    assert!(failed.reject.is_none());
    assert_eq!(w.reject_with(&failed.id, "any", "No.").unwrap_err().code, "item_gone");
}

/// A new task that belongs to the task `t1` of the plan.
fn task_of_t1(key: &str, name: &str) -> crate::map_plan::MapPlanRow {
    let item = TaskItem { id: "t1".into(), name: "Login".into(), kind: Some("task".into()) };
    let fields = NewTaskFields {
        name: name.into(),
        body: "What it does.\n".into(),
        item: Some(item),
        ..Default::default()
    };
    row(key, RowFields::NewTask(fields))
}

// DIB-FR-TIMG, DIB-FR-NPYY, MPR-FR-TZNY, CTL-FR-YXNG: the rows of a plan proposal go with
// one entry, and a package leaves the other rows alone. The proposal is recommended for
// dismissal when its plan item is done, and that dismissal is an entry too.
#[test]
fn the_rows_of_a_plan_proposal_go_together() {
    let w = World::new();
    let RowFields::CreateIssue(mut alerts) = feature("Alerts") else { unreachable!() };
    alerts.milestone_row = Some("m".into());
    let milestone =
        CreateMilestoneFields { title: "M2".into(), description: None, due: None, release: None };
    let task = w.unpublished("Sign in again");
    let item = TaskItem { id: "f1".into(), name: "Login".into(), kind: Some("feature".into()) };
    let drop = DropTaskFields { task_id: task.clone(), name: "Sign in again".into(), item };
    let rows = vec![
        // Only the package needs the new milestone, so it goes with the package.
        row("m", RowFields::CreateMilestone(milestone)),
        row("f", RowFields::CreateIssue(alerts)),
        change("a", "First", &[]),
        change("b", "Second", &[]),
        task_of_t1("x", "Sign out"),
        row("y", RowFields::DropTask(drop)),
    ];
    let GoScope::Package { discussion_id, proposal_id, .. } = propose_rows(&w.h, rows) else {
        unreachable!()
    };
    let states = || {
        let all = crate::map_plan::proposals_in(&w.h.machine_store(), &discussion_id);
        all[0].rows.iter().map(|r| format!("{} {:?}", r.key, r.state)).collect::<Vec<_>>()
    };
    w.reject(&format!("go:package:{proposal_id}:f"), "").unwrap();
    assert_eq!(
        states(),
        ["m Rejected", "f Rejected", "a Rejected", "b Rejected", "x Waiting", "y Waiting"]
    );
    let entries = w.entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].words, "You did not take Alerts into the plan, with 3 more parts");
    assert_eq!((entries[0].kind, &entries[0].reason), (Kind::Plan, &None));

    let rest = format!("go:plan:{proposal_id}");
    let recommended = || w.item(&rest).unwrap().recommendation;
    assert!(recommended().is_none(), "the item is open");
    let merge = |state: &mut StateFile| {
        state.task_mut("t1").merged = true;
        Ok(())
    };
    update(&home(&w.h.handle()).unwrap(), merge).unwrap();
    assert!(recommended().is_none(), "the task of the other row is active");
    crate::tasks::set_task_status_impl(&w.h.root(), &task, TaskStatus::Archived).unwrap();
    let Recommendation { answer, reason, basis } = recommended().unwrap();
    assert_eq!(answer, RecommendedAnswer::Dismiss);
    assert_eq!(reason, "Login is done or dropped already.");

    // DIB-FR-MBPG: another text of a row is another thing than the author saw.
    let seen = w.item(&rest).unwrap().reject.unwrap().basis;
    let file = format!("comments/map/proposals/{proposal_id}.json");
    let store = w.h.machine_store();
    let text = store.read_text(store.path().join(&file)).unwrap();
    let changed = text.replace("What it does.", "Another thing.");
    assert_ne!(text, changed);
    store.write_text_atomic(store.path().join(&file), &changed).unwrap();
    assert_eq!(w.reject_with(&rest, &seen, "").unwrap_err().code, "item_changed");
    let choose = |basis: String| vec![Chosen { id: rest.clone(), answer, basis }];
    let accept = |basis| w.as_author("", |author| author.accept_inbox(&choose(basis)).unwrap());
    assert_eq!(codes(&accept(basis)), ["not_recommended"]);
    assert_eq!((states()[4..].join(", "), w.entries().len()), ("x Waiting, y Waiting".into(), 1));

    let now = recommended().unwrap().basis;
    assert_eq!(codes(&accept(now)), ["applied"]);
    assert_eq!(states()[4..], ["x Rejected", "y Rejected"]);
    let entries = w.entries();
    assert_eq!(entries.len(), 2);
    let last = &entries[1];
    assert_eq!((last.outcome, &last.reason), (DecisionOutcome::Refused, &None));
    assert_eq!(last.inbox_id.as_ref(), Some(&rest));
}
