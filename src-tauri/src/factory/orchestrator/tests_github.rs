//! The tests of the orchestrator on a GitHub plan as the delivery source
//! (`FOR-factory-orchestrator.md`), with the fake tracker of
//! `GDP-github-delivery-plan.md` and the fake seam.

use super::model::{ApprovalState, FactoryItem, ItemStatus, QueueStep, StoriesSource};
use super::ops_control::{apply_impl, get_state_impl};
use super::ops_items::{approve_impl, link_change_request_impl, load_stories_impl};
use super::plan::revision_of;
use super::store::{home, load};
use super::tests_fake::FakeEffects;
use crate::delivery::github::adapter::{StatusChoice, StatusFieldRead};
use crate::delivery::github::load_plan_impl;
use crate::delivery::github::tests::fake::{issue, Harness, PROJECT};
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::factory::hld::ChangeRequestRef;
use crate::flow_validation::model::Priority;
use crate::logging::BUFFER;

/// The plan of `Harness::github_plan` (epic `issue-1`, feature `issue-2`,
/// task `issue-3` in `milestone-1`) with a defect `issue-4` at the top
/// level, a `Priority` field, and a GitHub delivery source. The read cache
/// holds the plan, and the calls of the fake are cleared.
fn github() -> Harness {
    let h = Harness::github_plan();
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::Github,
        ..DeliverySettings::default()
    });
    {
        let mut s = h.fake.lock();
        let option = |id: &str, name: &str| StatusChoice { id: id.into(), name: name.into() };
        s.priority_field = Some(StatusFieldRead {
            field_id: "FIELD_priority".into(),
            options: vec![option("P_high", "High"), option("P_low", "Low")],
        });
        s.issues.iter_mut().find(|i| i.number == 2).unwrap().body =
            "Given a story.\n\nHLD: A-1".into();
    }
    h.fake.board_issue(issue(4, Some("Bug")), Some("Todo"));
    refresh(&h);
    h
}

/// Read the Project again into the read cache, as a refresh does, and clear
/// the calls of the fake.
fn refresh(h: &Harness) {
    load_plan_impl(&h.handle(), true).unwrap();
    h.fake.lock().calls.clear();
}

fn revision(h: &Harness, fx: &FakeEffects) -> String {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap().plan_revision
}

fn approval(h: &Harness, fx: &FakeEffects, id: &str) -> ApprovalState {
    let state = get_state_impl(&h.handle(), &BUFFER, fx).unwrap();
    state.items.iter().find(|i| i.item_id == id).unwrap().approval
}

fn link_openspec(h: &Harness, fx: &FakeEffects, id: &str) {
    super::tests_fake::openspec_changes(h, &[&format!("c-{id}")]);
    let cr = ChangeRequestRef::Openspec { change: format!("c-{id}") };
    link_change_request_impl(&h.handle(), &BUFFER, fx, id, cr).unwrap();
}

fn approve(h: &Harness, fx: &FakeEffects, id: &str) {
    approve_impl(&h.handle(), &BUFFER, fx, id, &revision(h, fx)).unwrap();
}

// FOR-FR-SREF, FOR-FR-UTFO: the state reads the items of the GitHub plan;
// the plan revision is the hash of the plan as read, stays the same for the
// same plan, and changes when the plan changes.
#[test]
fn the_revision_of_a_github_plan_follows_the_plan() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let state = get_state_impl(&app, &BUFFER, &fx).unwrap();
    let ids: Vec<&str> = state.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(ids.len(), 3, "{ids:?}");
    for id in ["issue-2", "issue-3", "issue-4"] {
        assert!(ids.contains(&id), "{ids:?}");
    }
    let first = state.plan_revision;
    let plan = load_plan_impl(&app, false).unwrap();
    assert_eq!(first, revision_of(&plan.document));
    assert_eq!(revision(&h, &fx), first, "the same plan");
    refresh(&h);
    assert_eq!(revision(&h, &fx), first, "a refresh of the same plan");
    h.fake.lock().issues.iter_mut().find(|i| i.number == 3).unwrap().title = "Renamed".into();
    refresh(&h);
    let second = revision(&h, &fx);
    assert_ne!(second, first, "a change of the plan");
    // FOR-FR-UTFO: the old revision is now stale.
    let err = approve_impl(&app, &BUFFER, &fx, "issue-2", &first).unwrap_err();
    assert_eq!(err.code, "stale_plan");
}

