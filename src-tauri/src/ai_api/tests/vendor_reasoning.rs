//! AAP-FR-24, AAP-FR-25, AAP-FR-HTRQ: the reasoning that `anthropic` and `openai` models declare.

use super::*;
use crate::ai_api::vendor_reasoning::catalog_reasoning;

fn efforts(list: &[&str]) -> Option<Vec<String>> {
    Some(list.iter().map(|e| e.to_string()).collect())
}

fn read_models(provider: &str, stored: Vec<ModelOption>) -> Vec<ModelOption> {
    let mut record = AiApiRecord::empty(provider);
    record.models = stored;
    catalogs_from(&[record])
        .into_iter()
        .find(|c| c.provider == provider)
        .expect("the provider has a catalogue")
        .models
}

fn verified(provider: &str, base: &str, ids: &[&str]) -> Harness {
    let models: Vec<(&str, &str)> = ids.iter().map(|id| (*id, *id)).collect();
    let h = harness(FakeProber::returning(&models), FakeKeychain::new());
    verify_integration_impl(&h.store, &h.ai, provider, base, Some("sk-key-1234")).unwrap();
    h
}

// Tripwires for the data of the framework catalog. They name the models that this
// application bundles, so a change of the catalog data fails here and nowhere else.
#[test]
fn bundled_models_declare_the_levels_order_default_and_off_of_their_catalog_entry() {
    let opus = catalog_reasoning("anthropic", "claude-opus-5-5").expect("declares reasoning");
    assert_eq!(opus.supported_efforts, efforts(&["low", "medium", "high", "xhigh", "max"]));
    assert_eq!(opus.default_effort.as_deref(), Some("medium"));
    assert_eq!(opus.default_enabled, None);
    assert!(opus.mandatory, "this entry cannot turn reasoning off");

    let sonnet = catalog_reasoning("anthropic", "claude-sonnet-5-5").unwrap();
    assert!(!sonnet.mandatory, "this entry can turn reasoning off");
    assert_eq!(sonnet.default_effort.as_deref(), Some("high"));

    let gpt5 = catalog_reasoning("openai", "gpt-5").unwrap();
    assert!(gpt5.mandatory);
    assert_eq!(gpt5.supported_efforts, efforts(&["minimal", "low", "medium", "high"]));
    assert_eq!(gpt5.default_effort, None, "an entry with no default gives null");

    assert!(!catalog_reasoning("openai", "gpt-5.1").unwrap().mandatory);
}

// AAP-FR-HTRQ: a model that takes a thinking budget and no effort level declares
// no reasoning, so the editor renders no row for it.
#[test]
fn a_model_without_effort_levels_declares_no_reasoning() {
    assert_eq!(catalog_reasoning("anthropic", "claude-haiku-4-5"), None);
}

// AAP-FR-HTRQ: a model that the framework catalog does not list declares the
// fixed descriptor of its provider.
#[test]
fn a_model_without_a_catalog_entry_declares_the_fixed_descriptor() {
    let anthropic = catalog_reasoning("anthropic", "not-a-listed-model").unwrap();
    assert!(!anthropic.mandatory);
    assert_eq!(anthropic.supported_efforts, efforts(&["low", "medium", "high"]));
    assert_eq!((anthropic.default_enabled, anthropic.default_effort), (None, None));
    let openai = catalog_reasoning("openai", "not-a-listed-model").unwrap();
    assert!(openai.mandatory);
    assert_eq!(openai.supported_efforts, efforts(&["low", "medium", "high"]));
}

// AAP-FR-HTRQ: a dated snapshot id takes the entry of the longest listed id
// before its `-20`, as the framework looks the model up when it writes a request.
#[test]
fn a_dated_snapshot_id_takes_the_descriptor_of_its_listed_id() {
    assert_eq!(catalog_reasoning("anthropic", "claude-haiku-4-5-20251001"), None);
    assert_eq!(
        catalog_reasoning("anthropic", "claude-opus-5-5-20260101"),
        catalog_reasoning("anthropic", "claude-opus-5-5"),
    );
    assert_eq!(
        catalog_reasoning("openai", "gpt-5-2025-08-07"),
        catalog_reasoning("openai", "gpt-5")
    );
}

