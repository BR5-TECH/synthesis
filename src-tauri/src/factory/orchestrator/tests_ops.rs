//! The tests of the item and control operations of the orchestrator on an
//! open project (`FOR-factory-orchestrator.md`), with a fake seam.

use super::model::{ApprovalState, AutonomyScope, PauseReason, ProfileRole, StoriesSource};
use super::ops_control::{
    decide_impl, get_state_impl, pause_impl, record_queue_proposal, resume_impl, set_autonomy_impl,
};
use super::ops_items::{
    approve_impl, link_task_text_impl, load_stories_impl, record_hld_review, revoke_impl,
    set_profile_impl,
};
use super::tests_fake::{flow_harness, FakeEffects, FLOW};
use crate::agents::{Agent, AgentAvailability, AgentScope, ProjectAgent};
use crate::delivery::github::tests::fake::{listen, Harness};
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::events::FACTORY_CHANGED;
use crate::factory::orchestrator::model::{ProposalDecision, QueueStep};
use crate::factory::orchestrator::store::{home, load};
use crate::logging::{LogBuffer, LogFilter, LogLevel, BUFFER};
use crate::project_settings::factory_settings::{AutonomyLevel, RoleSlots};

fn revision(h: &Harness, fx: &FakeEffects) -> String {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap().plan_revision
}

fn approve(h: &Harness, fx: &FakeEffects, id: &str) -> super::model::FactoryItem {
    approve_impl(&h.handle(), &BUFFER, fx, id, &revision(h, fx)).unwrap()
}

fn link(h: &Harness, fx: &FakeEffects, id: &str) {
    let task_text = TaskText::Openspec { change: format!("c-{id}") };
    link_task_text_impl(&h.handle(), &BUFFER, fx, id, task_text).unwrap();
}

// FOR-FR-AXZY: each operation refuses with `no_project_open` when no project
// is open.
#[test]
fn each_operation_refuses_without_a_project() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    h.close();
    let app = h.handle();
    let code = |r: Result<(), crate::factory::FactoryError>| r.unwrap_err().code;
    assert_eq!(code(get_state_impl(&app, &BUFFER, &fx).map(|_| ())), "no_project_open");
    assert_eq!(code(approve_impl(&app, &BUFFER, &fx, "f1", "x").map(|_| ())), "no_project_open");
    assert_eq!(
        code(pause_impl(&app, &BUFFER, &fx, PauseReason::Author).map(|_| ())),
        "no_project_open"
    );
    assert_eq!(code(resume_impl(&app, &BUFFER, &fx).map(|_| ())), "no_project_open");
    assert_eq!(code(load_stories_impl(&app, &BUFFER, "f1").map(|_| ())), "no_project_open");
}

// FOR-FR-SREF, FOR-FR-UTFO, FOR-FR-TXHL: the state reads the plan of the
// delivery source, with its revision, its items, and its queue order.
#[test]
fn the_state_reads_the_delivery_plan() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let state = get_state_impl(&h.handle(), &BUFFER, &fx).unwrap();
    let doc = crate::flow_validation::model::parse_valid(&h.read(FLOW)).unwrap();
    assert_eq!(state.plan_revision, super::plan::revision_of(&doc));
    let ids: Vec<&str> = state.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(ids, ["f1", "t1", "t2", "d1"]);
    assert_eq!(state.order, ["t1", "t2", "d1"]);
    assert_eq!(state.autonomy.project, AutonomyLevel::Step);
    assert!(state.paused.is_none() && state.queue_proposals.is_empty());
    let wire = serde_json::to_value(&state).unwrap();
    assert_eq!(wire["items"][1]["status"], "not_approved");
    assert_eq!(wire["items"][0]["kind"], "feature");
    assert!(wire["items"][0]["approvedAt"].is_null());
}

// FOR-FR-UTFO: an operation with a stale revision refuses and writes nothing.
#[test]
fn a_stale_revision_refuses_and_writes_nothing() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let err = approve_impl(&h.handle(), &BUFFER, &fx, "f1", "old").unwrap_err();
    assert_eq!(err.code, "stale_plan");
    let state = load(&home(&h.handle()).unwrap()).unwrap();
    assert!(state.approvals.is_empty());
}

