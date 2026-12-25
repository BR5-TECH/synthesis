//! The tests of `get_factory_settings` and `set_factory_settings`
//! (`FOR-factory-orchestrator.md` FOR-FR-KQRA, FOR-FR-HWEL, FOR-FR-AXZY), in a
//! mock application with a project open.

use serde_json::json;

use super::error::{ERR_FACTORY_SETTINGS_INVALID, ERR_NO_PROJECT_OPEN};
use super::settings::{get_settings_impl, set_settings_impl, FactorySettings};
use crate::delivery::github::tests::fake::Harness;
use crate::logging::{LogBuffer, LogFilter, LogLevel, BUFFER};
use crate::project_settings::factory_settings::*;

/// FOR-FR-KQRA: the settings come with defaults applied, in the wire shape of
/// the contract surface.
#[test]
fn get_returns_the_settings_with_defaults() {
    let h = Harness::new();
    let settings = get_settings_impl(&h.handle(), &BUFFER).unwrap();
    assert_eq!(
        serde_json::to_value(&settings).unwrap(),
        json!({
            "hldPaths": null,
            "components": [],
            "roles": { "planning": null, "floor": null, "reconcile": null, "architecture": null },
            "proofOfDelivery": true,
            "maintainerActs": false,
            "autonomy": "step",
            "itemAutonomy": [],
            "mergeRule": "ask"
        })
    );
}

/// FOR-FR-KQRA: a set stores the HLD files, the components, the role slots,
/// and the proof setting. The autonomy levels and the limits of the store are
/// carried through, whatever the payload holds.
#[test]
fn set_stores_the_editable_settings_and_keeps_the_rest() {
    let h = Harness::new();
    let stored = FactorySettingsRecord {
        autonomy: AutonomyLevel::Batch,
        item_autonomy: vec![ItemAutonomy { item_id: "m1".into(), level: AutonomyLevel::NextGate }],
        limits: vec![FactoryLimit {
            scope: LimitScope::Release { name: "R1".into() },
            money: Some(5.0),
            tokens: None,
        }],
        ..FactorySettingsRecord::default()
    };
    save_factory_settings_to(&h.root(), &stored).unwrap();
    let payload: FactorySettings = serde_json::from_value(json!({
        "hldPaths": ["docs/HLD.md", "app/HLD.md"],
        "components": [{ "name": "app", "path": "app" }],
        "roles": { "planning": "agent-a", "floor": null, "reconcile": null, "architecture": null },
        "proofOfDelivery": false,
        "maintainerActs": true,
        "autonomy": "next_gate",
        "milestoneAutonomy": []
    }))
    .unwrap();
    let answer = set_settings_impl(&h.handle(), &BUFFER, payload).unwrap();
    assert_eq!(answer.hld_paths.as_deref().map(<[String]>::len), Some(2));
    assert_eq!(answer.roles.planning.as_deref(), Some("agent-a"));
    assert!(!answer.proof_of_delivery);
    assert!(answer.maintainer_acts);
    assert_eq!(answer.autonomy, AutonomyLevel::Batch, "the stored level stays");
    assert_eq!(answer.item_autonomy, stored.item_autonomy);
    let record = load_factory_settings_from(&h.root()).unwrap();
    assert_eq!(record.limits, stored.limits, "the limits stay");
    assert_eq!(get_settings_impl(&h.handle(), &BUFFER).unwrap(), answer);

    // A payload with no autonomy fields reads too.
    let minimal: FactorySettings =
        serde_json::from_value(json!({ "hldPaths": null, "components": [], "roles": {} })).unwrap();
    assert!(minimal.proof_of_delivery, "the proof defaults to on");
    assert!(!minimal.maintainer_acts, "MNT-FR-RWWD: the wake-up defaults to off");
}

/// FOR-FR-KQRA, PSS-FR-YIKN: a value that is not valid refuses the set with
/// `factory_settings_invalid` and the key, and writes nothing.
#[test]
fn set_refuses_a_value_that_is_not_valid() {
    static LOG: LogBuffer = LogBuffer::new();
    let h = Harness::with_buffer(&LOG);
    let before = get_settings_impl(&h.handle(), &LOG).unwrap();
    let bad = FactorySettings {
        hld_paths: Some(vec!["docs/HLD.md".into(), "docs/HLD.md".into()]),
        ..before.clone()
    };
    let refused = set_settings_impl(&h.handle(), &LOG, bad).unwrap_err();
    assert_eq!(refused.code, ERR_FACTORY_SETTINGS_INVALID);
    assert_eq!(refused.key.as_deref(), Some(HLD_PATHS_KEY));
    let wire = serde_json::to_value(&refused).unwrap();
    assert_eq!(wire["key"], json!("hldPaths"));
    assert_eq!(get_settings_impl(&h.handle(), &LOG).unwrap(), before);
    let page = LOG
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 100)
        .unwrap();
    let refusal = page.records.iter().find(|r| r.message == "factory operation refused").unwrap();
    assert_eq!(refusal.fields.get("key"), Some(&json!("hldPaths")));
}

/// FOR-FR-AXZY: both operations refuse with `no_project_open` when no project
/// is open, and log the refusal.
#[test]
fn both_operations_refuse_without_a_project() {
    static LOG: LogBuffer = LogBuffer::new();
    let h = Harness::with_buffer(&LOG);
    h.close();
    assert_eq!(get_settings_impl(&h.handle(), &LOG).unwrap_err().code, ERR_NO_PROJECT_OPEN);
    let refused = set_settings_impl(&h.handle(), &LOG, FactorySettings::default()).unwrap_err();
    assert_eq!(refused.code, ERR_NO_PROJECT_OPEN);
    let page = LOG
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 100)
        .unwrap();
    assert_eq!(page.records.iter().filter(|r| r.message == "factory operation refused").count(), 2);
}
