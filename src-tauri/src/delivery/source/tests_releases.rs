//! The tests of the releases of the delivery milestones
//! (`DSR-delivery-source.md` DSR-FR-RRDA).

use serde_json::json;

use super::milestones::{milestones_impl, milestones_of, releases_of};
use super::*;
use crate::delivery::github::tests::fake::*;
use crate::flow_validation::model::parse_valid;

/// DSR-FR-RRDA: each milestone carries its release or `null`, and
/// `releases` names each release once, in the order of the first milestone
/// that names it, in milestone order.
#[test]
fn milestones_carry_their_release_and_the_releases_are_listed_once() {
    let body = json!({ "version": 3, "items": [
        { "id": "m1", "kind": "milestone", "name": "A", "due": "2027-03-01", "release": "R2" },
        { "id": "m2", "kind": "milestone", "name": "B", "due": "2027-01-01", "release": "R1" },
        { "id": "m3", "kind": "milestone", "name": "C", "due": "2027-02-01", "release": "R2" },
        { "id": "m4", "kind": "milestone", "name": "D" },
        { "id": "x1", "kind": "defect", "name": "X", "release": "R9" }
    ] });
    let doc = parse_valid(&body.to_string()).unwrap();
    let states = crate::flow_delivery::delivery_state(&doc, &[]);
    let out = milestones_of(&doc, &states.items);
    let got: Vec<(&str, Option<&str>)> =
        out.iter().map(|m| (m.item_id.as_str(), m.release.as_deref())).collect();
    assert_eq!(got, [("m2", Some("R1")), ("m3", Some("R2")), ("m1", Some("R2")), ("m4", None)]);
    assert_eq!(releases_of(&out), ["R1", "R2"], "a defect's release is no milestone's");
    assert!(releases_of(&[]).is_empty());
}

/// DSR-FR-RRDA: a Flow file source and a GitHub source answer the releases.
/// A GitHub milestone takes its release from its release line (GDP-FR-PHUU).
#[test]
fn each_source_answers_the_releases() {
    let h = Harness::new();
    h.write(
        "plans/delivery.flow",
        &json!({ "version": 3, "name": "Delivery", "items": [
            { "id": "m1", "kind": "milestone", "name": "Beta", "release": "R1" }
        ] })
        .to_string(),
    );
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::File { flow_id: "plans/delivery.flow".into() },
        ..DeliverySettings::default()
    });
    let file = milestones_impl(&h.handle(), false).unwrap();
    assert_eq!(file.releases, ["R1"]);
    assert_eq!(file.milestones[0].release.as_deref(), Some("R1"));

    let h = Harness::github_plan();
    h.fake.lock().milestones[0].description = "Goal.\nRelease: R7".into();
    let github = milestones_impl(&h.handle(), true).unwrap();
    assert_eq!(github.releases, ["R7"]);
    assert_eq!(github.milestones[0].release.as_deref(), Some("R7"));
    let wire = serde_json::to_value(&github).unwrap();
    assert_eq!(wire["milestones"][0]["release"], json!("R7"));
    assert_eq!(wire["releases"], json!(["R7"]));
}