// FOR-FR-EXVF, FOR-FR-MKHV: the stories of a GitHub feature are its issue
// body, without a path; an item that is not a feature is refused.
#[test]
fn the_stories_of_a_github_feature_are_its_issue_body() {
    let h = github();
    let app = h.handle();
    let stories = load_stories_impl(&app, &BUFFER, "issue-2").unwrap();
    assert_eq!(stories.source, StoriesSource::Issue);
    assert_eq!(stories.path, None);
    assert_eq!(stories.text, "Given a story.");
    assert_eq!(load_stories_impl(&app, &BUFFER, "issue-3").unwrap_err().code, "not_a_feature");
    assert_eq!(load_stories_impl(&app, &BUFFER, "zz").unwrap_err().code, "unknown_item");
}

// FOR-FR-MKHV, FOR-FR-LPTX: an edit of the issue body of an approved GitHub
// feature changes its scope; a change of its board status does not.
#[test]
fn an_edit_of_the_issue_body_changes_the_scope_of_a_feature() {
    let h = github();
    let fx = FakeEffects::default();
    approve(&h, &fx, "issue-2");
    assert_eq!(approval(&h, &fx, "issue-2"), ApprovalState::Approved);
    {
        let mut s = h.fake.lock();
        let entry = s.board.iter_mut().find(|(id, _, _)| id == "ITEM_2").unwrap();
        entry.1 = Some("In Progress".into());
    }
    refresh(&h);
    assert_eq!(approval(&h, &fx, "issue-2"), ApprovalState::Approved, "the status only");
    h.fake.lock().issues.iter_mut().find(|i| i.number == 2).unwrap().body =
        "Given another story.\n\nHLD: A-1".into();
    refresh(&h);
    assert_eq!(approval(&h, &fx, "issue-2"), ApprovalState::ScopeChanged);
}

// FOR-FR-SDXP, FOR-FR-VZGN: on a GitHub plan a draft is linked by the
// `link_draft` edit of GDP-FR-YBHD. It writes the overlay alone, so no write
// reaches GitHub; the plan shows the draft, and the OpenSpec link ends. A
// container is refused.
#[test]
fn link_change_request_links_a_draft_by_the_link_draft_edit() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    link_openspec(&h, &fx, "issue-3");
    assert_eq!(load(&home(&app).unwrap()).unwrap().change_links.len(), 1);
    assert!(h.fake.writes().is_empty(), "{:?}", h.fake.writes());
    let draft_id =
        crate::drafts::create_draft_impl(&h.root(), Some("Work"), None).unwrap().draft.id;
    let draft = ChangeRequestRef::Draft { draft_id: draft_id.clone() };
    link_change_request_impl(&app, &BUFFER, &fx, "issue-3", draft).unwrap();
    assert!(h.fake.writes().is_empty(), "an overlay edit: {:?}", h.fake.writes());
    let plan = load_plan_impl(&app, false).unwrap();
    let plan_item = plan.document.items.iter().find(|i| i.id == "issue-3").unwrap();
    assert_eq!(plan_item.draft_id.as_deref(), Some(draft_id.as_str()));
    assert!(load(&home(&app).unwrap()).unwrap().change_links.is_empty());
    for container in ["issue-2", "issue-1", "milestone-1"] {
        let cr = ChangeRequestRef::Openspec { change: "c".into() };
        let err = link_change_request_impl(&app, &BUFFER, &fx, container, cr).unwrap_err();
        assert_eq!(err.code, "not_approvable", "{container}");
    }
    assert!(h.fake.writes().is_empty(), "{:?}", h.fake.writes());
}

