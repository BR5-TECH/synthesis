//! The tests of a hold by the Maintainer (FOR-FR-QZJR, FOR-FR-VTAO) and of the
//! release of a hold (FOR-FR-SDCO), with a fake seam.

use super::model::{AutonomyScope, HeldBy, Hold, ItemStatus};
use super::ops_control::{get_state_impl, set_autonomy_impl};
use super::ops_holds::{hold_item_for, release_hold_impl};
use super::start::{start_due, start_factory_runs_impl};
use super::store::{home, load, update};
use super::tests_fake::{flow_harness, FakeEffects};
use super::tests_start_due::{ready, status};
use crate::delivery::github::tests::fake::Harness;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::AutonomyLevel;

fn setup() -> (Harness, FakeEffects) {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    (h, fx)
}

fn hold(h: &Harness, fx: &FakeEffects, id: &str, until: &[&str]) -> Result<(), String> {
    let until: Vec<String> = until.iter().map(|s| s.to_string()).collect();
    hold_item_for(&h.handle(), &BUFFER, fx, id, &until).map_err(|e| e.code)
}

fn merge(h: &Harness, id: &str) {
    update(&home(&h.handle()).unwrap(), |s| {
        s.task_mut(id).merged = true;
        Ok(())
    })
    .unwrap();
}

fn next_gate(h: &Harness, fx: &FakeEffects) {
    let level = Some(AutonomyLevel::NextGate);
    set_autonomy_impl(&h.handle(), &BUFFER, fx, AutonomyScope::Project, level).unwrap();
}

// FOR-FR-QZJR, FOR-FR-SDCO: the hold keeps the item from its start by itself,
// and the item names the holder.
#[test]
fn a_hold_by_the_maintainer_keeps_an_item_from_its_start() {
    let (h, fx) = setup();
    next_gate(&h, &fx);
    hold(&h, &fx, "d1", &["t1"]).unwrap();
    let state = get_state_impl(&h.handle(), &BUFFER, &fx).unwrap();
    let d1 = state.items.iter().find(|i| i.item_id == "d1").unwrap();
    assert_eq!((d1.status, d1.held_by), (ItemStatus::Held, Some(HeldBy::Maintainer)));
    assert_eq!(start_due(&h.handle(), &BUFFER, &fx).unwrap(), ["t1"]);
    merge(&h, "t1");
    assert_eq!(start_due(&h.handle(), &BUFFER, &fx).unwrap(), ["t2", "d1"]);
}

// FOR-FR-VTAO: at the level `step` the end of the hold starts nothing, because
// the author did not start the item.
#[test]
fn the_end_of_a_hold_by_the_maintainer_starts_nothing_by_itself() {
    let (h, fx) = setup();
    hold(&h, &fx, "d1", &["t1"]).unwrap();
    merge(&h, "t1");
    assert!(start_due(&h.handle(), &BUFFER, &fx).unwrap().is_empty());
    assert_eq!(status(&h, &fx, "d1"), ItemStatus::Ready);
    assert!(load(&home(&h.handle()).unwrap()).unwrap().holds.is_empty());
}

// FOR-FR-QZJR: a hold that is not possible is refused and stores nothing.
#[test]
fn a_hold_that_is_not_possible_is_refused() {
    let (h, fx) = setup();
    merge(&h, "t2");
    for (name, item, until, code) in [
        ("an unknown item", "zz", &["t1"][..], "unknown_item"),
        ("a feature", "f1", &["d1"], "unknown_item"),
        ("an unknown target", "d1", &["zz"], "unknown_item"),
        ("no target", "d1", &[], "unknown_item"),
        ("a finished target", "d1", &["t2"], "hold_cycle"),
        ("itself", "d1", &["d1"], "hold_cycle"),
        ("a merged item", "t2", &["d1"], "merged"),
    ] {
        assert_eq!(hold(&h, &fx, item, until), Err(code.to_string()), "{name}");
    }
    assert!(load(&home(&h.handle()).unwrap()).unwrap().holds.is_empty());
}

// FOR-FR-QZJR: `t2` waits on `t1` by an edge, and a hold counts as a wait too,
// so no hold makes two items wait for each other.
#[test]
fn a_hold_makes_no_circle_with_an_edge_or_another_hold() {
    let (h, fx) = setup();
    assert_eq!(hold(&h, &fx, "t1", &["t2"]), Err("hold_cycle".into()), "the edge");
    hold(&h, &fx, "d1", &["t2"]).unwrap();
    assert_eq!(hold(&h, &fx, "t1", &["d1"]), Err("hold_cycle".into()), "the hold, then the edge");
    assert_eq!(hold(&h, &fx, "d1", &["t1"]), Err("held".into()), "it is held already");
}

// FOR-FR-SDCO: the release of a hold by the Maintainer makes the item `ready`.
// The release of a hold of the author starts it, as the end of that hold does.
#[test]
fn a_release_ends_a_hold_as_its_end_would() {
    let (h, fx) = setup();
    let app = h.handle();
    hold(&h, &fx, "d1", &["t1"]).unwrap();
    release_hold_impl(&app, &BUFFER, &fx, "d1").unwrap();
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty());
    assert_eq!(status(&h, &fx, "d1"), ItemStatus::Ready);
    // A caller cannot store a hold of the author as one by the Maintainer.
    let given = Hold { item_id: "d1".into(), until: vec!["t1".into()], by: HeldBy::Maintainer };
    start_factory_runs_impl(&app, &BUFFER, &fx, vec![], vec![given]).unwrap();
    release_hold_impl(&app, &BUFFER, &fx, "d1").unwrap();
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["d1"]);
    let again = release_hold_impl(&app, &BUFFER, &fx, "d1").unwrap_err();
    assert_eq!(again.code, "not_held");
}
