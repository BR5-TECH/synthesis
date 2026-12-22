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
