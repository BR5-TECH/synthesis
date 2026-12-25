//! The Factory settings (PSS-FR-MOQI, PSS-FR-YIKN, PSS-FR-BDKK, PSS-FR-GIIE,
//! PSS-FR-IAOY, PSS-FR-PSOP).
//!
//! One part of `../tests/mod.rs`, which holds the fixtures these run against.

use super::*;
use crate::project_settings::factory_settings::*;

fn fresh() -> (TempDir, crate::fs::RootFs) {
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    let root = crate::fs::RootFs::for_root(dir.path());
    (dir, root)
}

fn project_toml(dir: &TempDir) -> String {
    std::fs::read_to_string(dir.path().join(".synthesis/project.toml")).unwrap()
}

fn write_toml(dir: &TempDir, text: &str) {
    std::fs::write(dir.path().join(".synthesis/project.toml"), text).unwrap();
}

fn shelved(item_id: &str, until: Option<&str>) -> ShelfEntry {
    ShelfEntry {
        target: ShelfTarget::Item { item_id: item_id.into() },
        note: None,
        until: until.map(str::to_string),
        at: "2026-12-25T00:00:00Z".into(),
    }
}

fn custom() -> FactorySettingsRecord {
    FactorySettingsRecord {
        autonomy: AutonomyLevel::Batch,
        item_autonomy: vec![ItemAutonomy { item_id: "m1".into(), level: AutonomyLevel::NextGate }],
        merge_rule: MergeRule::WhenGreen,
        feature_merge_rules: vec![FeatureMergeRule { item_id: "f1".into(), rule: MergeRule::Ask }],
        shelf: vec![
            ShelfEntry {
                target: ShelfTarget::Item { item_id: "f2".into() },
                note: Some("after the API".into()),
                until: Some("2027-02-01".into()),
                at: "2026-12-25T00:00:00Z".into(),
            },
            ShelfEntry {
                target: ShelfTarget::HldFeature { feature_id: "A-2".into() },
                note: None,
                until: None,
                at: "2026-12-25T00:00:00Z".into(),
            },
        ],
        focus: Some(Focus { text: "Ship the API".into(), item_ids: vec!["f1".into()] }),
        hld_paths: Some(vec!["docs/HLD.md".into(), "app/HLD.md".into()]),
        components: vec![Component { name: "app".into(), path: "app/".into() }],
        roles: RoleSlots { planning: Some("planner".into()), ..RoleSlots::default() },
        limits: vec![
            FactoryLimit {
                scope: LimitScope::Milestone { item_id: "m1".into() },
                money: Some(12.5),
                tokens: None,
            },
            FactoryLimit {
                scope: LimitScope::Release { name: "R1".into() },
                money: None,
                tokens: Some(1_000_000),
            },
        ],
        proof_of_delivery: false,
        maintainer_acts: true,
    }
}

/// PSS-FR-GIIE: an unset store reads as the defaults: `step`, no milestone
/// level, no component, no limit, unset HLD paths and role slots, and the
/// proof on.
#[test]
fn an_unset_factory_store_reads_as_the_defaults() {
    let (_dir, root) = fresh();
    let record = load_factory_settings_from(&root).unwrap();
    assert_eq!(record, FactorySettingsRecord::default());
    assert_eq!(record.autonomy, AutonomyLevel::Step);
    assert!(record.item_autonomy.is_empty() && record.components.is_empty());
    assert!(record.limits.is_empty() && record.hld_paths.is_none());
    assert_eq!(record.roles, RoleSlots::default());
    assert!(record.proof_of_delivery);
    assert!(!record.maintainer_acts, "the Maintainer acts only where the author says so");
}

