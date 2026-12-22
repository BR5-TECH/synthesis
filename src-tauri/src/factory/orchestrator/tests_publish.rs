//! The tests of the unpublished change requests of a feature
//! (`FOR-factory-orchestrator.md` FOR-FR-KZHC to FOR-FR-JWAH), with the fake
//! tracker of `GDP-github-delivery-plan.md` and the fake seam.

use super::ops_control::get_state_impl;
use super::ops_items::link_change_request_impl;
use super::ops_publish::{publish_change_request_impl, record_unpublished_change_request};
use super::store::{home, load, UnpublishedChangeRequest};
use super::tests_fake::{flow_harness, FakeEffects, FLOW};
use crate::delivery::github::load_plan_impl;
use crate::delivery::github::tests::fake::{listen, Harness};
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::factory::hld::ChangeRequestRef;
use crate::factory::orchestrator::events::FACTORY_CHANGED;
use crate::factory::orchestrator::model::ItemStatus;
use crate::logging::BUFFER;

/// The plan of `Harness::github_plan`: epic `issue-1`, feature `issue-2`
/// that cites `A-1`, and task `issue-3`. The calls of the fake are cleared.
fn github() -> Harness {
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

/// A draft with the name `name` and the prompt `prompt`. Answers its id.
fn draft(h: &Harness, name: &str, prompt: &str) -> String {
    let root = h.root();
    let created = crate::drafts::create_draft_impl(&root, Some(name), None).unwrap();
    crate::drafts::save_draft_file_impl(&root, &created.draft.id, &created.file, prompt).unwrap();
    created.draft.id
}

fn pair(feature_id: &str, draft_id: &str) -> UnpublishedChangeRequest {
    UnpublishedChangeRequest { feature_id: feature_id.into(), draft_id: draft_id.into() }
}

fn unpublished(h: &Harness, fx: &FakeEffects) -> Vec<UnpublishedChangeRequest> {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap().unpublished
}

// FOR-FR-KZHC, FOR-FR-OBVS, FOR-FR-KXZU: a record is kept in the Factory
// state, a second record of the same pair adds nothing, and the state
// returns it.
#[test]
fn a_draft_is_recorded_once_for_its_feature() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let id = draft(&h, "Coverage", "What the system must do.");
    record_unpublished_change_request(&app, &BUFFER, &fx, "issue-2", &id).unwrap();
    record_unpublished_change_request(&app, &BUFFER, &fx, "issue-2", &id).unwrap();
    assert_eq!(load(&home(&app).unwrap()).unwrap().unpublished, vec![pair("issue-2", &id)]);
    assert_eq!(unpublished(&h, &fx), vec![pair("issue-2", &id)]);
    assert!(h.fake.writes().is_empty(), "{:?}", h.fake.writes());
}

// FOR-FR-OBVS: the state leaves out a record whose draft is not active, whose
// draft does not exist, or whose draft a plan item links.
#[test]
fn the_state_leaves_out_a_draft_that_is_gone_archived_or_linked() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let kept = draft(&h, "Kept", "Kept.");
    let archived = draft(&h, "Archived", "Archived.");
    let linked = draft(&h, "Linked", "Linked.");
    for id in [&kept, &archived, &linked, &"d-missing".to_string()] {
        record_unpublished_change_request(&app, &BUFFER, &fx, "issue-2", id).unwrap();
    }
    crate::drafts::set_draft_status_impl(
        &h.root(),
        &archived,
        crate::drafts::DraftStatus::Archived,
    )
    .unwrap();
    let cr = ChangeRequestRef::Draft { draft_id: linked.clone() };
    link_change_request_impl(&app, &BUFFER, &fx, "issue-3", cr).unwrap();
    assert_eq!(unpublished(&h, &fx), vec![pair("issue-2", &kept)]);
}

// FOR-FR-NVRM: an item that is not in the plan, an item that is not a
// feature, and a draft that is not an unpublished change request of the
// feature are refused, and nothing is written.
#[test]
fn a_publish_refuses_what_is_not_an_unpublished_change_request() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let id = draft(&h, "Coverage", "Text.");
    let other = draft(&h, "Other", "Text.");
    record_unpublished_change_request(&app, &BUFFER, &fx, "issue-2", &id).unwrap();
    let code = |feature: &str, draft: &str| {
        publish_change_request_impl(&app, &BUFFER, &fx, feature, draft).unwrap_err().code
    };
    assert_eq!(code("issue-99", &id), "unknown_item");
    assert_eq!(code("issue-3", &id), "not_a_feature");
    assert_eq!(code("issue-2", &other), "unknown_draft");
    assert_eq!(code("issue-2", "d-missing"), "unknown_draft");
    assert!(h.fake.writes().is_empty(), "{:?}", h.fake.writes());
    assert_eq!(unpublished(&h, &fx), vec![pair("issue-2", &id)]);
}

