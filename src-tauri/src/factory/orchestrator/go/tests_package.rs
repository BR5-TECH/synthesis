//! The tests of a Go on a package (`MPR-map-plan-proposals.md` MPR-FR-SDHR,
//! MPR-FR-GOKE): a feature that an agent proposed, with its tasks.

use std::sync::Arc;

use tauri::Manager as _;

use super::super::model::{ApprovalState, ItemStatus};
use super::super::tests_create_tasks::{github, waits};
use super::super::tests_fake::FakeEffects;
use super::model::{GoScope, GoStep, PackageEdits, PackageKind};
use super::tests::{go, go_of, seen_now, state};
use crate::comments::{DiscussionTarget, FactorySurface, Participant};
use crate::delivery::github::tests::fake::Harness;
use crate::map_plan::{
    CreateIssueFields, MapPlanRow, ModifyTaskFields, NewTaskFields, OrderRef, ParentRef,
    ProposalComment, RowEdits, RowFields, RowState, TaskItem,
};
use crate::project_settings::factory_settings::{AutonomyLevel, MergeRule};

pub(crate) fn row(key: &str, fields: RowFields) -> MapPlanRow {
    MapPlanRow {
        key: key.into(),
        fields,
        state: RowState::Waiting,
        blocked_by: None,
        error: None,
        result: None,
        progress: None,
    }
}

pub(crate) fn change(key: &str, name: &str, after: &[&str]) -> MapPlanRow {
    change_of("f", key, name, after)
}

fn change_of(feature: &str, key: &str, name: &str, after: &[&str]) -> MapPlanRow {
    row(
        key,
        RowFields::NewTask(NewTaskFields {
            name: name.into(),
            body: format!("What {name} does.\n"),
            parent_row: Some(feature.into()),
            after: after.iter().map(|k| OrderRef::Row { row: k.to_string() }).collect(),
            ..Default::default()
        }),
    )
}

pub(crate) fn feature(title: &str) -> RowFields {
    RowFields::CreateIssue(CreateIssueFields {
        title: title.into(),
        body: Some("Given an alert.".into()),
        issue_type: Some("Feature".into()),
        milestone: None,
        milestone_row: None,
        parent: None,
        labels: Vec::new(),
        release: None,
        priority: None,
        hld: None,
        ticket: None,
    })
}

/// A proposal with the defect `f` and its task, and the scope of it.
fn propose_defect(h: &Harness, parent: Option<u64>) -> GoScope {
    let RowFields::CreateIssue(mut fields) = feature("Alerts come twice") else { unreachable!() };
    fields.issue_type = Some("Bug".into());
    fields.parent = parent.map(|number| ParentRef::Issue(number.into()));
    let fix = change_of("f", "a", "Send one alert", &[]);
    propose_rows(h, vec![row("f", RowFields::CreateIssue(fields)), fix])
}

