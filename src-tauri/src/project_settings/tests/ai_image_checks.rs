//! PSS-FR-KWIM: the AI image checks of the project-local store.

use super::*;
use crate::project_settings::ai_image_checks::{
    load_ai_image_checks, save_ai_image_check, set_ai_image_check_enabled, ImageCheckResult,
    ModelImageCheck,
};

fn check(base_url: &str, model_id: &str, result: ImageCheckResult) -> ModelImageCheck {
    ModelImageCheck {
        provider: "custom".into(),
        base_url: base_url.into(),
        model_id: model_id.into(),
        result,
        checked_at: "2026-12-01T10:00:00Z".into(),
        images_enabled: result == ImageCheckResult::Supported,
    }
}

fn root_of(dir: &TempDir) -> crate::fs::RootFs {
    crate::fs::RootFs::for_root(dir.path())
}

fn local_text(dir: &TempDir) -> String {
    std::fs::read_to_string(dir.path().join(".synthesis/local.toml")).unwrap()
}

fn write_local(dir: &TempDir, text: &str) {
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    std::fs::write(dir.path().join(".synthesis/local.toml"), text).unwrap();
}

// PSS-FR-KWIM: a saved check loads back, in a section named `aiImageChecks`
// with camelCase fields and a snake_case result.
#[test]
fn a_check_round_trips_under_its_own_key() {
    let dir = TempDir::new().unwrap();
    let root = root_of(&dir);
    let saved = check("https://a", "m", ImageCheckResult::Supported);
    save_ai_image_check(&root, &saved).unwrap();
    assert_eq!(load_ai_image_checks(&root), vec![saved]);
    let text = local_text(&dir);
    for expected in ["[[aiImageChecks]]", "baseUrl", "modelId", "checkedAt", "imagesEnabled"] {
        assert!(text.contains(expected), "{expected} in {text}");
    }
    assert!(text.contains("result = \"supported\""), "{text}");
}

// PSS-FR-KWIM: an entry of another shape is ignored and costs only itself; a
// section that is not a list loads as no entry.
#[test]
fn bad_entries_are_ignored() {
    let dir = TempDir::new().unwrap();
    write_local(
        &dir,
        "[[aiImageChecks]]\nprovider = \"custom\"\nbaseUrl = \"https://a\"\nmodelId = \"m\"\n\
         result = \"supported\"\ncheckedAt = \"x\"\nimagesEnabled = true\n\n\
         [[aiImageChecks]]\nprovider = \"custom\"\nbaseUrl = \"https://a\"\nmodelId = \"n\"\n\
         result = \"maybe\"\ncheckedAt = \"x\"\nimagesEnabled = true\n\n\
         [[aiImageChecks]]\nprovider = \"custom\"\nmodelId = \"o\"\n",
    );
    let loaded = load_ai_image_checks(&root_of(&dir));
    assert_eq!(loaded.iter().map(|c| c.model_id.as_str()).collect::<Vec<_>>(), vec!["m"]);

    let other = TempDir::new().unwrap();
    write_local(&other, "aiImageChecks = 5\n");
    assert!(load_ai_image_checks(&root_of(&other)).is_empty());
}

// AAP-FR-QDLE: a save replaces the entry of the same key, and keeps the
// others. The key compares as it is written.
#[test]
fn a_save_replaces_by_exact_key() {
    let dir = TempDir::new().unwrap();
    let root = root_of(&dir);
    save_ai_image_check(&root, &check("https://a", "m", ImageCheckResult::Supported)).unwrap();
    save_ai_image_check(&root, &check("https://a/", "m", ImageCheckResult::Supported)).unwrap();
    save_ai_image_check(&root, &check("https://a", "n", ImageCheckResult::Supported)).unwrap();
    save_ai_image_check(&root, &check("https://a", "m", ImageCheckResult::Unsupported)).unwrap();
    let loaded = load_ai_image_checks(&root);
    assert_eq!(loaded.len(), 3);
    let m = loaded.iter().find(|c| c.base_url == "https://a" && c.model_id == "m").unwrap();
    assert_eq!(m.result, ImageCheckResult::Unsupported);
}

// AAP-FR-HNRT: the switch changes an entry that is not `unsupported`, and makes
// one for a model that nobody checked.
#[test]
fn the_switch_does_not_change_an_unsupported_entry() {
    let dir = TempDir::new().unwrap();
    let root = root_of(&dir);
    save_ai_image_check(&root, &check("https://a", "u", ImageCheckResult::Unsupported)).unwrap();
    save_ai_image_check(&root, &check("https://a", "s", ImageCheckResult::Supported)).unwrap();
    let before = local_text(&dir);
    let set = |model: &str, enabled: bool| {
        let unchecked = check("https://a", model, ImageCheckResult::NotChecked);
        set_ai_image_check_enabled(&root, unchecked, enabled).unwrap()
    };
    assert_eq!(set("u", true), None);
    assert_eq!(local_text(&dir), before);
    for (model, result) in
        [("s", ImageCheckResult::Supported), ("new", ImageCheckResult::NotChecked)]
    {
        for enabled in [false, true, false] {
            let changed = set(model, enabled).expect("an entry");
            assert_eq!((changed.result, changed.images_enabled), (result, enabled), "{model}");
        }
        let stored = load_ai_image_checks(&root);
        assert!(!stored.iter().find(|c| c.model_id == model).unwrap().images_enabled);
    }
}

// PSS-FR-GHXF: a write of the section drops an entry of another shape, as the
// load already ignores it.
#[test]
fn a_write_drops_a_bad_entry() {
    let dir = TempDir::new().unwrap();
    write_local(&dir, "[[aiImageChecks]]\nprovider = \"custom\"\nresult = \"maybe\"\n");
    let root = root_of(&dir);
    save_ai_image_check(&root, &check("https://a", "m", ImageCheckResult::Supported)).unwrap();
    assert!(!local_text(&dir).contains("maybe"));
    assert_eq!(load_ai_image_checks(&root).len(), 1);
}