// FOR-FR-TCQT, FOR-FR-NUES: a queue change of three steps on a GitHub plan
// gives one edit per step, in step order. It resets no approval.
#[test]
fn a_queue_change_writes_the_github_edits_in_step_order() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    link_openspec(&h, &fx, "issue-3");
    link_openspec(&h, &fx, "issue-4");
    for id in ["issue-2", "issue-3", "issue-4"] {
        approve(&h, &fx, id);
    }
    let change = vec![
        QueueStep::SetPriority { item_id: "issue-3".into(), priority: Priority::High },
        QueueStep::AddEdge { from: "issue-4".into(), to: "issue-3".into() },
        QueueStep::Move { item_id: "issue-4".into(), container_id: "milestone-1".into() },
    ];
    let before = revision(&h, &fx);
    let state = apply_impl(&app, &BUFFER, &fx, change, &before).unwrap();
    assert_eq!(
        h.fake.writes(),
        [
            format!("set_project_status {PROJECT} ITEM_3 FIELD_priority P_high"),
            "add_blocked_by 3 4".to_string(),
            "set_milestone 4 Some(1)".to_string(),
        ]
    );
    assert_ne!(state.plan_revision, before);
    for id in ["issue-2", "issue-3", "issue-4"] {
        let item = state.items.iter().find(|i| i.item_id == id).unwrap();
        assert_eq!(item.approval, ApprovalState::Approved, "{id}");
    }
    let plan = load_plan_impl(&app, false).unwrap();
    let plan_item = plan.document.items.iter().find(|i| i.id == "issue-3").unwrap();
    assert_eq!(plan_item.priority, Some(Priority::High));
    let defect = plan.document.items.iter().find(|i| i.id == "issue-4").unwrap();
    assert_eq!(defect.parent_id.as_deref(), Some("milestone-1"));
    assert!(plan.document.edges.iter().any(|e| e.from == "issue-4" && e.to == "issue-3"));
    assert_eq!(load(&home(&app).unwrap()).unwrap().approvals.len(), 3);
}

fn item_of_state(h: &Harness, fx: &FakeEffects, id: &str) -> FactoryItem {
    let state = get_state_impl(&h.handle(), &BUFFER, fx).unwrap();
    state.items.into_iter().find(|i| i.item_id == id).unwrap_or_else(|| panic!("no item {id}"))
}

/// The Project `Status` of the board entry of the issue `number`.
fn set_project_status(h: &Harness, number: u64, status: &str) {
    let mut s = h.fake.lock();
    let id = format!("ITEM_{number}");
    let entry = s.board.iter_mut().find(|(item, _, _)| *item == id).unwrap();
    entry.1 = Some(status.into());
}

/// FOR-FR-RBYU, FOR-FR-DQWM: what the Factory says of the plan, where the
/// feature `issue-2` is done on the tracker, read through the real path
/// (`read_plan`, `Plan.done_on_tracker`, the state): the feature and its task
/// are delivered outside the Factory and `merged`, the open defect is not, and
/// the approval of the feature or of its task is refused with
/// `delivered_outside`, so no approval is stored.
fn assert_delivered_outside(h: &Harness, fx: &FakeEffects) {
    for id in ["issue-2", "issue-3"] {
        let item = item_of_state(h, fx, id);
        assert!(item.delivered_outside, "{id}");
        assert_eq!(item.status, ItemStatus::Merged, "{id}");
        let err = approve_impl(&h.handle(), &BUFFER, fx, id, &revision(h, fx)).unwrap_err();
        assert_eq!(err.code, "delivered_outside", "{id}");
    }
    let defect = item_of_state(h, fx, "issue-4");
    assert!(!defect.delivered_outside, "an open defect is work");
    assert_ne!(defect.status, ItemStatus::Merged);
    assert!(load(&home(&h.handle()).unwrap()).unwrap().approvals.is_empty());
}

// FOR-FR-RBYU, FOR-FR-DQWM: a feature of a GitHub plan whose Project `Status`
// is `Done` is delivered outside the Factory, with its tasks. While its
// Status is open it is work, and the same approval is taken.
#[test]
fn a_feature_with_the_status_done_is_delivered_outside_the_factory() {
    let h = github();
    let fx = FakeEffects::default();
    for id in ["issue-2", "issue-3", "issue-4"] {
        let item = item_of_state(&h, &fx, id);
        assert!(!item.delivered_outside, "{id} is open work");
        assert_ne!(item.status, ItemStatus::Merged, "{id}");
    }
    set_project_status(&h, 2, "Done");
    refresh(&h);
    assert_delivered_outside(&h, &fx);
}

// FOR-FR-RBYU, FOR-FR-DQWM: a feature of a GitHub plan whose issue is closed is
// delivered outside the Factory, whatever its Project `Status` is.
#[test]
fn a_feature_with_a_closed_issue_is_delivered_outside_the_factory() {
    let h = github();
    let fx = FakeEffects::default();
    h.fake.lock().issues.iter_mut().find(|i| i.number == 2).unwrap().state = "closed".into();
    refresh(&h);
    assert_delivered_outside(&h, &fx);
}