// MPR-FR-SDHR, FOR-FR-DITV, FOR-FR-GNME: one Go makes a defect with its task
// text, approves it, and starts it. The author sees one line. Another text of
// the task is another thing than the author saw. The same Go continues
// after each write that fails, and makes nothing twice. FOR-FR-RJSG: a defect
// takes no merge rule.
#[test]
fn one_go_carries_a_defect_to_the_queue() {
    let fx = FakeEffects::default();
    let mut points = std::collections::VecDeque::from([None]);
    while let Some(fails_after) = points.pop_front() {
        let h = github();
        let mut scope = propose_defect(&h, None);
        let shown = seen_now(&h, &fx, &scope);
        assert_eq!(shown.makes, Some(PackageKind::Defect));
        assert_eq!(shown.seen.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["f"]);
        assert_eq!((shown.approves.as_slice(), shown.creates.len()), (&["f".to_string()][..], 0));
        assert_eq!(shown.starts_now, ["f"]);

        let mut with_rule = go_of(&scope, &shown);
        with_rule.merge_rule = Some(MergeRule::WhenGreen);
        assert_eq!(go(&h, &fx, with_rule).unwrap_err().code, "not_a_feature");
        let text = RowEdits { prompt: Some("Another fix.".into()), ..RowEdits::default() };
        let GoScope::Package { edits, .. } = &mut scope else { unreachable!() };
        edits.push(PackageEdits { row_key: "a".into(), edits: text });
        let refused = go(&h, &fx, go_of(&scope, &shown)).unwrap_err();
        assert_eq!((refused.code.as_str(), refused.key.as_deref()), ("scope_changed", Some("f")));
        assert!(h.fake.writes().is_empty());

        let request = go_of(&scope, &seen_now(&h, &fx, &scope));
        if let Some(count) = fails_after {
            let mut fake = h.fake.lock();
            fake.writes_before_failure = Some(fake.writes + count);
            fake.failure_code = Some("github_unreachable".into());
            drop(fake);
            let stopped = go(&h, &fx, request.clone()).unwrap();
            h.fake.lock().writes_before_failure = None;
            // The last write shows the status on GitHub: it stops no Go.
            if stopped.complete {
                assert!(stopped.status_error.is_some(), "{fails_after:?}");
                continue;
            }
        }
        let done = go(&h, &fx, request).unwrap();
        assert!(done.complete, "{fails_after:?}: {:?} at {:?}", done.error, done.step);
        let made: Vec<_> = {
            let fake = h.fake.lock();
            let new = fake.issues.iter().filter(|i| i.title == "Alerts come twice");
            new.map(|i| format!("issue-{}", i.number)).collect()
        };
        assert_eq!(made.len(), 1, "{fails_after:?}");
        let item = done.state.items.iter().find(|i| i.item_id == made[0]).unwrap();
        assert_eq!(item.approval, ApprovalState::Approved, "{fails_after:?}");
        assert_eq!(item.status, ItemStatus::Ready, "{fails_after:?}");
        assert!(done.state.unpublished.is_empty());
        if fails_after.is_none() {
            // Each write of the good Go is a point where the next one stops.
            points.extend((0..h.fake.writes().len()).map(Some));
            assert!(points.len() >= 2, "it makes the issue and approves it");
        }
    }
}

// FOR-FR-DITV, FOR-FR-LPUN: a defect under a feature that is not approved starts
// only with the feature, so the author sees the feature too, and the Go approves
// both.
#[test]
fn a_defect_of_a_feature_goes_with_its_feature() {
    let (h, fx) = (github(), FakeEffects::default());
    let scope = propose_defect(&h, Some(2));
    let shown = seen_now(&h, &fx, &scope);
    let seen: Vec<&str> = shown.seen.iter().map(|s| s.id.as_str()).collect();
    assert_eq!((seen.as_slice(), &shown.approves), (&["issue-2", "f"][..], &seen_ids(&shown)));
    let done = go(&h, &fx, go_of(&scope, &shown)).unwrap();
    assert!(done.complete, "{:?} at {:?}", done.error, done.step);
    let ready = done.state.items.iter().filter(|i| i.status == ItemStatus::Ready).count();
    assert_eq!(ready, 1, "the defect");
}