// FOR-FR-QIHM, FOR-FR-NYEM: a milestone is not approvable, a task with no
// text is refused, and an approval records the fingerprint and
// the HLD hashes.
#[test]
fn approve_refuses_what_takes_no_approval() {
    let h = flow_harness();
    h.write("docs/HLD.md", "- **A-1 Feature.** text\n");
    let fx = FakeEffects::default();
    let app = h.handle();
    let rev = revision(&h, &fx);
    assert_eq!(approve_impl(&app, &BUFFER, &fx, "m1", &rev).unwrap_err().code, "not_approvable");
    assert_eq!(approve_impl(&app, &BUFFER, &fx, "t1", &rev).unwrap_err().code, "no_text");
    assert_eq!(approve_impl(&app, &BUFFER, &fx, "zz", &rev).unwrap_err().code, "unknown_item");
    let item = approve(&h, &fx, "f1");
    assert_eq!(item.approval, ApprovalState::Approved);
    let state = load(&home(&app).unwrap()).unwrap();
    assert_eq!(state.approvals.len(), 1);
    assert!(state.approvals[0].hld_hashes.contains_key("A-1"));
}

// FOR-FR-MKHV, FOR-FR-LPTX, FOR-FR-QIHM: a change of the stories changes the
// scope, and a new approval replaces the old one.
#[test]
fn a_change_of_the_stories_needs_a_new_approval() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    approve(&h, &fx, "f1");
    h.write("stories/f1.md", "Given another story\n");
    let state = get_state_impl(&h.handle(), &BUFFER, &fx).unwrap();
    assert_eq!(state.items[0].approval, ApprovalState::ScopeChanged);
    assert_eq!(approve(&h, &fx, "f1").approval, ApprovalState::Approved);
    assert_eq!(load(&home(&h.handle()).unwrap()).unwrap().approvals.len(), 1);
}

// FOR-FR-WGVT: a revoke removes the approval.
#[test]
fn revoke_removes_the_approval() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    approve(&h, &fx, "f1");
    let item = revoke_impl(&h.handle(), &BUFFER, &fx, "f1").unwrap();
    assert_eq!(item.approval, ApprovalState::Proposed);
    assert_eq!(revoke_impl(&h.handle(), &BUFFER, &fx, "zz").unwrap_err().code, "unknown_item");
}

// FOR-FR-SDXP, FOR-FR-VZGN: an OpenSpec change is linked in the Factory
// state; a task is linked by the plan's own `draftId`, which ends an
// OpenSpec link. A container is refused.
#[test]
fn link_task_links_an_openspec_change_or_a_task() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    link(&h, &fx, "t1");
    let state = get_state_impl(&app, &BUFFER, &fx).unwrap();
    assert_eq!(state.items[1].task_text, Some(TaskText::Openspec { change: "c-t1".into() }));
    let task_id = crate::tasks::create_task_impl(&h.root(), Some("Work"), None).unwrap().task.id;
    let task = TaskText::Task { task_id: task_id.clone() };
    link_task_text_impl(&app, &BUFFER, &fx, "t1", task).unwrap();
    let linked = format!("\"draftId\": \"{task_id}\"");
    assert!(h.read(FLOW).contains(&linked), "{}", h.read(FLOW));
    assert!(load(&home(&app).unwrap()).unwrap().change_links.is_empty());
    let container = TaskText::Openspec { change: "c".into() };
    assert_eq!(
        link_task_text_impl(&app, &BUFFER, &fx, "f1", container).unwrap_err().code,
        "not_approvable"
    );
}

// FOR-FR-HUXS: a link to an OpenSpec change that is not in
// `openspec/changes/` is refused with `unknown_change`, and a link to a
// task that does not exist with `unknown_task`. A refused link writes
// nothing: no change link, and no `taskId` in the Flow.
#[test]
fn link_task_refuses_an_unknown_change_or_task() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let flow = h.read(FLOW);
    let change = TaskText::Openspec { change: "c-none".into() };
    let err = link_task_text_impl(&app, &BUFFER, &fx, "t1", change).unwrap_err();
    assert_eq!(err.code, "unknown_change");
    let task = TaskText::Task { task_id: "task-none".into() };
    let err = link_task_text_impl(&app, &BUFFER, &fx, "t1", task).unwrap_err();
    assert_eq!(err.code, "unknown_task");
    // A file with the name of the change is not a change.
    h.write("openspec/changes/c-file", "not a folder\n");
    let file = TaskText::Openspec { change: "c-file".into() };
    let err = link_task_text_impl(&app, &BUFFER, &fx, "t1", file).unwrap_err();
    assert_eq!(err.code, "unknown_change");
    let bad = TaskText::Openspec { change: "../c-t1".into() };
    let err = link_task_text_impl(&app, &BUFFER, &fx, "t1", bad).unwrap_err();
    assert_eq!(err.code, "invalid_change_name");
    assert_eq!(h.read(FLOW), flow);
    assert!(load(&home(&app).unwrap()).unwrap().change_links.is_empty());
    let state = get_state_impl(&app, &BUFFER, &fx).unwrap();
    assert_eq!(state.items.iter().find(|i| i.item_id == "t1").unwrap().task_text, None);
}

