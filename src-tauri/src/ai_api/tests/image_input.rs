//! The effective image input of a model (AAP-FR-VKMX, AAP-FR-ELWB) and the
//! image input a gateway declares (AAP-FR-MDLQ, AAP-FR-35).

use super::*;
use crate::project_settings::ai_image_checks::save_ai_image_check;
use tempfile::TempDir;

pub(super) const SECRET: &str = "gw-secret-ABCD1234";
pub(super) const GW: &str = "https://gw.example.com";

pub(super) fn declared(id: &str, modalities: Option<&[&str]>) -> ModelOption {
    let list = modalities.map(|m| m.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    ModelOption::new(id, id)
        .with_declared_image_input(crate::ai_shared::image_input_declared(list.as_deref()))
}

/// A Custom harness verified with `gw-a` (declares nothing), `gw-text`
/// (declares text only), and `gw-seen` (declares an image).
pub(super) fn verified_gateway() -> Harness {
    let h = harness(FakeProber::returning(&[]), FakeKeychain::new());
    h.prober.set_rich_models(vec![
        declared("gw-a", None),
        declared("gw-text", Some(&["text"])),
        declared("gw-seen", Some(&["text", "image"])),
    ]);
    verify_integration_impl(&h.store, &h.ai, "custom", GW, Some(SECRET)).unwrap();
    h
}

/// An empty project root of the test's own.
pub(super) fn project() -> (TempDir, crate::fs::RootFs) {
    let dir = TempDir::new().unwrap();
    let root = crate::fs::RootFs::for_root(dir.path());
    (dir, root)
}

pub(super) fn check(
    provider: &str,
    base_url: &str,
    model_id: &str,
    result: ImageCheckResult,
    images_enabled: bool,
) -> ModelImageCheck {
    ModelImageCheck {
        provider: provider.into(),
        base_url: base_url.into(),
        model_id: model_id.into(),
        result,
        checked_at: "2026-12-01T10:00:00Z".into(),
        images_enabled,
    }
}

/// The `accepts_image_input` the agent read path gives for `model_id`.
fn resolved(h: &Harness, root: Option<&crate::fs::RootFs>, provider: &str, model_id: &str) -> bool {
    resolve_ai_api_endpoint(&h.store, &h.ai, root, provider, model_id, None)
        .unwrap()
        .accepts_image_input
}

// AAP-FR-VKMX: a stored `supported` check with images enabled makes a model
// that the gateway declares as text-only take an image.
#[test]
fn a_supported_check_makes_a_text_only_model_take_an_image() {
    let h = verified_gateway();
    let (_dir, root) = project();
    assert!(!resolved(&h, Some(&root), "custom", "gw-text"));
    save_ai_image_check(&root, &check("custom", GW, "gw-text", ImageCheckResult::Supported, true))
        .unwrap();
    assert!(resolved(&h, Some(&root), "custom", "gw-text"));
}

// AAP-FR-VKMX, AAP-FR-HNRT: the author stops images for a model that the
// gateway itself declares as image-capable.
#[test]
fn a_supported_check_with_images_stopped_gives_false() {
    let h = verified_gateway();
    let (_dir, root) = project();
    save_ai_image_check(&root, &check("custom", GW, "gw-seen", ImageCheckResult::Supported, false))
        .unwrap();
    assert!(!resolved(&h, Some(&root), "custom", "gw-seen"));
}

// AAP-FR-VKMX: an `unsupported` check wins over the gateway declaration, and
// over a hand-edited `imagesEnabled = true`.
#[test]
fn an_unsupported_check_wins_over_the_declaration() {
    let h = verified_gateway();
    let (_dir, root) = project();
    for enabled in [false, true] {
        save_ai_image_check(
            &root,
            &check("custom", GW, "gw-seen", ImageCheckResult::Unsupported, enabled),
        )
        .unwrap();
        assert!(!resolved(&h, Some(&root), "custom", "gw-seen"), "imagesEnabled = {enabled}");
    }
}

// AAP-FR-VKMX: with no matching check the declaration decides, with no
// project and with an empty one.
#[test]
fn no_check_falls_back_to_the_declaration() {
    let h = verified_gateway();
    let (_dir, root) = project();
    for project in [None, Some(&root)] {
        assert!(resolved(&h, project, "custom", "gw-a"));
        assert!(!resolved(&h, project, "custom", "gw-text"));
        assert!(resolved(&h, project, "custom", "gw-seen"));
    }
}

// AAP-FR-VKMX: an entry that no check made holds the choice of the author, and the
// gateway still decides that a model is text-only.
#[test]
fn an_unchecked_entry_only_stops_images() {
    let h = verified_gateway();
    let (_dir, root) = project();
    for (model, enabled, expected) in
        [("gw-a", true, true), ("gw-a", false, false), ("gw-text", true, false)]
    {
        save_ai_image_check(
            &root,
            &check("custom", GW, model, ImageCheckResult::NotChecked, enabled),
        )
        .unwrap();
        assert_eq!(resolved(&h, Some(&root), "custom", model), expected, "{model} {enabled}");
    }
}

// AAP-FR-VKMX: a check matches by provider, base URL, and model id. An entry
// that differs in any of them is not used.
#[test]
fn a_check_of_another_key_is_not_used() {
    let h = verified_gateway();
    for other in [
        check(
            "custom",
            "https://other.example.com",
            "gw-seen",
            ImageCheckResult::Unsupported,
            false,
        ),
        check("custom", "https://gw.example.com/", "gw-seen", ImageCheckResult::Unsupported, false),
        check("custom", GW, "gw-other", ImageCheckResult::Unsupported, false),
        check("openrouter", GW, "gw-seen", ImageCheckResult::Unsupported, false),
    ] {
        let (_dir, root) = project();
        save_ai_image_check(&root, &other).unwrap();
        assert!(resolved(&h, Some(&root), "custom", "gw-seen"), "{other:?}");
    }
}

// AAP-FR-ELWB: a provider other than Custom keeps its declaration, also with a
// hand-written check of the same key in the project.
#[test]
fn a_check_does_not_apply_to_another_provider() {
    let h = harness(FakeProber::returning(&[]), FakeKeychain::new());
    h.prober.set_rich_models(vec![declared("m", Some(&["text", "image"]))]);
    let rec =
        verify_integration_impl(&h.store, &h.ai, "openai", "https://api.openai.com/v1", Some("k"))
            .unwrap();
    let base_url = rec.base_url.clone().expect("a verified record has a base URL");
    let (_dir, root) = project();
    save_ai_image_check(
        &root,
        &check("openai", &base_url, "m", ImageCheckResult::Unsupported, false),
    )
    .unwrap();
    assert!(resolved(&h, Some(&root), "openai", "m"));
}

// AAP-FR-VKMX, PSS-FR-KWIM: a `local.toml` that is not TOML gives the
// declaration, with no error.
#[test]
fn an_unreadable_store_gives_the_declaration() {
    let h = verified_gateway();
    let (dir, root) = project();
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    std::fs::write(dir.path().join(".synthesis/local.toml"), "not = [toml").unwrap();
    assert!(resolved(&h, Some(&root), "custom", "gw-seen"));
    assert!(!resolved(&h, Some(&root), "custom", "gw-text"));
}

// AAP-FR-VKMX: a stored check does not make a model that the gateway does not
// serve resolve.
#[test]
fn a_check_does_not_bypass_the_model_validation() {
    let h = verified_gateway();
    let (_dir, root) = project();
    save_ai_image_check(&root, &check("custom", GW, "gone", ImageCheckResult::Supported, true))
        .unwrap();
    assert_eq!(
        resolve_ai_api_endpoint(&h.store, &h.ai, Some(&root), "custom", "gone", None).unwrap_err(),
        ERR_UNKNOWN_MODEL,
    );
}

// AAP-FR-VKMX: a Custom record with no base URL has no check to match.
#[test]
fn a_record_with_no_base_url_gives_the_declaration() {
    let (_dir, root) = project();
    save_ai_image_check(&root, &check("custom", GW, "m", ImageCheckResult::Unsupported, false))
        .unwrap();
    let record = AiApiRecord { provider: "custom".into(), base_url: None, ..Default::default() };
    for declared in [false, true] {
        assert_eq!(effective_image_input(Some(&root), &record, "", "m", declared), declared);
    }
}

// AAP-FR-MDLQ, AAP-FR-35: the gateway list reads the declared input
// modalities under either spelling. A value of another shape declares
// nothing and does not make the list invalid.
#[test]
fn the_gateway_list_reads_declared_input_modalities() {
    let body = r#"{
      "object": "list",
      "data": [
        {"id": "top", "object": "model", "input_modalities": ["text", "image"]},
        {"id": "arch", "object": "model", "architecture": {"input_modalities": ["image"]}},
        {"id": "text", "object": "model", "input_modalities": ["text"]},
        {"id": "none", "object": "model"},
        {"id": "string", "object": "model", "input_modalities": "image"},
        {"id": "number", "object": "model", "input_modalities": 7},
        {"id": "empty", "object": "model", "input_modalities": []}
      ]
    }"#;
    let models = crate::ai_shared::parse_gateway_models_payload(body).expect("the list is valid");
    let seen: Vec<_> = models
        .iter()
        .map(|m| (m.id.as_str(), m.accepts_image_input, m.image_input_declared))
        .collect();
    assert_eq!(
        seen,
        vec![
            ("top", true, true),
            ("arch", true, true),
            ("text", false, true),
            ("none", true, false),
            ("string", true, false),
            ("number", true, false),
            ("empty", true, false),
        ]
    );
}

// AAP-FR-35: the Lenient and the Gateway formats read the same declaration
// from the same entries.
#[test]
fn the_lenient_and_gateway_lists_agree_on_image_input() {
    let body = r#"{
      "object": "list",
      "data": [
        {"id": "top", "object": "model", "input_modalities": ["image"]},
        {"id": "arch", "object": "model", "architecture": {"input_modalities": ["text"]}},
        {"id": "none", "object": "model"}
      ]
    }"#;
    let flags = |models: Vec<ModelOption>| -> Vec<(String, bool, bool)> {
        models.into_iter().map(|m| (m.id, m.accepts_image_input, m.image_input_declared)).collect()
    };
    let gateway = flags(crate::ai_shared::parse_gateway_models_payload(body).unwrap());
    let lenient = flags(crate::ai_shared::parse_models_payload(body).unwrap());
    assert_eq!(gateway, lenient);
}