// FOR-FR-GNRE, FOR-FR-FQXE, MPR-FR-SDHR, MPR-FR-XTPU: one Go takes a ticket of GitHub,
// a defect, a task, or a feature, in the plan or not, gives it its task, and starts
// the work. No second ticket is made, and the ticket shows one time. The same Go
// continues after each write that fails.
#[test]
fn one_go_carries_a_ticket_to_the_queue() {
    let fx = FakeEffects::default();
    for (kind, makes) in [
        ("Bug", PackageKind::Defect),
        ("Task", PackageKind::Task),
        ("Feature", PackageKind::Feature),
    ] {
        for in_plan in [false, true] {
            let mut points = std::collections::VecDeque::from([None]);
            while let Some(fails_after) = points.pop_front() {
                let what = format!("{kind}, in the plan {in_plan}, {fails_after:?}");
                let h = github();
                let mut ticket = crate::delivery::github::tests::fake::issue(50, Some(kind));
                ticket.title = "Export hangs".into();
                match in_plan {
                    true => h.fake.board_issue(ticket.clone(), Some("Todo")),
                    false => h.fake.lock().issues.push(ticket.clone()),
                }
                crate::delivery::github::load_plan_impl(&h.handle(), true).unwrap();
                let RowFields::CreateIssue(mut fields) = feature("The export must end") else {
                    unreachable!()
                };
                fields.issue_type = Some(kind.into());
                let ticket = crate::map_plan::TicketRef::of_issue(&ticket, in_plan);
                fields.ticket = Some(Box::new(ticket));
                let fix = change_of("f", "a", "End the export", &[]);
                let rows = vec![row("f", RowFields::CreateIssue(fields)), fix];
                let scope = propose_rows(&h, rows);
                let shown = seen_now(&h, &fx, &scope);
                assert_eq!((shown.makes, shown.ticket), (Some(makes), Some(50)), "{what}");
                let single = makes.is_single();
                let lines: Vec<&str> = shown.seen.iter().map(|s| s.id.as_str()).collect();
                assert_eq!(lines, if single { vec!["f"] } else { vec!["f", "a"] }, "{what}");
                assert_eq!(shown.creates.len(), usize::from(!single), "{what}");
                assert_eq!(shown.starts_now, [if single { "f" } else { "a" }], "{what}");

                let request = go_of(&scope, &shown);
                if let Some(count) = fails_after {
                    let mut fake = h.fake.lock();
                    fake.writes_before_failure = Some(fake.writes + count);
                    fake.failure_code = Some("github_unreachable".into());
                    drop(fake);
                    let stopped = go(&h, &fx, request.clone()).unwrap();
                    h.fake.lock().writes_before_failure = None;
                    if stopped.complete {
                        assert!(stopped.status_error.is_some(), "{what}");
                        continue;
                    }
                }
                let done = go(&h, &fx, request).unwrap();
                assert!(done.complete, "{what}: {:?} at {:?}", done.error, done.step);
                let named = |title: &str| {
                    let fake = h.fake.lock();
                    let of: Vec<u64> =
                        fake.issues.iter().filter(|i| i.title == title).map(|i| i.number).collect();
                    of
                };
                assert_eq!(named("The export must end"), [50], "{what}");
                let work = match single {
                    true => 50,
                    false => named("End the export")[0],
                };
                let id = format!("issue-{work}");
                let item = done.state.items.iter().find(|i| i.item_id == id).unwrap();
                assert_eq!(item.approval, ApprovalState::Approved, "{what}");
                assert_eq!(item.status, ItemStatus::Ready, "{what}");
                if fails_after.is_none() {
                    points.extend((0..h.fake.writes().len()).map(Some));
                    assert!(points.len() >= 2, "{what}");
                }
            }
        }
    }
}

fn seen_ids(shown: &super::model::GoPreview) -> Vec<String> {
    shown.seen.iter().map(|s| s.id.clone()).collect()
}

/// A proposal with the package `f`, `a`, `b`, and the scope of it.
fn propose(h: &Harness) -> GoScope {
    propose_rows(
        h,
        vec![row("f", feature("Alerts")), change("b", "Second", &["a"]), change("a", "First", &[])],
    )
}

/// A proposal with these rows, and the scope of its package `f`.
pub(crate) fn propose_rows(h: &Harness, rows: Vec<MapPlanRow>) -> GoScope {
    let app = h.handle();
    h.app.manage(crate::map_plan::DispatchSeam(Arc::new(|_| Ok(()))));
    let store = app.state::<crate::project::ProjectState>().require_store().unwrap();
    let thread = crate::comments::open_discussion_unchecked(
        &store,
        &DiscussionTarget::Factory { surface: FactorySurface::Roadmap, subject: None },
        None,
        "Plan this.".into(),
        Vec::new(),
        &Participant::Human {
            login: "octo".into(),
            display_name: None,
            email: None,
            account_id: None,
        },
        "2026-01-01T00:00:00Z",
    )
    .unwrap();
    let proposal = crate::map_plan::record_map_plan_proposal(
        &app,
        &crate::agent_conversations::ConversationOrigin::of(&thread),
        rows,
        ProposalComment {
            body: "One package.".into(),
            author: Participant::Agent {
                agent_id: "a1".into(),
                handle: "planner".into(),
                model: None,
                title: None,
            },
            spoken_original: None,
        },
    )
    .unwrap();
    GoScope::Package {
        discussion_id: thread.id,
        proposal_id: proposal.id,
        row_key: "f".into(),
        edits: Vec::new(),
    }
}

