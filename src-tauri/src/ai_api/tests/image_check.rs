//! The image check of a Custom model: the call, the result it stores, the
//! list, the Send images switch, and the log record (AAP-FR-PWSH, AAP-FR-OFTU,
//! AAP-FR-QDLE, AAP-FR-SGXV, AAP-FR-ZCOB, AAP-FR-HNRT, AAP-FR-MUKS).

use super::image_input::{check, declared, project, verified_gateway, GW, SECRET};
use super::*;
use crate::agent_conversations::{
    class, AgentRequest, CallFailure, CompletionSeam, ModelReply, FAIL_EMPTY_REPLY,
    FAIL_INVALID_REQUEST, FAIL_INVALID_RESPONSE, FAIL_OUTPUT_LIMIT, FAIL_REFUSED_REQUEST,
    FAIL_REJECTED, FAIL_TIMED_OUT, FAIL_TLS_UNTRUSTED, IMAGE_CHECK_PNG, IMAGE_CHECK_PROMPT,
};
use crate::project_settings::ai_image_checks::{load_ai_image_checks, save_ai_image_check};
use crate::project_settings::ERR_LOCAL_STORE_UNREADABLE;
use std::time::Duration;

type Seen = (AgentRequest, Vec<rig::completion::Message>, AiApiCall, Duration);

/// A completion seam that answers with one fixed outcome and records every
/// call it gets.
struct ProbeSeam {
    outcome: Result<ModelReply, CallFailure>,
    seen: StdMutex<Vec<Seen>>,
}

