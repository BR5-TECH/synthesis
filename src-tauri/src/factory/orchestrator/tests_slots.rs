//! The tests of the free slot (FOR-FR-HZAK), the accepted starts
//! (FOR-FR-FJZW), and `waits_for_slot` (FOR-FR-HLXI), with a fake seam.

use super::model::{AutonomyScope, ItemStatus, PauseReason};
use super::ops_control::{get_state_impl, pause_impl, resume_impl, set_autonomy_impl};
use super::ops_items::revoke_impl;
use super::start::{an_item_waits_for_a_slot, start_due, start_factory_runs_impl};
use super::store::{home, load};
use super::tests_fake::{flow_harness, FakeEffects, FLOW};
use super::tests_start_due::{ready, status};
use crate::delivery::github::tests::fake::Harness;
use crate::graduation::GraduationRunState as S;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::AutonomyLevel;

fn with_one_slot() -> (Harness, FakeEffects) {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    *fx.slots.lock().unwrap() = Some(1);
    (h, fx)
}

fn next_gate(h: &Harness, fx: &FakeEffects) {
    let level = Some(AutonomyLevel::NextGate);
    set_autonomy_impl(&h.handle(), &BUFFER, fx, AutonomyScope::Project, level).unwrap();
}

fn waits_for_slot(h: &Harness, fx: &FakeEffects, id: &str) -> bool {
    let state = get_state_impl(&h.handle(), &BUFFER, fx).unwrap();
    state.items.iter().find(|i| i.item_id == id).unwrap().waits_for_slot
}

fn accepted(h: &Harness) -> Vec<String> {
    load(&home(&h.handle()).unwrap()).unwrap().accepted_starts
}

// GRD-FR-GVUS: a drift run yields to an item that waits for
// a slot alone. FOR-FR-HZAK, FOR-FR-KOML, FOR-FR-HLXI, FOR-FR-GKWB: one slot takes the first
// item alone. The other one stays `ready` with no branch and no run, and a pass
// with no free slot does not read the base from the remote.
#[test]
fn an_item_starts_only_where_a_slot_is_free() {
    let (h, fx) = with_one_slot();
    let app = h.handle();
    assert!(!an_item_waits_for_a_slot(&app, &fx), "the author starts each item");
    next_gate(&h, &fx);
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["t1"]);
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty());
    assert_eq!(fx.calls(), ["branch t1", "change c-t1 on s-t1-1"]);
    assert_eq!(*fx.refreshes.lock().unwrap(), 1);
    assert_eq!(status(&h, &fx, "d1"), ItemStatus::Ready);
    assert!(waits_for_slot(&h, &fx, "d1") && an_item_waits_for_a_slot(&app, &fx));
    fx.set_run("run-1", S::Completed);
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["d1"]);
    assert_eq!(*fx.refreshes.lock().unwrap(), 2, "each branch comes from the newest base");
}

// FOR-FR-HZAK, FOR-FR-TXHL: a priority that changes while the items wait for a
// slot decides which one starts next.
#[test]
fn a_priority_counts_while_the_items_wait_for_a_slot() {
    let (h, fx) = with_one_slot();
    next_gate(&h, &fx);
    *fx.slots.lock().unwrap() = Some(0);
    let app = h.handle();
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty());
    let mut plan = super::tests_fake::plan_body();
    plan["items"][4]["priority"] = "high".into();
    h.write(FLOW, &plan.to_string());
    *fx.slots.lock().unwrap() = Some(1);
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["d1"], "t1 was the first one before");
}

// FOR-FR-OEMA, FOR-FR-FJZW: the author starts two items at the level `step`
// with one slot. The second start is accepted, is no decision any more, and
// starts by itself when the slot is free.
#[test]
fn a_start_past_the_slots_is_accepted_and_starts_later() {
    let (h, fx) = with_one_slot();
    let app = h.handle();
    let ids = vec!["d1".into(), "t1".into()];
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, ids, vec![]).unwrap();
    assert_eq!((result.started, result.queued), (vec!["t1".into()], vec!["d1".to_string()]));
    assert!(result.refused.is_empty());
    assert_eq!(accepted(&h), ["d1"]);
    assert!(waits_for_slot(&h, &fx, "d1"));
    let inbox = crate::factory::inbox::ops::list_impl(&app, &BUFFER, &fx).unwrap();
    assert!(!inbox.iter().any(|i| i.item_id.as_deref() == Some("d1")), "{inbox:?}");
    fx.set_run("run-1", S::Completed);
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["d1"]);
    assert!(accepted(&h).is_empty(), "the run ends the entry");
}

// FOR-FR-FJZW, FOR-FR-HLXI: a pause keeps an accepted start and shows no wait
// for a slot. A revoked approval ends it.
#[test]
fn a_pause_keeps_an_accepted_start_and_a_revoke_ends_it() {
    let (h, fx) = with_one_slot();
    *fx.slots.lock().unwrap() = Some(0);
    let app = h.handle();
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["d1".into()], vec![]).unwrap();
    *fx.slots.lock().unwrap() = None;
    pause_impl(&app, &BUFFER, &fx, PauseReason::Author).unwrap();
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty());
    assert!(!waits_for_slot(&h, &fx, "d1"));
    assert_eq!(accepted(&h), ["d1"]);
    revoke_impl(&app, &BUFFER, &fx, "d1").unwrap();
    resume_impl(&app, &BUFFER, &fx).unwrap();
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty());
    assert!(accepted(&h).is_empty());
}
