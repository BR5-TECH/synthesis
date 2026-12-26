//! The change request of an accepted follow-up of a Factory run
//! (`RNF-run-notes-and-follow-ups.md` RNF-FR-GWOJ).

use super::tests_adapters::started_t1;

// RNF-FR-GWOJ: the draft of an accepted follow-up of a run of a task under a
// feature is recorded as an unpublished change request of that feature, once;
// a run of no Factory item records none.
#[test]
fn the_draft_of_a_factory_run_is_a_change_request_of_its_feature() {
    use crate::factory::orchestrator::store::{home, load};
    let (h, fx) = started_t1();
    let app = h.handle();
    let feature = crate::graduation::record_change_request(&app, &fx, "run-1", "draft-9");
    assert_eq!(feature.as_deref(), Some("f1"));
    let recorded = load(&home(&app).unwrap()).unwrap().unpublished;
    let pairs: Vec<_> =
        recorded.iter().map(|u| (u.feature_id.as_str(), u.draft_id.as_str())).collect();
    assert_eq!(pairs, [("f1", "draft-9")]);
    assert!(crate::graduation::record_change_request(&app, &fx, "run-x", "draft-10").is_none());
}

// FOR-FR-PASU, DIB-FR-OSKZ: a new change request of a feature whose
// tasks are all merged brings the feature back to the author. It needs an
// `active` draft, which the record above does not have.
#[test]
fn new_work_of_a_finished_feature_waits_for_its_go() {
    use crate::factory::hld::ChangeRequestRef;
    use crate::factory::inbox::model::InboxKind;
    use crate::factory::inbox::ops::list_impl;
    use crate::factory::orchestrator::model::ItemStatus;
    use crate::factory::orchestrator::ops_control::get_state_impl;
    use crate::factory::orchestrator::ops_items::{approve_impl, link_change_request_impl};
    use crate::factory::orchestrator::ops_publish::record_unpublished_change_request;
    use crate::factory::orchestrator::store::{home, update};
    use crate::logging::BUFFER;
    let (h, fx) = started_t1();
    let app = h.handle();
    let state = || get_state_impl(&app, &BUFFER, &fx).unwrap();
    let cr = ChangeRequestRef::Openspec { change: "c-t2".into() };
    link_change_request_impl(&app, &BUFFER, &fx, "t2", cr).unwrap();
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
    let made = crate::drafts::create_draft_impl(&h.root(), Some("Average"), None).unwrap();
    record_unpublished_change_request(&app, &BUFFER, &fx, "f1", &made.draft.id).unwrap();
    assert!(waits(), "the new work waits for the author");
}