impl ProbeSeam {
    fn answering() -> Self {
        Self::with(Ok(ModelReply { text: "OK".into(), ..Default::default() }))
    }
    fn status(status: u16) -> Self {
        Self::with(Err(status_failure(status)))
    }
    fn with(outcome: Result<ModelReply, CallFailure>) -> Self {
        Self { outcome, seen: StdMutex::new(Vec::new()) }
    }
    fn calls(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
    fn only(&self) -> Seen {
        let seen = self.seen.lock().unwrap();
        assert_eq!(seen.len(), 1, "one call");
        seen[0].clone()
    }
}

impl CompletionSeam for ProbeSeam {
    fn complete(
        &self,
        request: &AgentRequest,
        exchange: &[rig::completion::Message],
        endpoint: &AiApiCall,
        timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        self.seen.lock().unwrap().push((
            request.clone(),
            exchange.to_vec(),
            endpoint.clone(),
            timeout,
        ));
        self.outcome.clone()
    }
}

fn status_failure(status: u16) -> CallFailure {
    CallFailure {
        status: Some(status),
        ..CallFailure::new(FAIL_INVALID_REQUEST, class::HTTP_STATUS)
    }
}

fn run(
    h: &Harness,
    root: Option<&crate::fs::RootFs>,
    seam: &ProbeSeam,
    provider: &str,
    model: &str,
) -> ImageCheckRun {
    check_model_images_impl(&h.store, &h.ai, root, seam, provider, model)
}

fn local_text(dir: &tempfile::TempDir) -> Option<String> {
    std::fs::read_to_string(dir.path().join(".synthesis/local.toml")).ok()
}

fn write_local(dir: &tempfile::TempDir, text: &str) {
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    std::fs::write(dir.path().join(".synthesis/local.toml"), text).unwrap();
}

/// Change the stored Custom record in place.
fn edit_custom(h: &Harness, edit: impl FnOnce(&mut AiApiRecord)) {
    let (mut records, active) = h.store.load_ai_api_registry().unwrap();
    edit(records.iter_mut().find(|r| r.provider == "custom").unwrap());
    h.store.save_ai_api_registry(records, active).unwrap();
}

// -- classify_image_check ------------------------------------------------

// AAP-FR-QDLE: an answer means `supported`.
#[test]
fn an_answer_is_supported() {
    assert_eq!(classify_image_check(&Ok(())), Ok(ImageCheckResult::Supported));
}

// AAP-FR-QDLE: the four statuses with which an endpoint refuses the image mean
// `unsupported`, whatever failure kind the call gave them.
#[test]
fn an_image_refusal_status_is_unsupported() {
    for status in [400, 413, 415, 422] {
        assert_eq!(
            classify_image_check(&Err(status_failure(status))),
            Ok(ImageCheckResult::Unsupported),
            "{status}"
        );
    }
    let rejected_kind =
        CallFailure { status: Some(400), ..CallFailure::new(FAIL_REJECTED, class::AUTH) };
    assert_eq!(classify_image_check(&Err(rejected_kind)), Ok(ImageCheckResult::Unsupported));
}

// AAP-FR-SGXV: 401 and 403 are `rejected`; every other status is
// `check_failed`.
#[test]
fn other_statuses_are_typed_errors() {
    for status in [401, 403] {
        assert_eq!(
            classify_image_check(&Err(status_failure(status))),
            Err(ERR_REJECTED.to_string())
        );
    }
    for status in [399, 404, 429, 500, 503] {
        assert_eq!(
            classify_image_check(&Err(status_failure(status))),
            Err(ERR_CHECK_FAILED.to_string()),
            "{status}"
        );
    }
}

// AAP-FR-SGXV: a failure with no status gives the error of its kind.
#[test]
fn a_failure_with_no_status_gives_its_kind() {
    let cases = [
        (CallFailure::unreachable(class::CONNECT), ERR_UNREACHABLE.to_string()),
        (CallFailure::new(FAIL_TIMED_OUT, class::PROVIDER_TIMEOUT), ERR_TIMED_OUT.to_string()),
        (CallFailure::new(FAIL_REJECTED, class::AUTH), ERR_REJECTED.to_string()),
        (CallFailure::new(FAIL_TLS_UNTRUSTED, class::TLS), FAIL_TLS_UNTRUSTED.to_string()),
        (CallFailure::new(FAIL_EMPTY_REPLY, class::EMPTY_REPLY), ERR_CHECK_FAILED.to_string()),
        (CallFailure::new(FAIL_INVALID_RESPONSE, class::TRANSPORT_OTHER), ERR_CHECK_FAILED.into()),
        (CallFailure::new(FAIL_REFUSED_REQUEST, class::TRANSPORT_OTHER), ERR_CHECK_FAILED.into()),
        (CallFailure::new(FAIL_OUTPUT_LIMIT, class::TRANSPORT_OTHER), ERR_CHECK_FAILED.into()),
    ];
    for (failure, expected) in cases {
        let kind = failure.failure;
        assert_eq!(classify_image_check(&Err(failure)), Err(expected), "{kind}");
    }
    let tls = crate::tls::TlsFailure::new("gw.example.com", crate::tls::TlsCause::UnknownIssuer);
    let wire = tls.wire();
    assert!(wire.starts_with("tls_untrusted:"), "{wire}");
    assert_eq!(classify_image_check(&Err(CallFailure::tls_untrusted(tls))), Err(wire));
}

// -- check_model_images_impl --------------------------------------------

// AAP-FR-PWSH, AAP-FR-QDLE, AAP-FR-VKMX: an answer stores `supported` with
// images enabled, and the agent read path then takes an image.
#[test]
fn an_answer_stores_supported() {
    let h = verified_gateway();
    let (_dir, root) = project();
    let seam = ProbeSeam::answering();
    let ran = run(&h, Some(&root), &seam, "custom", "gw-a");
    assert_eq!(ran.status, None);
    let stored = ran.outcome.unwrap();
    assert_eq!(
        (stored.provider.as_str(), stored.base_url.as_str(), stored.model_id.as_str()),
        ("custom", GW, "gw-a")
    );
    assert_eq!(stored.result, ImageCheckResult::Supported);
    assert!(stored.images_enabled);
    let at = &stored.checked_at;
    assert!(at.len() == 20 && at.ends_with('Z') && at.as_bytes()[10] == b'T', "{at}");
    assert_eq!(load_ai_image_checks(&root), vec![stored]);
    let endpoint =
        resolve_ai_api_endpoint(&h.store, &h.ai, Some(&root), "custom", "gw-a", None).unwrap();
    assert!(endpoint.accepts_image_input);
}

// AAP-FR-QDLE: a 400 stores `unsupported` with images stopped.
#[test]
fn an_image_refusal_stores_unsupported() {
    let h = verified_gateway();
    let (_dir, root) = project();
    let ran = run(&h, Some(&root), &ProbeSeam::status(400), "custom", "gw-seen");
    assert_eq!(ran.status, Some(400));
    let stored = ran.outcome.unwrap();
    assert_eq!(stored.result, ImageCheckResult::Unsupported);
    assert!(!stored.images_enabled);
    assert_eq!(load_ai_image_checks(&root), vec![stored]);
}

// AAP-FR-QDLE: a reply that the framework reports as refused, or that is
// empty, is still an answer to a request with an image in it.
#[test]
fn a_refused_or_empty_answer_is_still_supported() {
    let h = verified_gateway();
    for reply in [ModelReply { refused: true, ..Default::default() }, ModelReply::default()] {
        let (_dir, root) = project();
        let ran = run(&h, Some(&root), &ProbeSeam::with(Ok(reply)), "custom", "gw-a");
        assert_eq!(ran.outcome.unwrap().result, ImageCheckResult::Supported);
    }
}

// AAP-FR-SGXV: a failure that says nothing about images stores nothing and
// keeps an earlier result.
#[test]
fn other_failures_store_nothing() {
    let h = verified_gateway();
    let cases = [
        (Err(status_failure(401)), ERR_REJECTED, Some(401)),
        (Err(status_failure(500)), ERR_CHECK_FAILED, Some(500)),
        (Err(CallFailure::unreachable(class::DNS)), ERR_UNREACHABLE, None),
        (Err(CallFailure::new(FAIL_TIMED_OUT, class::PROVIDER_TIMEOUT)), ERR_TIMED_OUT, None),
    ];
    for (outcome, error, status) in cases {
        for earlier in [false, true] {
            let (dir, root) = project();
            if earlier {
                run(&h, Some(&root), &ProbeSeam::answering(), "custom", "gw-a").outcome.unwrap();
            }
            let before = local_text(&dir);
            let ran = run(&h, Some(&root), &ProbeSeam::with(outcome.clone()), "custom", "gw-a");
            assert_eq!(ran.outcome.unwrap_err(), error);
            assert_eq!(ran.status, status, "{error}");
            assert_eq!(local_text(&dir), before, "{error}, earlier result: {earlier}");
        }
    }
}

// AAP-FR-QDLE: a new check replaces the result of the same key, and resets
// the switch that the author set on the old one.
#[test]
fn a_new_check_replaces_the_old_result() {
    let h = verified_gateway();
    let (_dir, root) = project();
    run(&h, Some(&root), &ProbeSeam::answering(), "custom", "gw-a").outcome.unwrap();
    run(&h, Some(&root), &ProbeSeam::status(415), "custom", "gw-a").outcome.unwrap();
    let stored = load_ai_image_checks(&root);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].result, ImageCheckResult::Unsupported);

    run(&h, Some(&root), &ProbeSeam::answering(), "custom", "gw-a").outcome.unwrap();
    set_model_images_enabled_impl(&h.store, Some(&root), "custom", "gw-a", false).unwrap();
    run(&h, Some(&root), &ProbeSeam::answering(), "custom", "gw-a").outcome.unwrap();
    let stored = load_ai_image_checks(&root);
    assert_eq!(stored.len(), 1);
    assert!(stored[0].images_enabled);
}