// MPR-FR-GOKE, FOR-FR-URID, FOR-FR-MPXG: one Go makes the feature, its tasks,
// and its tasks in their order, approves them, and sets the merge rule and the
// level of the new feature.
#[test]
fn one_go_carries_a_package_to_the_queue() {
    let h = github();
    let fx = FakeEffects::default();
    let scope = propose(&h);
    let shown = seen_now(&h, &fx, &scope);
    assert_eq!(shown.approves, ["f", "b", "a"]);
    assert_eq!(shown.creates.len(), 2);
    assert_eq!(shown.starts_now, ["a"]);
    assert_eq!(shown.waits[0].id, "b");
    assert_eq!(shown.waits[0].on[0].id.as_deref(), Some("a"));
    assert!(h.fake.writes().is_empty(), "a preview writes nothing");

    let mut request = go_of(&scope, &shown);
    request.merge_rule = Some(MergeRule::WhenGreen);
    let answer = go(&h, &fx, request).unwrap();
    assert!(answer.complete, "{:?} at {:?}", answer.error, answer.step);
    let made = &answer.state.autonomy.items;
    assert_eq!((made.len(), made[0].level), (1, AutonomyLevel::NextGate));
    let feature = made[0].item_id.clone();
    assert_eq!(answer.state.merge_rule.features[0].item_id, feature);
    let new: Vec<_> = answer
        .state
        .items
        .iter()
        .filter(|i| i.approval == ApprovalState::Approved)
        .map(|i| i.status)
        .collect();
    assert_eq!(new, [ItemStatus::Waiting, ItemStatus::Ready, ItemStatus::Waiting]);
    assert!(answer.state.unpublished.is_empty());
}

// MPR-FR-GOKE, FOR-FR-LPUN: the edits of the author go with the Go, and a row
// that differs from what the author saw is refused before the first write.
#[test]
fn the_edits_of_the_author_are_a_part_of_what_was_seen() {
    let h = github();
    let fx = FakeEffects::default();
    let mut scope = propose(&h);
    let plain = seen_now(&h, &fx, &scope);
    if let GoScope::Package { edits, .. } = &mut scope {
        edits.push(PackageEdits {
            row_key: "a".into(),
            edits: RowEdits { name: Some("Send alerts".into()), ..RowEdits::default() },
        });
    }
    let refused = go(&h, &fx, go_of(&scope, &plain)).unwrap_err();
    assert_eq!((refused.code.as_str(), refused.key.as_deref()), ("scope_changed", Some("a")));
    assert!(h.fake.writes().is_empty());
    let shown = seen_now(&h, &fx, &scope);
    assert!(go(&h, &fx, go_of(&scope, &shown)).unwrap().complete);
    assert!(h.fake.lock().issues.iter().any(|i| i.title == "Send alerts"));
}

// FOR-FR-TNRU: a package that stops after its feature continues with the same
// rows, and makes one feature.
#[test]
fn a_package_continues_after_a_failure() {
    let h = github();
    let fx = FakeEffects::default();
    let scope = propose(&h);
    let request = go_of(&scope, &seen_now(&h, &fx, &scope));
    {
        let mut fake = h.fake.lock();
        fake.writes_before_failure = Some(fake.writes + 1);
        fake.failure_code = Some("github_unreachable".into());
    }
    let stopped = go(&h, &fx, request.clone()).unwrap();
    assert_eq!((stopped.complete, stopped.step), (false, Some(GoStep::Package)));
    assert_eq!(stopped.error.unwrap().id.as_deref(), Some("f"));
    assert_eq!(state(&h, &fx).gos.len(), 1);
    h.fake.lock().writes_before_failure = None;
    let done = go(&h, &fx, request).unwrap();
    assert!(done.complete, "{:?} at {:?}", done.error, done.step);
    for title in ["Alerts", "First", "Second"] {
        let made = h.fake.lock().issues.iter().filter(|i| i.title == title).count();
        assert_eq!(made, 1, "{title}");
    }
}

