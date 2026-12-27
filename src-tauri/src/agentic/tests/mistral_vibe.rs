//! Mistral Vibe's one credential: the payloads, the vault, the state, the
//! models, and the launch handoff (AIC-FR-GWAX, AIC-FR-ZVLA, AIC-FR-NGOD,
//! AIC-FR-YOOD).

use super::*;

const VIBE: &str = "mistral_vibe";

fn vibe_harness() -> Harness {
    harness(
        FakeFs::with_executable(&["/usr/bin/vibe"]),
        FakeRunner::saying("/usr/bin/vibe", "vibe 3.2.9"),
        FakeKeychain::new(),
    )
}

fn config(api_key: Option<&str>) -> VerifyConfig {
    VerifyConfig {
        path: Some("/usr/bin/vibe".into()),
        api_key: api_key.map(str::to_string),
        ..Default::default()
    }
}

fn verify(h: &Harness, config: &VerifyConfig) -> Result<AgenticIntegration, String> {
    verify_integration_impl(&h.store, &h.ai, VIBE, config)
}

// AIC-FR-GWAX, AIC-FR-NGOD, AIC-FR-25, AIC-FR-29, AIC-FR-08, AIC-FR-15, AIC-FR-14: a verification stores the key and
// reports its presence and its hint; a second one keeps it; a lost key is a
// state of its own; and clearing deletes it.
#[test]
fn a_verification_stores_the_key_and_reports_no_part_of_it_but_the_hint() {
    let h = vibe_harness();
    assert_eq!(verify(&h, &config(None)).unwrap_err(), ERR_TOKEN_MISSING);

    let record = verify(&h, &config(Some(&format!("  {SAMPLE_API_KEY}\n")))).unwrap();
    assert_eq!(h.keys.get_raw(VIBE).as_deref(), Some(SAMPLE_API_KEY), "trimmed");
    assert!(record.key_required);
    assert_eq!((record.key_state, record.state), (KeyState::Set, IntegrationState::Verified));
    assert_eq!(record.masked_hint.as_deref(), Some("x4Tb"));
    assert_eq!((record.auth_mode, record.codex_auth_mode), (None, None));
    assert_eq!(record.models_origin, ModelsOrigin::Catalog);
    assert!(!serde_json::to_string(&record).unwrap().contains(SAMPLE_API_KEY));
    assert_eq!(h.runner.calls.lock().unwrap().len(), 1, "no model probe runs");

    let short = verify(&vibe_harness(), &config(Some("abc1234"))).unwrap();
    assert_eq!(
        (short.key_state, short.masked_hint),
        (KeyState::Set, None),
        "no hint of a short key"
    );

    let kept = verify(&h, &config(None)).unwrap();
    assert_eq!((kept.key_state, kept.masked_hint), (KeyState::Set, record.masked_hint));

    h.keys.delete(VIBE).unwrap();
    let lost = find(&list_integrations_impl(&h.store, &h.ai).unwrap(), VIBE).clone();
    assert_eq!(
        (lost.key_state, lost.state),
        (KeyState::Unavailable, IntegrationState::KeyUnavailable)
    );

    verify(&h, &config(Some(SAMPLE_API_KEY))).unwrap();
    clear_integration_impl(&h.store, &h.ai, VIBE).unwrap();
    assert_eq!(h.keys.get_raw(VIBE), None);
}

// AIC-FR-ZVLA: a key that is no key, a field of another vendor, and a key for
// another vendor are refused before any program runs and before any write.
#[test]
fn a_payload_of_another_shape_is_refused_before_anything_runs() {
    let key = || Some(SAMPLE_API_KEY.to_string());
    for (name, payload, error) in [
        ("a space", config(Some("two words")), ERR_TOKEN_MALFORMED),
        ("oauth", VerifyConfig { oauth_token: key(), ..config(None) }, ERR_WRONG_CONFIG_KIND),
        ("access", VerifyConfig { access_token: key(), ..config(None) }, ERR_WRONG_CONFIG_KIND),
        ("mode", VerifyConfig { auth_mode: key(), ..config(None) }, ERR_WRONG_CONFIG_KIND),
        (
            "variables",
            VerifyConfig { env_vars: Some(vec![]), ..config(None) },
            ERR_WRONG_CONFIG_KIND,
        ),
    ] {
        let h = vibe_harness();
        assert_eq!(verify(&h, &payload).unwrap_err(), error, "{name}");
        assert!(h.runner.calls.lock().unwrap().is_empty(), "{name}");
        assert_eq!(h.keys.get_raw(VIBE), None, "{name}");
    }
    let h = all_clis_harness();
    for (vendor, path) in CLI_BINARIES.iter().filter(|(vendor, _)| *vendor != VIBE) {
        let payload = VerifyConfig { api_key: key(), ..cli_config_for(vendor, path) };
        let refused = verify_integration_impl(&h.store, &h.ai, vendor, &payload);
        assert_eq!(refused.unwrap_err(), ERR_WRONG_CONFIG_KIND, "{vendor}");
    }
    assert!(!format!("{:?}", config(Some(SAMPLE_API_KEY))).contains(SAMPLE_API_KEY));
}

// AIC-FR-SFMS, AIC-FR-09, MVC-FR-EPOU: each model offers its own levels, and no selection offers
// the levels that both models have.
#[test]
fn each_model_offers_its_own_levels() {
    let descriptor = vendor_descriptor(VIBE).unwrap();
    let models = catalog_models(descriptor);
    for (model, levels) in [
        (Some("mistral-large-4-0"), vec!["low", "medium", "high"]),
        (Some("mistral-5-flash"), vec!["low", "high", "max"]),
        (None, vec!["low", "high"]),
    ] {
        let offered = offered_efforts(descriptor, &models, model);
        let ids: Vec<_> = offered.iter().map(|effort| effort.id.as_str()).collect();
        assert_eq!(ids, levels, "{model:?}");
    }
}

// AIC-FR-YOOD, AIC-FR-30, AIC-FR-31: the handoff is one masked variable, and each refusal has its
// code.
#[test]
fn the_handoff_is_the_key_in_one_masked_variable() {
    let h = vibe_harness();
    let refusal = |h: &Harness| resolve_agent_launch_credential(&h.store, &h.ai, VIBE).unwrap_err();
    assert_eq!(refusal(&h), ERR_TOKEN_MISSING);

    verify(&h, &config(Some(SAMPLE_API_KEY))).unwrap();
    let credential = resolve_agent_launch_credential(&h.store, &h.ai, VIBE).unwrap();
    assert!(!format!("{credential:?}").contains(SAMPLE_API_KEY));
    assert_eq!(credential.mode, None);
    let LaunchMaterial::Environment(variables) = credential.material else { panic!("no mount") };
    let [key] = variables.as_slice() else { panic!("one variable") };
    assert_eq!((key.name.as_str(), key.value.expose()), ("MISTRAL_API_KEY", SAMPLE_API_KEY));
    assert!(key.masked);

    h.keys.lock_it();
    assert_eq!(refusal(&h), ERR_KEYCHAIN_UNAVAILABLE);
}