// FOR-FR-KNKB, FOR-FR-TFKN: a profile override is stored per role, keeps
// the approval, and a null removes it. A feature takes no profile.
#[test]
fn a_profile_override_keeps_the_approval() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    link(&h, &fx, "d1");
    approve(&h, &fx, "d1");
    let item =
        set_profile_impl(&app, &BUFFER, &fx, "d1", ProfileRole::Review, Some("strict".into()))
            .unwrap();
    assert_eq!(item.profiles.review.as_deref(), Some("strict"));
    assert_eq!(item.approval, ApprovalState::Approved);
    let item = set_profile_impl(&app, &BUFFER, &fx, "d1", ProfileRole::Review, None).unwrap();
    assert!(item.profiles.review.is_none());
    assert!(load(&home(&app).unwrap()).unwrap().profiles.is_empty());
    assert_eq!(
        set_profile_impl(&app, &BUFFER, &fx, "f1", ProfileRole::Implementation, None)
            .unwrap_err()
            .code,
        "not_approvable"
    );
}

// FOR-FR-EXVF: the stories of a Flow feature are its first Markdown
// artifact; another item is refused.
#[test]
fn stories_come_from_the_first_markdown_artifact() {
    let h = flow_harness();
    let app = h.handle();
    let stories = load_stories_impl(&app, &BUFFER, "f1").unwrap();
    assert_eq!(stories.text, "Given a story\n");
    assert_eq!(stories.source, StoriesSource::File);
    assert_eq!(stories.path.as_deref(), Some("stories/f1.md"));
    assert_eq!(load_stories_impl(&app, &BUFFER, "t1").unwrap_err().code, "not_a_feature");
    assert_eq!(load_stories_impl(&app, &BUFFER, "zz").unwrap_err().code, "unknown_item");
}

// FOR-FR-MKHV, FOR-FR-EXVF: a Flow feature with no Markdown artifact keeps
// its stories in its description: `source` is `file` and the path is null.
// A feature with no artifact and no description returns empty text.
#[test]
fn the_stories_of_a_flow_feature_with_no_markdown_artifact_are_its_description() {
    let h = flow_harness();
    let app = h.handle();
    let mut body = super::tests_fake::plan_body();
    body["items"][1]["artifactIds"] = serde_json::json!(["assets/f1.png"]);
    body["items"][1]["description"] = "Given a described story".into();
    h.write(FLOW, &body.to_string());
    let stories = load_stories_impl(&app, &BUFFER, "f1").unwrap();
    assert_eq!(stories.text, "Given a described story");
    assert_eq!(stories.source, StoriesSource::File);
    assert_eq!(stories.path, None);
    let items = body["items"].as_array_mut().unwrap();
    items[1].as_object_mut().unwrap().remove("artifactIds");
    items[1].as_object_mut().unwrap().remove("description");
    h.write(FLOW, &body.to_string());
    let stories = load_stories_impl(&app, &BUFFER, "f1").unwrap();
    assert_eq!((stories.text.as_str(), stories.path), ("", None));
    assert_eq!(stories.source, StoriesSource::File);
}

// FOR-FR-MSQP: the level of the project and of a plan item are stored in the
// settings; a null removes the own level of the item.
#[test]
fn set_autonomy_stores_the_levels() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let milestone = || AutonomyScope::Item { item_id: "m1".into() };
    let state =
        set_autonomy_impl(&app, &BUFFER, &fx, milestone(), Some(AutonomyLevel::NextGate)).unwrap();
    assert_eq!(state.autonomy.items[0].level, AutonomyLevel::NextGate);
    assert_eq!(state.items[1].level, AutonomyLevel::NextGate);
    let state = set_autonomy_impl(&app, &BUFFER, &fx, milestone(), None).unwrap();
    assert!(state.autonomy.items.is_empty());
    let state =
        set_autonomy_impl(&app, &BUFFER, &fx, AutonomyScope::Project, Some(AutonomyLevel::Batch))
            .unwrap();
    assert_eq!(state.autonomy.project, AutonomyLevel::Batch);
    let feature = AutonomyScope::Item { item_id: "f1".into() };
    let state = set_autonomy_impl(&app, &BUFFER, &fx, feature, Some(AutonomyLevel::Step)).unwrap();
    assert_eq!(state.autonomy.items[0].item_id, "f1");
    let other = AutonomyScope::Item { item_id: "gone".into() };
    assert_eq!(
        set_autonomy_impl(&app, &BUFFER, &fx, other, None).unwrap_err().code,
        "unknown_item"
    );
}