/// PSS-FR-MOQI: the settings round-trip in the `factory` table of the
/// project-public store, and nothing goes to the project-local store.
#[test]
fn the_factory_settings_round_trip_in_their_own_table() {
    let (dir, root) = fresh();
    save_factory_settings_to(&root, &custom()).unwrap();
    assert_eq!(load_factory_settings_from(&root).unwrap(), custom());
    let text = project_toml(&dir);
    let written: toml::Table = text.parse().unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(written.keys().collect::<Vec<_>>(), vec!["factory"], "{text}");
    assert_eq!(written["factory"]["autonomy"].as_str(), Some("batch"));
    assert_eq!(written["factory"]["hldPaths"][1].as_str(), Some("app/HLD.md"));
    assert_eq!(written["factory"]["limits"][0]["scope"]["kind"].as_str(), Some("milestone"));
    assert!(!dir.path().join(".synthesis/local.toml").exists());

    // Unset HLD paths are an absent key, and an empty list stays empty.
    let unset = FactorySettingsRecord { hld_paths: None, ..custom() };
    save_factory_settings_to(&root, &unset).unwrap();
    assert!(!project_toml(&dir).contains("hldPaths"));
    assert_eq!(load_factory_settings_from(&root).unwrap().hld_paths, None);
    let empty = FactorySettingsRecord { hld_paths: Some(Vec::new()), ..custom() };
    save_factory_settings_to(&root, &empty).unwrap();
    assert_eq!(load_factory_settings_from(&root).unwrap().hld_paths, Some(Vec::new()));
}

/// PSS-FR-YIKN, PSS-FR-BDKK: a save is refused whole with the key of the value
/// that is not valid, and writes nothing. A milestone level that names an empty
/// item id is one of them.
#[test]
fn a_save_with_a_value_that_is_not_valid_is_refused_whole() {
    let (dir, root) = fresh();
    write_toml(&dir, "lineEndings = \"crlf\"\n");
    let cases: Vec<(FactorySettingsRecord, &str)> = vec![
        (FactorySettingsRecord { hld_paths: Some(vec!["".into()]), ..custom() }, HLD_PATHS_KEY),
        (
            FactorySettingsRecord { hld_paths: Some(vec!["/etc/HLD.md".into()]), ..custom() },
            HLD_PATHS_KEY,
        ),
        (
            FactorySettingsRecord { hld_paths: Some(vec!["../x/HLD.md".into()]), ..custom() },
            HLD_PATHS_KEY,
        ),
        (
            FactorySettingsRecord {
                hld_paths: Some(vec!["a.md".into(), "a.md".into()]),
                ..custom()
            },
            HLD_PATHS_KEY,
        ),
        (
            FactorySettingsRecord {
                components: vec![Component { name: " ".into(), path: "app".into() }],
                ..custom()
            },
            COMPONENTS_KEY,
        ),
        (
            FactorySettingsRecord {
                components: vec![
                    Component { name: "app".into(), path: "app".into() },
                    Component { name: "app".into(), path: "lib".into() },
                ],
                ..custom()
            },
            COMPONENTS_KEY,
        ),
        (
            FactorySettingsRecord {
                components: vec![Component { name: "app".into(), path: "a/../../b".into() }],
                ..custom()
            },
            COMPONENTS_KEY,
        ),
        (
            FactorySettingsRecord {
                limits: vec![FactoryLimit {
                    scope: LimitScope::Release { name: "R1".into() },
                    money: Some(0.0),
                    tokens: None,
                }],
                ..custom()
            },
            LIMITS_KEY,
        ),
        (
            FactorySettingsRecord {
                limits: vec![FactoryLimit {
                    scope: LimitScope::Release { name: "R1".into() },
                    money: None,
                    tokens: None,
                }],
                ..custom()
            },
            LIMITS_KEY,
        ),
        (
            FactorySettingsRecord {
                item_autonomy: vec![ItemAutonomy {
                    item_id: "  ".into(),
                    level: AutonomyLevel::Batch,
                }],
                ..custom()
            },
            "itemAutonomy",
        ),
        (
            FactorySettingsRecord {
                item_autonomy: vec![ItemAutonomy {
                    item_id: "".into(),
                    level: AutonomyLevel::Step,
                }],
                ..custom()
            },
            ITEM_AUTONOMY_KEY,
        ),
        (
            FactorySettingsRecord {
                feature_merge_rules: vec![FeatureMergeRule {
                    item_id: " ".into(),
                    rule: MergeRule::Ask,
                }],
                ..custom()
            },
            FEATURE_MERGE_RULES_KEY,
        ),
        (FactorySettingsRecord { shelf: vec![shelved("", None)], ..custom() }, SHELF_KEY),
        (
            FactorySettingsRecord { shelf: vec![shelved("f1", Some("2027-02-30"))], ..custom() },
            SHELF_KEY,
        ),
        (
            FactorySettingsRecord {
                focus: Some(Focus { text: "x".repeat(501), item_ids: Vec::new() }),
                ..custom()
            },
            FOCUS_KEY,
        ),
    ];
    for (record, key) in cases {
        match save_factory_settings_to(&root, &record) {
            Err(FactorySaveError::Invalid(refusal)) => assert_eq!(refusal.key, key, "{record:?}"),
            other => panic!("{record:?} was not refused: {other:?}"),
        }
        assert_eq!(project_toml(&dir), "lineEndings = \"crlf\"\n", "nothing is written");
    }
}