// AAP-FR-25, AAP-FR-HTRQ: the descriptor is given where callers read the list,
// whatever the stored list reports, so a probe that reported reasoning of its own
// does not change it, and a model with no levels reads as none.
#[test]
fn the_read_list_carries_the_descriptor_whatever_the_stored_list_reports() {
    let foreign = ModelReasoning {
        mandatory: true,
        default_enabled: Some(true),
        supported_efforts: efforts(&["x"]),
        default_effort: Some("x".into()),
    };
    let stored = vec![
        ModelOption::new("claude-opus-5-5", "Opus").with_reasoning(Some(foreign.clone())),
        ModelOption::new("claude-haiku-4-5", "Haiku").with_reasoning(Some(foreign)),
    ];
    let models = read_models("anthropic", stored);
    assert_eq!(models[0].reasoning, catalog_reasoning("anthropic", "claude-opus-5-5"));
    assert_eq!(models[1].reasoning, None);
}

// AAP-FR-25: `openrouter` keeps what its probe reports and gains nothing.
#[test]
fn openrouter_models_keep_the_reasoning_their_probe_reported() {
    let reported = ModelReasoning {
        mandatory: false,
        supported_efforts: efforts(&["high"]),
        ..Default::default()
    };
    let models = read_models(
        "openrouter",
        vec![
            ModelOption::new("a/model", "A"),
            ModelOption::new("b/model", "B").with_reasoning(Some(reported.clone())),
        ],
    );
    assert_eq!(models[0].reasoning, None);
    assert_eq!(models[1].reasoning, Some(reported));
}

// AAP-FR-24, AAP-FR-25: the stored list of a bundled catalogue holds no reasoning,
// and the shipped catalogues carry none either.
#[test]
fn the_bundled_catalogues_carry_no_reasoning_of_their_own() {
    for descriptor in PROVIDERS {
        assert!(
            catalog_models(descriptor).iter().all(|m| m.reasoning.is_none()),
            "{}",
            descriptor.provider
        );
    }
}

// AAP-FR-27, AAP-FR-HTRQ: a choice is checked against the descriptor of the
// selected model, with each of the four refusals.
#[test]
fn a_reasoning_choice_is_checked_against_the_catalog_descriptor() {
    let h = verified(
        "anthropic",
        "https://api.anthropic.com/v1",
        &["claude-opus-5-5", "claude-haiku-4-5", "claude-sonnet-5-5"],
    );
    let effort = |e: &str| ReasoningChoice::Effort { effort: e.into() };
    let set = |c: ReasoningChoice| set_reasoning_impl(&h.store, &h.ai, "anthropic", Some(c));

    set_model_impl(&h.store, &h.ai, "anthropic", Some("claude-haiku-4-5")).unwrap();
    assert_eq!(set(effort("high")).unwrap_err(), ERR_REASONING_UNSUPPORTED);

    set_model_impl(&h.store, &h.ai, "anthropic", Some("claude-opus-5-5")).unwrap();
    assert_eq!(set(effort("minimal")).unwrap_err(), ERR_UNKNOWN_EFFORT);
    assert_eq!(set(ReasoningChoice::Off).unwrap_err(), ERR_REASONING_MANDATORY);
    assert_eq!(set(effort("high")).unwrap().selected_reasoning, Some(effort("high")));

    set_model_impl(&h.store, &h.ai, "anthropic", Some("claude-sonnet-5-5")).unwrap();
    assert_eq!(set(ReasoningChoice::Off).unwrap().selected_reasoning, Some(ReasoningChoice::Off));
}

// AAP-FR-29, AAP-FR-HTRQ: a stored choice survives a new verification when the
// model still offers it, and is cleared when the model changes to one that
// cannot honour it.
#[test]
fn a_stored_choice_survives_verification_and_falls_away_with_an_unfit_model() {
    let base = "https://api.anthropic.com/v1";
    let h = verified("anthropic", base, &["claude-opus-5-5", "claude-haiku-4-5"]);
    let high = ReasoningChoice::Effort { effort: "high".into() };
    set_model_impl(&h.store, &h.ai, "anthropic", Some("claude-opus-5-5")).unwrap();
    set_reasoning_impl(&h.store, &h.ai, "anthropic", Some(high.clone())).unwrap();

    let again =
        verify_integration_impl(&h.store, &h.ai, "anthropic", base, Some("sk-key-1234")).unwrap();
    assert_eq!(again.selected_reasoning, Some(high));

    let changed = set_model_impl(&h.store, &h.ai, "anthropic", Some("claude-haiku-4-5")).unwrap();
    assert_eq!(changed.selected_reasoning, None);
}