// FOR-FR-PQUQ, FOR-FR-XMOT, FOR-FR-TCQT: a queue change adds an issue of another
// project as a blocker and removes it, and the item waits in between. A plan in
// a Flow file cannot hold it.
#[test]
fn a_queue_change_makes_an_item_wait_for_another_project() {
    use super::model::QueueStep;
    use super::ops_control::apply_impl;
    let h = github();
    let fx = FakeEffects::default();
    let url = "https://github.com/acme/api/issues/9".to_string();
    h.fake.lock().outside.push(crate::delivery::github::adapter::IssueLink {
        repo: "api".into(),
        url: url.clone(),
        title: "Token endpoint".into(),
        ..crate::delivery::github::tests::fake::link(9, "open")
    });
    let item_id = "issue-3".to_string();
    let apply = |step: QueueStep| {
        let revision = revision(&h, &fx);
        apply_impl(&h.handle(), &BUFFER, &fx, vec![step], &revision).unwrap();
        item_of_state(&h, &fx, "issue-3").external_waits
    };
    let waits = apply(QueueStep::AddExternalBlocker { item_id: item_id.clone(), url: url.clone() });
    assert_eq!(waits.len(), 1);
    assert_eq!((waits[0].title.as_str(), waits[0].url.as_str()), ("Token endpoint", url.as_str()));
    // FOR-FR-XMOT, FOR-FR-URID: the Go says what the task waits for, and the wait
    // ends when the other project closes its issue.
    let app = h.handle();
    let cr = crate::factory::hld::ChangeRequestRef::Draft {
        draft_id: super::tests_create_tasks::draft(&h, "Work", "Do it."),
    };
    super::ops_items::link_change_request_impl(&app, &BUFFER, &fx, "issue-3", cr).unwrap();
    let on = || {
        use super::go::model::{GoScope, WaitKind};
        let scope = GoScope::Items { item_ids: vec!["issue-3".into()] };
        let shown = super::go::preview::preview_impl(&app, &BUFFER, &fx, &scope, &[]).unwrap();
        let waits = shown.waits.into_iter().flat_map(|w| w.on);
        waits.map(|w| (w.kind == WaitKind::External, w.label)).collect::<Vec<_>>()
    };
    let read = || crate::delivery::github::load_plan_impl(&app, true).map(|_| ()).unwrap();
    let status = |name: &str| {
        let mut fake = h.fake.lock();
        let choice = crate::delivery::github::adapter::StatusChoice {
            id: format!("OPT_{name}"),
            name: name.into(),
        };
        fake.status_field.as_mut().unwrap().options.push(choice);
        fake.board.iter_mut().find(|b| b.0 == "ITEM_3").unwrap().1 = Some(name.into());
    };
    assert_eq!(on(), [(true, "Token endpoint".to_string())]);
    let states = |state: &str| {
        let mut fake = h.fake.lock();
        let plan_item = fake.issues.iter_mut().find(|i| i.number == 3).unwrap();
        plan_item.blocked_by.iter_mut().for_each(|link| link.state = state.into());
    };
    states("closed");
    read();
    assert!(on().is_empty(), "the other project closed it");
    // FOR-FR-CVHC: the schedule reads GitHub again only while approved work has not started.
    let refresh = || super::outside::refresh_impl(&app, &BUFFER, &fx);
    assert!(!refresh(), "nothing is approved");
    for id in ["issue-2", "issue-3"] {
        let revision = revision(&h, &fx);
        super::ops_items::approve_impl(&app, &BUFFER, &fx, id, &revision).unwrap();
    }
    states("open");
    assert_eq!(on(), [], "the last read stays");
    assert!(refresh());
    assert_eq!(on(), [(true, "Token endpoint".to_string())]);
    states("closed");
    read();
    status("Blocked");
    read();
    assert_eq!(on(), [(true, "the Blocked status on GitHub".to_string())]);
    status("Ready");
    states("open");
    read();
    assert!(apply(QueueStep::RemoveExternalBlocker { item_id, url: url.clone() }).is_empty());

    let flow = super::tests_fake::flow_harness();
    let step = QueueStep::AddExternalBlocker { item_id: "t1".into(), url };
    let revision = revision(&flow, &fx);
    let refused = apply_impl(&flow.handle(), &BUFFER, &fx, vec![step], &revision).unwrap_err();
    assert_eq!(refused.code, "not_github_source");
}