/// PSS-FR-FEPC: the milestone levels of an older version read as item levels.
/// An item level of the same item wins, and the next write stores the item
/// levels alone.
#[test]
fn old_milestone_levels_read_as_item_levels() {
    let (dir, root) = fresh();
    write_toml(
        &dir,
        "[factory]\nitemAutonomy = [{ itemId = \"m1\", level = \"next_gate\" }]\n\
         milestoneAutonomy = [{ itemId = \"m1\", level = \"batch\" }, { itemId = \"m2\", level = \"batch\" }]\n",
    );
    let record = load_factory_settings_from(&root).unwrap();
    let levels: Vec<_> =
        record.item_autonomy.iter().map(|l| (l.item_id.as_str(), l.level)).collect();
    assert_eq!(levels, [("m1", AutonomyLevel::NextGate), ("m2", AutonomyLevel::Batch)]);
    save_factory_settings_to(&root, &record).unwrap();
    assert!(!project_toml(&dir).contains("milestoneAutonomy"));
    assert_eq!(load_factory_settings_from(&root).unwrap(), record);
}

/// SPL-FR-OPOU: the limit rules that a save checks.
#[test]
fn a_limit_needs_a_scope_and_a_positive_value() {
    let limit = |money: Option<f64>, tokens: Option<u64>| FactoryLimit {
        scope: LimitScope::Milestone { item_id: "m1".into() },
        money,
        tokens,
    };
    assert_eq!(limit_error(&limit(Some(1.0), None)), None);
    assert_eq!(limit_error(&limit(None, Some(1))), None);
    assert_eq!(limit_error(&limit(Some(1.0), Some(5))), None);
    assert_eq!(limit_error(&limit(None, None)), Some(ERR_LIMIT_INVALID));
    assert_eq!(limit_error(&limit(Some(-1.0), None)), Some(ERR_LIMIT_INVALID));
    assert_eq!(limit_error(&limit(Some(f64::NAN), None)), Some(ERR_LIMIT_INVALID));
    assert_eq!(limit_error(&limit(None, Some(0))), Some(ERR_LIMIT_INVALID));
    let unnamed = FactoryLimit {
        scope: LimitScope::Release { name: "".into() },
        money: Some(1.0),
        tokens: None,
    };
    assert_eq!(limit_error(&unnamed), Some(ERR_LIMIT_SCOPE_UNSUPPORTED));
}