// FOR-FR-TNRU, FOR-FR-LPUN: a package that stopped, and whose new feature then
// changed, goes on after the author reads it again. FOR-FR-IKPU: a task row
// that the author cleared stays as it was.
#[test]
fn a_stopped_package_takes_a_new_look_of_the_author() {
    let h = github();
    let fx = FakeEffects::default();
    let scope = propose(&h);
    let mut request = go_of(&scope, &seen_now(&h, &fx, &scope));
    request.seen.retain(|s| s.id != "b");
    {
        let mut fake = h.fake.lock();
        fake.writes_before_failure = Some(fake.writes + 3);
        fake.failure_code = Some("github_unreachable".into());
    }
    let stopped = go(&h, &fx, request).unwrap();
    assert_eq!((stopped.complete, stopped.step), (false, Some(GoStep::Tasks)));
    {
        let mut fake = h.fake.lock();
        fake.writes_before_failure = None;
        fake.issues.iter_mut().find(|i| i.title == "Alerts").unwrap().body = "Other text.".into();
    }
    crate::delivery::github::load_plan_impl(&h.handle(), true).unwrap();
    let mut again = go_of(&scope, &seen_now(&h, &fx, &scope));
    again.seen.retain(|s| s.id != "b");
    let done = go(&h, &fx, again).unwrap();
    assert!(done.complete, "{:?} at {:?}", done.error, done.step);
    let made = |title: &str| h.fake.lock().issues.iter().filter(|i| i.title == title).count();
    assert_eq!((made("Alerts"), made("First"), made("Second")), (1, 1, 0));
    let GoScope::Package { discussion_id, proposal_id, .. } = &scope else { unreachable!() };
    let proposal = super::package::proposal_of(&h.handle(), discussion_id, proposal_id).unwrap();
    let cleared = proposal.rows.iter().find(|r| r.key == "b").unwrap();
    assert_eq!(cleared.state, RowState::Waiting);
}

// MPR-FR-GOKE, DCC-FR-BFIX: a Go that accepts the last rows of a proposal asks the
// agent for one answer: about the rows where the author decided elsewhere, and
// about the Go where the author decided on a card of the agent. A Go that stopped has
// no answer, so the agent hears of the rows.
#[test]
fn a_go_asks_for_one_answer() {
    use crate::conversation::{answering::DECIDED_LEAD, Place};
    for (on_card, stops, expected) in
        [(false, false, (1, 0)), (true, false, (0, 1)), (true, true, (1, 0))]
    {
        let h = github();
        let (app, fx) = (h.handle(), FakeEffects::default());
        let scope = propose(&h);
        let store = app.state::<crate::project::ProjectState>().require_store().unwrap();
        let agent = Participant::Agent {
            agent_id: "a1".into(),
            handle: "planner".into(),
            model: None,
            title: None,
        };
        let talk = crate::comments::open_discussion_unchecked(
            &store,
            &DiscussionTarget::floor(),
            None,
            "This waits for you.".into(),
            Vec::new(),
            &agent,
            "2026-01-01T00:00:00Z",
        )
        .unwrap();
        let place = Place {
            discussion_id: Some(talk.id.clone()),
            comment_id: Some(talk.comments[0].id.clone()),
            inbox_id: Some("go:f".into()),
            reason: None,
        };
        let place = if on_card { place } else { Place::default() };
        let author = crate::factory::decided::Author {
            app: &app,
            buffer: &crate::logging::BUFFER,
            effects: &fx,
            place,
        };
        let request = go_of(&scope, &seen_now(&h, &fx, &scope));
        if stops {
            let mut fake = h.fake.lock();
            fake.writes_before_failure = Some(fake.writes + 3);
            fake.failure_code = Some("github_unreachable".into());
        }
        let answer = author.go(request).unwrap();
        assert_eq!(answer.complete, !stops, "{:?} at {:?}", answer.error, answer.step);
        let GoScope::Package { discussion_id, .. } = &scope else { unreachable!() };
        let asks = |id: &str, start: &str| {
            let root = store.clone();
            let thread = crate::comments::read_discussion_by_id(&root, &root, id).unwrap();
            thread.comments.iter().filter(|c| c.body.starts_with(start)).count()
        };
        let rows = asks(discussion_id, "The author decided every row");
        let go = asks(&talk.id, DECIDED_LEAD);
        assert_eq!((rows, go), expected, "on a card: {on_card}, stops: {stops}");
    }
}