// FOR-FR-QJMR, FOR-FR-CEUR: a pause keeps its first reason; a resume clears it.
#[test]
fn pause_keeps_the_first_reason_and_resume_clears_it() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let state = pause_impl(&app, &BUFFER, &fx, PauseReason::Agent).unwrap();
    assert_eq!(state.paused.as_ref().unwrap().reason, PauseReason::Agent);
    let state = pause_impl(&app, &BUFFER, &fx, PauseReason::Author).unwrap();
    assert_eq!(state.paused.unwrap().reason, PauseReason::Agent);
    assert!(resume_impl(&app, &BUFFER, &fx).unwrap().paused.is_none());
}

// FOR-FR-ZNDW: a review records the current HLD hashes of each item and
// keeps its approval.
#[test]
fn a_review_records_the_hld_hashes_and_keeps_the_approval() {
    let h = flow_harness();
    h.write("docs/HLD.md", "- **A-1 Feature.** text\n");
    let fx = FakeEffects::default();
    let app = h.handle();
    approve(&h, &fx, "f1");
    h.write("docs/HLD.md", "- **A-1 Feature.** changed text\n");
    record_hld_review(&app, &BUFFER, &fx, &["f1".to_string(), "zz".to_string()]).unwrap();
    let state = load(&home(&app).unwrap()).unwrap();
    assert_eq!(state.reviews.len(), 1);
    assert_ne!(state.reviews[0].hld_hashes["A-1"], state.approvals[0].hld_hashes["A-1"]);
    let index = crate::factory::hld::index::read_index(&h.root(), &Default::default()).0;
    let current = index.resolve("A-1").unwrap().1.text_hash.clone();
    assert_eq!(state.recorded_hash("f1", "A-1"), Some(current));
    assert_eq!(
        get_state_impl(&app, &BUFFER, &fx).unwrap().items[0].approval,
        ApprovalState::Approved
    );
}

// HLI-FR-RIGY, HLI-FR-EKPW: the state names the parts that each item links,
// also where the HLD alone names the item or its feature.
#[test]
fn the_state_names_the_linked_parts_of_an_item_that_the_hld_names() {
    let h = flow_harness();
    h.write(
        "docs/HLD.md",
        "- A-1 It shall.\n- **Export.** The user takes a view. See `f1` and `d1`.\n",
    );
    let state = get_state_impl(&h.handle(), &BUFFER, &FakeEffects::default()).unwrap();
    let item = |id: &str| state.items.iter().find(|i| i.item_id == id).unwrap();
    assert!(item("d1").hld.is_empty(), "no link line");
    assert!(!item("d1").off_hld);
    assert_eq!(item("d1").linked, ["Export"]);
    // The task takes the link line and the HLD name of its feature.
    assert_eq!(item("t1").linked, ["A-1", "Export"]);
}

// FOR-FR-STSU, FOR-FR-JNZO: a recorded proposal waits in the state; a
// reject removes it and writes nothing to the plan; an accept applies it.
#[test]
fn queue_proposals_wait_for_a_decision() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let rev = revision(&h, &fx);
    let change = vec![QueueStep::SetPriority {
        item_id: "d1".into(),
        priority: crate::flow_validation::model::Priority::High,
    }];
    let id =
        record_queue_proposal(&app, &BUFFER, change.clone(), "agent-1", "comment-1", &rev).unwrap();
    let state = get_state_impl(&app, &BUFFER, &fx).unwrap();
    assert_eq!(state.queue_proposals.len(), 1);
    assert_eq!(state.queue_proposals[0].agent_id, "agent-1");
    let before = h.read(FLOW);
    let state = decide_impl(&app, &BUFFER, &fx, &id, ProposalDecision::Reject, &rev).unwrap();
    assert!(state.queue_proposals.is_empty());
    assert_eq!(h.read(FLOW), before);
    let id = record_queue_proposal(&app, &BUFFER, change, "agent-1", "comment-2", &rev).unwrap();
    // FOR-FR-UTFO: a decision with a stale revision writes nothing.
    for decision in [ProposalDecision::Reject, ProposalDecision::Accept] {
        assert_eq!(
            decide_impl(&app, &BUFFER, &fx, &id, decision, "old").unwrap_err().code,
            "stale_plan"
        );
    }
    assert_eq!(get_state_impl(&app, &BUFFER, &fx).unwrap().queue_proposals.len(), 1);
    assert_eq!(
        decide_impl(&app, &BUFFER, &fx, "nope", ProposalDecision::Accept, &rev).unwrap_err().code,
        "unknown_proposal"
    );
    decide_impl(&app, &BUFFER, &fx, &id, ProposalDecision::Accept, &rev).unwrap();
    assert!(h.read(FLOW).contains("\"priority\": \"high\""));
}