// AAP-FR-QDLE: each model and each base URL has a result of its own.
#[test]
fn results_are_kept_per_model_and_base_url() {
    let h = verified_gateway();
    let (_dir, root) = project();
    run(&h, Some(&root), &ProbeSeam::answering(), "custom", "gw-a").outcome.unwrap();
    run(&h, Some(&root), &ProbeSeam::status(400), "custom", "gw-text").outcome.unwrap();
    verify_integration_impl(&h.store, &h.ai, "custom", "https://other.example.com", None).unwrap();
    run(&h, Some(&root), &ProbeSeam::status(400), "custom", "gw-a").outcome.unwrap();
    let mut keys: Vec<_> = load_ai_image_checks(&root)
        .into_iter()
        .map(|c| (c.base_url, c.model_id, c.result))
        .collect();
    keys.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    assert_eq!(
        keys,
        vec![
            (GW.to_string(), "gw-a".to_string(), ImageCheckResult::Supported),
            (GW.to_string(), "gw-text".to_string(), ImageCheckResult::Unsupported),
            ("https://other.example.com".into(), "gw-a".into(), ImageCheckResult::Unsupported),
        ]
    );
}

// AAP-FR-OFTU: no reasoning, 16 output tokens, and 60 s, whatever the stored
// record says. No tool is offered.
#[test]
fn the_call_has_its_own_limits() {
    let h = verified_gateway();
    edit_custom(&h, |r| {
        r.selected_reasoning = Some(ReasoningChoice::Effort { effort: "high".into() });
        r.max_output_tokens = Some(4096);
        r.turn_timeout_ms = Some(900_000);
    });
    let (_dir, root) = project();
    let seam = ProbeSeam::answering();
    run(&h, Some(&root), &seam, "custom", "gw-a").outcome.unwrap();
    let (request, _, endpoint, timeout) = seam.only();
    assert_eq!(endpoint.reasoning, None);
    assert_eq!(endpoint.max_output_tokens, Some(16));
    assert_eq!(timeout, Duration::from_secs(60));
    assert!(request.tools.is_empty() && request.native_tools.is_empty());
}