// FOR-FR-EWIO: a publish creates the task as a sub-issue of the feature, with
// the draft name as its title and the prompt with the HLD line of the feature
// as its body. It links the draft to the task and removes the record, and the
// task waits for its approval.
#[test]
fn a_publish_creates_the_task_and_links_the_draft() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let id = draft(&h, "Task coverage check", "## Intent\n\nCheck the tasks.\n");
    record_unpublished_change_request(&app, &BUFFER, &fx, "issue-2", &id).unwrap();
    let shares = crate::synthesis_store::tests::ShareLog::install(&app);
    let item = publish_change_request_impl(&app, &BUFFER, &fx, "issue-2", &id).unwrap();
    // SBY-FR-XOMT: the published draft is shared.
    assert_eq!(shares.take(), [id.as_str()]);
    let number: u64 = item.item_id.trim_start_matches("issue-").parse().unwrap();
    {
        let s = h.fake.lock();
        let created = s.issues.iter().find(|i| i.number == number).unwrap();
        assert_eq!(created.title, "Task coverage check");
        assert_eq!(created.body, "## Intent\n\nCheck the tasks.\n\nHLD: A-1");
        assert_eq!(created.issue_type.as_deref(), Some("Task"));
        assert_eq!(created.parent.as_ref().map(|p| p.number), Some(2));
    }
    assert_eq!(item.change_request, Some(ChangeRequestRef::Draft { draft_id: id.clone() }));
    assert_eq!(item.status, ItemStatus::NotApproved);
    assert!(unpublished(&h, &fx).is_empty());
    assert!(load(&home(&app).unwrap()).unwrap().unpublished.is_empty());
    let again = publish_change_request_impl(&app, &BUFFER, &fx, "issue-2", &id).unwrap_err();
    assert_eq!(again.code, "unknown_draft", "a second publish makes no second task");
}

// FOR-FR-NVRM: a plan in a Flow file refuses with `publish_unsupported`, and
// keeps the record.
#[test]
fn a_flow_plan_refuses_the_publish() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let id = draft(&h, "Coverage", "Text.");
    record_unpublished_change_request(&app, &BUFFER, &fx, "f1", &id).unwrap();
    let err = publish_change_request_impl(&app, &BUFFER, &fx, "f1", &id).unwrap_err();
    assert_eq!(err.code, "publish_unsupported");
    assert_eq!(unpublished(&h, &fx), vec![pair("f1", &id)]);
}

// FOR-FR-KZHC, FOR-FR-EWIO: a new record and a publish each emit "factory
// changed", so the open tabs read the state again. A record that the state
// holds already emits nothing.
#[test]
fn a_record_and_a_publish_emit_factory_changed() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let id = draft(&h, "Coverage", "Text.");
    let seen = listen(&app, FACTORY_CHANGED);
    record_unpublished_change_request(&app, &BUFFER, &fx, "issue-2", &id).unwrap();
    assert_eq!(seen.lock().unwrap().len(), 1, "a new record");
    record_unpublished_change_request(&app, &BUFFER, &fx, "issue-2", &id).unwrap();
    assert_eq!(seen.lock().unwrap().len(), 1, "the same record again");
    publish_change_request_impl(&app, &BUFFER, &fx, "issue-2", &id).unwrap();
    assert_eq!(seen.lock().unwrap().len(), 2, "a publish");
}

// FOR-FR-NVRM, FOR-FR-EWIO: a create that GitHub refuses passes on the
// refusal, keeps the record, and links nothing, so the author can publish
// again.
#[test]
fn a_refused_create_keeps_the_record() {
    let h = github();
    let fx = FakeEffects::default();
    let app = h.handle();
    let id = draft(&h, "Coverage", "Text.");
    record_unpublished_change_request(&app, &BUFFER, &fx, "issue-2", &id).unwrap();
    h.fake.lock().writes_before_failure = Some(0);
    let err = publish_change_request_impl(&app, &BUFFER, &fx, "issue-2", &id).unwrap_err();
    assert_ne!(err.code, "link_failed");
    assert!(err.item_id().is_none());
    assert_eq!(unpublished(&h, &fx), vec![pair("issue-2", &id)]);
    let plan = load_plan_impl(&app, false).unwrap();
    assert!(plan.document.items.iter().all(|i| i.draft_id.as_deref() != Some(id.as_str())));
}

// FOR-FR-NVRM: the refusal of a Flow plan writes nothing to the Flow file.
#[test]
fn a_flow_refusal_leaves_the_flow_file_as_it_was() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let id = draft(&h, "Coverage", "Text.");
    record_unpublished_change_request(&app, &BUFFER, &fx, "f1", &id).unwrap();
    let before = h.root().read_text(h.root().path().join(FLOW)).unwrap();
    publish_change_request_impl(&app, &BUFFER, &fx, "f1", &id).unwrap_err();
    assert_eq!(h.root().read_text(h.root().path().join(FLOW)).unwrap(), before);
}