/// PSS-FR-IAOY: a stored value that is not valid reads as its default, an
/// entry of a list that is not valid is dropped, and the next write drops
/// what the read repaired.
#[test]
fn an_invalid_factory_value_reads_as_its_default() {
    let (dir, root) = fresh();
    write_toml(
        &dir,
        "[factory]\nautonomy = \"turbo\"\nhldPaths = [\"docs/HLD.md\", \"/abs.md\"]\n\
         proofOfDelivery = \"yes\"\n\
         maintainerActs = \"yes\"\n\
         milestoneAutonomy = [{ itemId = \"m1\", level = \"batch\" }, { itemId = \"m2\", level = \"fast\" }, \
         { level = \"step\" }, { itemId = \"m1\", level = \"step\" }]\n\
         components = [{ name = \"app\", path = \"app\" }, { name = \"\", path = \"x\" }, \
         { name = \"bad\", path = \"/x\" }, { name = \"app\", path = \"lib\" }]\n\
         limits = [{ scope = { kind = \"release\", name = \"R1\" }, tokens = 10 }, \
         { scope = { kind = \"project\" }, money = 5.0 }, \
         { scope = { kind = \"milestone\", itemId = \"m1\" }, money = -1.0 }, \
         { scope = { kind = \"milestone\", itemId = \"m2\" }, money = 3 }]\n\
         mergeRule = \"always\"\n\
         featureMergeRules = [{ itemId = \"f1\", rule = \"when_green\" }, { itemId = \"f2\", rule = \"x\" }]\n\
         shelf = [{ itemId = \"t1\", until = \"soon\" }, { note = \"names nothing\" }]\n\
         focus = { itemIds = [\"t1\"] }\n\
         [factory.roles]\nplanning = \"agent-a\"\nfloor = 7\nreconcile = \"  \"\n",
    );
    let record = load_factory_settings_from(&root).unwrap();
    assert_eq!(record.autonomy, AutonomyLevel::Step);
    assert_eq!(record.hld_paths, None, "one bad path makes the value its default");
    assert!(record.proof_of_delivery);
    assert!(!record.maintainer_acts, "the Maintainer acts only where the author says so");
    assert_eq!(
        record.item_autonomy,
        [ItemAutonomy { item_id: "m1".into(), level: AutonomyLevel::Batch }]
    );
    assert_eq!(record.components, [Component { name: "app".into(), path: "app".into() }]);
    assert_eq!(record.limits.len(), 2);
    assert_eq!(record.merge_rule, MergeRule::Ask, "an unknown rule never merges");
    assert_eq!(
        record.feature_merge_rules,
        [FeatureMergeRule { item_id: "f1".into(), rule: MergeRule::WhenGreen }]
    );
    assert_eq!(record.shelf.len(), 1, "an entry with a bad date stays on the shelf");
    assert_eq!((record.shelf[0].target.id(), &record.shelf[0].until), ("t1", &None));
    assert_eq!(record.focus, None, "a focus with no text is unset");
    assert_eq!(record.limits[0].tokens, Some(10));
    assert_eq!(record.limits[1].money, Some(3.0), "an integer amount reads as money");
    assert_eq!(
        record.roles,
        RoleSlots { planning: Some("agent-a".into()), ..RoleSlots::default() }
    );

    save_factory_settings_to(&root, &record).unwrap();
    let text = project_toml(&dir);
    assert!(
        !text.contains("turbo") && !text.contains("/abs.md") && !text.contains("bad"),
        "{text}"
    );
    assert_eq!(load_factory_settings_from(&root).unwrap(), record);

    write_toml(&dir, "factory = 7\n");
    assert_eq!(load_factory_settings_from(&root).unwrap(), FactorySettingsRecord::default());
    write_toml(&dir, "[factory]\nhldPaths = [\"a.md\", \"a.md\"]\n");
    assert_eq!(load_factory_settings_from(&root).unwrap().hld_paths, None, "a repeat");
}

/// PSS-FR-PSOP: a write of the Factory settings carries every other section
/// through, and a write of another section carries the Factory settings
/// through.
#[test]
fn the_factory_settings_and_other_sections_carry_each_other_through() {
    let (dir, root) = fresh();
    write_toml(&dir, "lineEndings = \"crlf\"\n\n[plugins]\nenabled = [\"git-pr\"]\n");
    let delivery = crate::delivery::settings::DeliverySettings {
        source: crate::delivery::settings::DeliverySourceChoice::Github,
        ..Default::default()
    };
    save_delivery_settings_to(&root, &delivery).unwrap();
    save_factory_settings_to(&root, &custom()).unwrap();
    assert_eq!(load_delivery_settings_from(&root).unwrap(), delivery);
    let text = project_toml(&dir);
    assert!(text.contains("git-pr") && text.contains("crlf"), "{text}");

    save_delivery_settings_to(&root, &Default::default()).unwrap();
    let mut config = load_project_config_from(&root).unwrap();
    config.line_endings = LineEndings::Lf;
    save_project_config_to(&root, config).unwrap();
    assert_eq!(load_factory_settings_from(&root).unwrap(), custom());
}

/// PSS-FR-10: a malformed project-public file is refused on read and on
/// write, and a write does not overwrite it.
#[test]
fn a_malformed_store_refuses_the_factory_settings() {
    let (dir, root) = fresh();
    write_toml(&dir, "not = [valid");
    assert_eq!(load_factory_settings_from(&root), Err(ERR_MALFORMED_PROJECT_CONFIG.to_string()));
    assert!(matches!(save_factory_settings_to(&root, &custom()), Err(FactorySaveError::Store(_))));
    assert_eq!(project_toml(&dir), "not = [valid");
}