// AAP-FR-OFTU, AAP-FR-PWSH: the call carries the text and the 1×1 PNG, also
// for a model that declares no image input.
#[test]
fn the_call_carries_the_text_and_the_image() {
    use rig::completion::message::{DocumentSourceKind, ImageMediaType, UserContent};
    let h = verified_gateway();
    let (_dir, root) = project();
    let seam = ProbeSeam::answering();
    run(&h, Some(&root), &seam, "custom", "gw-a").outcome.unwrap();
    let (_, exchange, _, _) = seam.only();
    assert_eq!(exchange.len(), 1);
    let rig::completion::Message::User { content } = &exchange[0] else {
        panic!("a user message");
    };
    // The prompt in the tag scaffolding of the adapter, the image, and the end
    // of the scaffolding. Nothing else.
    let parts: Vec<String> = content
        .iter()
        .map(|c| match c {
            UserContent::Text(t) => format!("text:{}", t.text),
            UserContent::Image(image) => {
                assert_eq!(image.data, DocumentSourceKind::Base64(IMAGE_CHECK_PNG.into()));
                assert_eq!(image.media_type, Some(ImageMediaType::PNG));
                "image".to_string()
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        parts,
        vec![
            format!("text:<current_comment>\n{IMAGE_CHECK_PROMPT}\n"),
            "image".to_string(),
            "text:\n</current_comment>".to_string(),
        ]
    );
}

// AAP-FR-PWSH: the call uses the key and the base URL of AAP-FR-34.
#[test]
fn the_call_uses_the_stored_key_and_base_url() {
    let h = verified_gateway();
    let (_dir, root) = project();
    let seam = ProbeSeam::answering();
    run(&h, Some(&root), &seam, "custom", "gw-a").outcome.unwrap();
    let (_, _, endpoint, _) = seam.only();
    assert_eq!(endpoint.api_key.as_deref(), Some(SECRET));
    assert_eq!(endpoint.base_url, GW);
    assert_eq!(endpoint.model_id.as_deref(), Some("gw-a"));
}

// AAP-FR-PWSH: each refusal comes before the call, and stores nothing.
#[test]
fn refusals_make_no_call_and_store_nothing() {
    let h = verified_gateway();
    verify_integration_impl(&h.store, &h.ai, "openai", "https://api.openai.com/v1", Some("k"))
        .unwrap();
    let (dir, root) = project();
    let refuse = |h: &Harness, root: Option<&crate::fs::RootFs>, provider: &str, model: &str| {
        let seam = ProbeSeam::answering();
        let ran = run(h, root, &seam, provider, model);
        assert_eq!(seam.calls(), 0, "{provider}/{model}");
        assert_eq!(ran.status, None);
        ran.outcome.unwrap_err()
    };
    for provider in ["openai", "openrouter", "anthropic", "bogus"] {
        assert_eq!(refuse(&h, Some(&root), provider, "gw-a"), ERR_IMAGE_CHECK_UNSUPPORTED);
    }
    assert_eq!(refuse(&h, None, "custom", "gw-a"), ERR_NO_PROJECT_OPEN);
    // The provider is refused first, also with no open project.
    assert_eq!(refuse(&h, None, "openai", "gw-a"), ERR_IMAGE_CHECK_UNSUPPORTED);
    assert_eq!(refuse(&h, Some(&root), "custom", "missing"), ERR_UNKNOWN_MODEL);

    let unverified = harness(FakeProber::returning(&[]), FakeKeychain::new());
    // The refusal of AAP-FR-34 for a provider with no record, as it is.
    assert_eq!(
        refuse(&unverified, Some(&root), "custom", "gw-a"),
        resolve_ai_api_endpoint(&unverified.store, &unverified.ai, None, "custom", "gw-a", None)
            .unwrap_err()
    );

    h.keys.wipe("custom");
    assert_eq!(refuse(&h, Some(&root), "custom", "gw-a"), ERR_KEY_UNAVAILABLE);
    let locked = verified_gateway();
    locked.keys.lock_it();
    assert_eq!(refuse(&locked, Some(&root), "custom", "gw-a"), ERR_KEYCHAIN_UNAVAILABLE);
    assert_eq!(local_text(&dir), None, "nothing was written");
}

// AAP-FR-PWSH, PSS-FR-ZYDN: an unreadable `local.toml` refuses the save and
// stays as it is.
#[test]
fn an_unreadable_store_refuses_the_result() {
    let h = verified_gateway();
    let (dir, root) = project();
    write_local(&dir, "not = [toml");
    let seam = ProbeSeam::answering();
    let ran = run(&h, Some(&root), &seam, "custom", "gw-a");
    assert_eq!(seam.calls(), 1);
    assert_eq!(ran.outcome.unwrap_err(), ERR_LOCAL_STORE_UNREADABLE);
    assert_eq!(local_text(&dir).as_deref(), Some("not = [toml"));
}

// -- list_model_image_checks_impl ---------------------------------------

// AAP-FR-ZCOB: the list holds the Custom results of the current base URL only.
#[test]
fn the_list_holds_the_current_base_url_only() {
    let h = verified_gateway();
    let (_dir, root) = project();
    for entry in [
        check("custom", GW, "gw-a", ImageCheckResult::Supported, true),
        check("custom", GW, "gw-text", ImageCheckResult::Unsupported, false),
        check("custom", "https://old.example.com", "gw-a", ImageCheckResult::Supported, true),
        check("openrouter", GW, "gw-a", ImageCheckResult::Supported, true),
    ] {
        save_ai_image_check(&root, &entry).unwrap();
    }
    let listed = list_model_image_checks_impl(&h.store, Some(&root), "custom").unwrap();
    let models: Vec<_> =
        listed.iter().map(|c| (c.base_url.as_str(), c.model_id.as_str())).collect();
    assert_eq!(models, vec![(GW, "gw-a"), (GW, "gw-text")]);
}

// AAP-FR-ZCOB: no project is refused; another provider, an unconfigured
// Custom provider, and an empty store give an empty list.
#[test]
fn the_list_refusal_and_empty_cases() {
    let h = verified_gateway();
    for provider in ["custom", "openai"] {
        assert_eq!(
            list_model_image_checks_impl(&h.store, None, provider).unwrap_err(),
            ERR_NO_PROJECT_OPEN
        );
    }
    let (_dir, root) = project();
    assert!(list_model_image_checks_impl(&h.store, Some(&root), "custom").unwrap().is_empty());
    save_ai_image_check(&root, &check("openai", GW, "m", ImageCheckResult::Supported, true))
        .unwrap();
    assert!(list_model_image_checks_impl(&h.store, Some(&root), "openai").unwrap().is_empty());
    let fresh = harness(FakeProber::returning(&[]), FakeKeychain::new());
    save_ai_image_check(&root, &check("custom", GW, "gw-a", ImageCheckResult::Supported, true))
        .unwrap();
    assert!(list_model_image_checks_impl(&fresh.store, Some(&root), "custom").unwrap().is_empty());
}

// AAP-FR-ZCOB: Verify and Clear remove no result. Another base URL hides the
// results of the old one until the author verifies it again.
#[test]
fn verify_and_clear_keep_the_results() {
    let h = verified_gateway();
    let (_dir, root) = project();
    run(&h, Some(&root), &ProbeSeam::answering(), "custom", "gw-a").outcome.unwrap();
    let listed = || list_model_image_checks_impl(&h.store, Some(&root), "custom").unwrap().len();

    h.prober.set_rich_models(vec![declared("gw-text", Some(&["text"]))]);
    verify_integration_impl(&h.store, &h.ai, "custom", GW, None).unwrap();
    assert_eq!(listed(), 1, "a list that drops the model keeps its result");

    verify_integration_impl(&h.store, &h.ai, "custom", "https://other.example.com", None).unwrap();
    assert_eq!(listed(), 0);
    verify_integration_impl(&h.store, &h.ai, "custom", GW, None).unwrap();
    assert_eq!(listed(), 1);

    clear_integration_impl(&h.store, &h.ai, "custom").unwrap();
    assert_eq!(listed(), 0);
    assert_eq!(load_ai_image_checks(&root).len(), 1, "clear keeps the stored result");
    verify_integration_impl(&h.store, &h.ai, "custom", GW, Some(SECRET)).unwrap();
    assert_eq!(listed(), 1);
}

// AAP-FR-ZCOB, PSS-FR-KWIM: an entry of another shape is not listed.
#[test]
fn the_list_skips_a_bad_entry() {
    let h = verified_gateway();
    let (dir, root) = project();
    write_local(
        &dir,
        &format!(
            "[[aiImageChecks]]\nprovider = \"custom\"\nbaseUrl = \"{GW}\"\nmodelId = \"gw-a\"\n\
             result = \"supported\"\ncheckedAt = \"x\"\nimagesEnabled = true\n\n\
             [[aiImageChecks]]\nprovider = \"custom\"\nbaseUrl = \"{GW}\"\nmodelId = \"gw-b\"\n\
             result = \"maybe\"\ncheckedAt = \"x\"\nimagesEnabled = true\n"
        ),
    );
    let listed = list_model_image_checks_impl(&h.store, Some(&root), "custom").unwrap();
    assert_eq!(listed.iter().map(|c| c.model_id.as_str()).collect::<Vec<_>>(), vec!["gw-a"]);
}

// -- set_model_images_enabled_impl --------------------------------------

// AAP-FR-HNRT, AAP-FR-VKMX: the switch of a `supported` result persists and
// decides the agent read path. Other results do not change.
#[test]
fn the_switch_stops_and_allows_images() {
    let h = verified_gateway();
    let (_dir, root) = project();
    run(&h, Some(&root), &ProbeSeam::answering(), "custom", "gw-a").outcome.unwrap();
    run(&h, Some(&root), &ProbeSeam::status(400), "custom", "gw-text").outcome.unwrap();
    let other = load_ai_image_checks(&root).into_iter().find(|c| c.model_id == "gw-text");
    let accepts = || {
        resolve_ai_api_endpoint(&h.store, &h.ai, Some(&root), "custom", "gw-a", None)
            .unwrap()
            .accepts_image_input
    };

    let off = set_model_images_enabled_impl(&h.store, Some(&root), "custom", "gw-a", false);
    assert!(!off.unwrap().images_enabled);
    assert!(!accepts());
    let on = set_model_images_enabled_impl(&h.store, Some(&root), "custom", "gw-a", true);
    assert!(on.unwrap().images_enabled);
    assert!(accepts());
    assert_eq!(load_ai_image_checks(&root).into_iter().find(|c| c.model_id == "gw-text"), other);
}

// AAP-FR-HNRT: a model that refuses images, a provider with no base URL, and another
// provider refuse the switch, and nothing is written.
#[test]
fn the_switch_needs_a_model_that_does_not_refuse() {
    let h = verified_gateway();
    let (dir, root) = project();
    run(&h, Some(&root), &ProbeSeam::status(422), "custom", "gw-text").outcome.unwrap();
    let before = local_text(&dir);
    let set = |provider: &str, model: &str| {
        set_model_images_enabled_impl(&h.store, Some(&root), provider, model, true).unwrap_err()
    };
    assert_eq!(set("custom", "gw-text"), ERR_IMAGE_CHECK_MISSING, "unsupported");
    assert_eq!(set("openai", "gw-a"), ERR_IMAGE_CHECK_MISSING, "another provider");
    assert_eq!(local_text(&dir), before);

    let fresh = harness(FakeProber::returning(&[]), FakeKeychain::new());
    assert_eq!(
        set_model_images_enabled_impl(&fresh.store, Some(&root), "custom", "gw-a", true)
            .unwrap_err(),
        ERR_IMAGE_CHECK_MISSING
    );
}

// AAP-FR-HNRT: no project and an unreadable store refuse the switch.
#[test]
fn the_switch_refusals() {
    let h = verified_gateway();
    assert_eq!(
        set_model_images_enabled_impl(&h.store, None, "custom", "gw-a", true).unwrap_err(),
        ERR_NO_PROJECT_OPEN
    );
    let (dir, root) = project();
    write_local(&dir, "not = [toml");
    assert_eq!(
        set_model_images_enabled_impl(&h.store, Some(&root), "custom", "gw-a", true).unwrap_err(),
        ERR_LOCAL_STORE_UNREADABLE
    );
    assert_eq!(local_text(&dir).as_deref(), Some("not = [toml"));
}

// AAP-FR-HNRT, AAP-FR-VKMX: the author stops images for a model that nobody checked.
#[test]
fn the_switch_stops_images_for_an_unchecked_model() {
    let h = verified_gateway();
    let (_dir, root) = project();
    for enabled in [false, true] {
        let set = set_model_images_enabled_impl(&h.store, Some(&root), "custom", "gw-a", enabled)
            .unwrap();
        assert_eq!((set.result, set.images_enabled), (ImageCheckResult::NotChecked, enabled));
        let endpoint =
            resolve_ai_api_endpoint(&h.store, &h.ai, Some(&root), "custom", "gw-a", None).unwrap();
        assert_eq!(endpoint.accepts_image_input, enabled);
    }
}

// AAP-FR-EPOL, AAP-FR-VKMX: a refusal of a Custom model stands in the project, and a new
// check takes it back. A refusal of another model, or with no project, is known until
// the application ends, and applies to that model alone.
#[test]
fn a_noted_refusal_turns_images_off_for_the_model() {
    let h = verified_gateway();
    let (_dir, root) = project();
    let accepts = |project: Option<&crate::fs::RootFs>, model: &str| {
        resolve_ai_api_endpoint(&h.store, &h.ai, project, "custom", model, None)
            .unwrap()
            .accepts_image_input
    };
    note_image_refusal(Some(&root), "custom", GW, "gw-a");
    assert!(!accepts(Some(&root), "gw-a"));
    assert!(accepts(None, "gw-a") && accepts(Some(&root), "gw-seen"));
    let stored = load_ai_image_checks(&root);
    assert_eq!((stored.len(), stored[0].result), (1, ImageCheckResult::Unsupported));

    note_image_refusal(None, "custom", GW, "gw-a");
    assert!(!accepts(None, "gw-a"));
    run(&h, Some(&root), &ProbeSeam::answering(), "custom", "gw-a").outcome.unwrap();
    assert!(accepts(Some(&root), "gw-a") && accepts(None, "gw-a"));

    let record = AiApiRecord { provider: "openai".into(), ..Default::default() };
    let effective = |model| effective_image_input(Some(&root), &record, "https://o", model, true);
    note_image_refusal(Some(&root), "openai", "https://o", "m");
    assert!(!effective("m") && effective("other"));
    assert_eq!(load_ai_image_checks(&root).len(), 1, "no entry of another provider");
}
// -- log_image_check ----------------------------------------------------

#[derive(Clone)]
struct NullSink;

impl crate::logging::LogSink for NullSink {
    fn publish(&self, _state: &crate::logging::BufferState) {}
}

/// A buffer of these tests' own; `logging::BUFFER` is cleared by other tests.
static TEST_BUFFER: crate::logging::LogBuffer = crate::logging::LogBuffer::new();

fn record_for(model: &str) -> crate::logging::LogRecord {
    TEST_BUFFER
        .query(&crate::logging::LogFilter::default(), None, crate::logging::BUFFER_CAPACITY)
        .unwrap()
        .records
        .into_iter()
        .rev()
        .find(|r| {
            r.message == "ai api image check"
                && r.fields.get("model") == Some(&serde_json::json!(model))
        })
        .unwrap_or_else(|| panic!("no record for {model}"))
}

fn logged(h: &Harness, root: &crate::fs::RootFs, seam: &ProbeSeam, model: &str) {
    let ran = run(h, Some(root), seam, "custom", model);
    log_image_check(&NullSink, &TEST_BUFFER, "custom", model, &ran, 12);
}

// AAP-FR-MUKS: the record of each outcome holds the provider, the model, the
// duration, and the result or the error, with the status where one came back.
#[test]
fn the_record_holds_the_outcome() {
    use crate::logging::LogLevel;
    let h = harness(FakeProber::returning(&[]), FakeKeychain::new());
    h.prober.set_rich_models(vec![
        declared("log-ok", None),
        declared("log-400", None),
        declared("log-500", None),
        declared("log-down", None),
    ]);
    verify_integration_impl(&h.store, &h.ai, "custom", GW, Some(SECRET)).unwrap();
    let (_dir, root) = project();
    logged(&h, &root, &ProbeSeam::answering(), "log-ok");
    logged(&h, &root, &ProbeSeam::status(400), "log-400");
    logged(&h, &root, &ProbeSeam::status(500), "log-500");
    logged(&h, &root, &ProbeSeam::with(Err(CallFailure::unreachable(class::DNS))), "log-down");
    let refused = run(&h, Some(&root), &ProbeSeam::answering(), "openai", "log-refused");
    log_image_check(&NullSink, &TEST_BUFFER, "openai", "log-refused", &refused, 3);

    let ok = record_for("log-ok");
    assert_eq!(ok.level, LogLevel::Info);
    assert_eq!(ok.fields["provider"], "custom");
    assert_eq!(ok.fields["durationMs"], 12, "the duration it was given");
    assert_eq!(ok.fields["result"], "supported");
    assert!(!ok.fields.contains_key("status"));

    let unsupported = record_for("log-400");
    assert_eq!(unsupported.level, LogLevel::Info);
    assert_eq!(
        (unsupported.fields["status"].clone(), unsupported.fields["result"].clone()),
        (serde_json::json!(400), serde_json::json!("unsupported"))
    );

    let failed = record_for("log-500");
    assert_eq!(failed.level, LogLevel::Warn);
    assert_eq!(failed.fields["error"], ERR_CHECK_FAILED);
    assert_eq!(failed.fields["status"], 500);
    assert!(!failed.fields.contains_key("result"));

    let down = record_for("log-down");
    assert_eq!(down.fields["error"], ERR_UNREACHABLE);
    assert!(!down.fields.contains_key("status"));

    let before_call = record_for("log-refused");
    assert_eq!(before_call.level, LogLevel::Warn);
    assert_eq!(before_call.fields["provider"], "openai");
    assert_eq!(before_call.fields["error"], ERR_IMAGE_CHECK_UNSUPPORTED);
    assert!(!before_call.fields.contains_key("status"));
}

// AAP-FR-MUKS: no record holds the key, the base URL path, the image, the
// prompt, or the answer.
#[test]
fn the_record_holds_no_secret_or_content() {
    let h = harness(FakeProber::returning(&[]), FakeKeychain::new());
    h.prober.set_rich_models(vec![declared("leak-check", None)]);
    verify_integration_impl(
        &h.store,
        &h.ai,
        "custom",
        "https://gw.example.com/team-x",
        Some(SECRET),
    )
    .unwrap();
    let (_dir, root) = project();
    let answer = "the-answer-text-QWERTY";
    let seam = ProbeSeam::with(Ok(ModelReply { text: answer.into(), ..Default::default() }));
    logged(&h, &root, &seam, "leak-check");
    let text = serde_json::to_string(&record_for("leak-check")).unwrap();
    for absent in [SECRET, "team-x", IMAGE_CHECK_PNG, IMAGE_CHECK_PROMPT, answer] {
        assert!(!text.contains(absent), "{absent} in {text}");
    }
}