/// The packages `f` with `a`, and `g` with `c` after `a`, and their scopes.
fn two_packages(h: &Harness, named: MapPlanRow) -> (GoScope, GoScope) {
    let rows = vec![
        row("f", feature("Alerts")),
        named,
        row("g", feature("Reports")),
        change_of("g", "c", "Later", &["a"]),
    ];
    let first = propose_rows(h, rows);
    let GoScope::Package { discussion_id, proposal_id, .. } = first.clone() else { unreachable!() };
    (first, GoScope::Package { discussion_id, proposal_id, row_key: "g".into(), edits: vec![] })
}

// FOR-FR-VGKX, FOR-FR-WKUE, FOR-FR-URID, MPR-FR-YQBK: the task of one package
// waits for the task of another package of the same proposal. Before the Go of
// the first one, the Go of the second one is refused and writes nothing. After
// it, the new task waits for the task of the first one, with the stored order and
// with the order that the author sends.
#[test]
fn an_order_between_two_packages_holds() {
    for own_order in [false, true] {
        let h = github();
        let fx = FakeEffects::default();
        let (first, second) = two_packages(&h, change("a", "First", &[]));
        let shown = seen_now(&h, &fx, &second);
        assert!(shown.starts_now.is_empty(), "{:?}", shown.starts_now);
        let wait = &shown.waits[0].on[0];
        assert_eq!((wait.id.as_deref(), wait.label.as_str()), (Some("a"), "First"));
        let refused = go(&h, &fx, go_of(&second, &shown)).unwrap_err();
        assert_eq!((refused.code.as_str(), refused.key), ("waits_for_left_out", Some("c".into())));
        assert!(h.fake.writes().is_empty());

        assert!(go(&h, &fx, go_of(&first, &seen_now(&h, &fx, &first))).unwrap().complete);
        let mut request = go_of(&second, &seen_now(&h, &fx, &second));
        if own_order {
            request.order = vec![waits("c", &["a"])];
        }
        let answer = go(&h, &fx, request).unwrap();
        assert!(answer.complete, "{:?} at {:?}", answer.error, answer.step);
        let number = |title: &str| {
            let s = h.fake.lock();
            s.issues.iter().find(|i| i.title == title).unwrap().number
        };
        let id = format!("issue-{}", number("Later"));
        let later = answer.state.items.iter().find(|i| i.item_id == id).unwrap();
        assert_eq!(later.waits_on, [format!("issue-{}", number("First"))], "{own_order}");
        assert_eq!(later.status, ItemStatus::Waiting);
    }
}

// FOR-FR-WKUE, MPR-FR-YQBK: a named row that the author rejected gives no order.
// A rework that the author did not decide still waits.
#[test]
fn a_named_row_counts_by_its_state() {
    for rejected in [true, false] {
        let h = github();
        let fx = FakeEffects::default();
        let named = if rejected {
            change("a", "First", &[])
        } else {
            let task_id =
                super::super::tests_create_tasks::change(&h, &fx, "issue-2", "Old", "Text.");
            let kind = Some("feature".into());
            let item = TaskItem { id: "issue-2".into(), name: "Checks".into(), kind };
            let changes = Vec::new();
            let fields = ModifyTaskFields { task_id, name: "Old".into(), item, changes };
            row("a", RowFields::ModifyTask(fields))
        };
        let (_, second) = two_packages(&h, named);
        if rejected {
            let (discussion, proposal, _, _) = super::package::parts(&second).unwrap();
            crate::map_plan::reject_row(&h.handle(), discussion, proposal, "a").unwrap();
        }
        let shown = seen_now(&h, &fx, &second);
        assert_eq!(shown.starts_now.is_empty(), !rejected, "{rejected}");
        assert_eq!(go(&h, &fx, go_of(&second, &shown)).is_ok(), rejected, "{rejected}");
    }
}