// FOR-FR-NZVU, FDS-FR-DIKX: a slot resolves to its agent where available,
// an unset slot to the default agent, and else to null. AGR-FR-UQOX: a stored
// earlier id of the default agent names it too.
#[test]
fn role_slots_resolve_to_available_agents() {
    let agent = |id: &str, availability| ProjectAgent {
        agent: Agent { id: id.into(), ..Agent::default() },
        scope: AgentScope::Project,
        availability,
    };
    let roster = vec![
        agent("a-off", AgentAvailability::ModelUnavailable),
        agent("a-1", AgentAvailability::Ready),
        agent(crate::agents::DEFAULT_AGENT_ID, AgentAvailability::Ready),
        agent("a-2", AgentAvailability::Ready),
    ];
    let slots = RoleSlots {
        planning: Some("a-2".into()),
        floor: Some("a-off".into()),
        reconcile: None,
        architecture: Some("gone".into()),
    };
    let resolve = |slots: &RoleSlots, roster: &[ProjectAgent]| {
        super::roles::resolve_roles(slots, roster, &|id| id == "former")
    };
    let roles = resolve(&slots, &roster);
    assert_eq!(roles.planning.as_deref(), Some("a-2"));
    assert_eq!(roles.floor, None);
    assert_eq!(roles.reconcile.as_deref(), Some("gerald"));
    assert_eq!(roles.architecture, None);
    assert_eq!(resolve(&RoleSlots::default(), &[]).planning, None);
    let former = RoleSlots { floor: Some("former".into()), ..RoleSlots::default() };
    assert_eq!(resolve(&former, &roster).floor.as_deref(), Some("gerald"));
}

// FOR-FR-MDXF: `"factory changed"` is emitted where a status or the revision
// changed, and a change of the Factory state emits.
#[test]
fn factory_changed_is_emitted_on_a_change() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let seen = listen(&app, FACTORY_CHANGED);
    let snapshot = super::snapshot::Snapshot::take(&app, &fx).unwrap();
    assert!(super::events::emit_if_changed(&app, &snapshot, false), "the first read");
    assert!(!super::events::emit_if_changed(&app, &snapshot, false), "nothing changed");
    approve(&h, &fx, "f1");
    let count = seen.lock().unwrap().len();
    assert_eq!(count, 2);
    assert!(seen.lock().unwrap()[1].contains(&snapshot.plan.revision));
}

// FOR-FR-HWEL: each operation logs its outcome, and no record carries an
// item name.
#[test]
fn the_operations_log_no_item_name() {
    static LOG: LogBuffer = LogBuffer::new();
    let h = Harness::with_buffer(&LOG);
    h.write(FLOW, &super::tests_fake::plan_body().to_string());
    h.save_delivery_settings(&crate::delivery::settings::DeliverySettings {
        source: crate::delivery::settings::DeliverySourceChoice::plan(),
        ..Default::default()
    });
    let fx = FakeEffects::default();
    let app = h.handle();
    let rev = get_state_impl(&app, &LOG, &fx).unwrap().plan_revision;
    approve_impl(&app, &LOG, &fx, "f1", &rev).unwrap();
    approve_impl(&app, &LOG, &fx, "m1", &rev).unwrap_err();
    let page = LOG
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 1000)
        .unwrap();
    let text = serde_json::to_string(&page.records).unwrap();
    assert!(!text.contains("Secret feature"), "{text}");
    assert!(page.records.iter().any(|r| r.message == "factory operation refused"));
    assert!(page.records.iter().any(|r| r.message == "factory operation done"));
}
