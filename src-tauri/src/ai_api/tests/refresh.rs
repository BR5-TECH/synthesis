//! The refresh of the model lists at application start
//! (`AAP-ai-api-integrations.md` AAP-FR-EHSG).

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use super::*;
use crate::ai_api::detection::{Detected, DetectionFailure, ModelDetector};
use crate::ai_api::refresh::{
    announce_refresh, log_refresh, refresh_model_lists, refresh_provider, refresh_targets,
    RefreshReport, RefreshResult, AI_API_MODELS_CHANGED,
};

const OPENAI: &str = "https://api.openai.com/v1";
const ANTHROPIC: &str = "https://api.anthropic.com/v1";
const GATEWAY: &str = "http://localhost:11434";

fn verify(h: &Harness, provider: &str, base_url: &str, key: &str) {
    verify_integration_impl(&h.store, &h.ai, provider, base_url, Some(key)).unwrap();
}

/// Run the refresh and give its reports, sorted by provider.
fn refresh(store: &GlobalSettingsStore, ai: &AiApiIntegrations) -> Vec<RefreshReport> {
    let reports = StdMutex::new(Vec::new());
    let targets = refresh_targets(store, ai).unwrap();
    refresh_model_lists(store, ai, &targets, &|report| reports.lock().unwrap().push(report));
    let mut reports = reports.into_inner().unwrap();
    reports.sort_by_key(|r| r.provider);
    reports
}

fn results(reports: &[RefreshReport]) -> Vec<(&str, RefreshResult)> {
    reports.iter().map(|r| (r.provider, r.result.clone())).collect()
}

fn record(store: &GlobalSettingsStore, provider: &str) -> AiApiRecord {
    store.load_ai_api_registry().unwrap().0.into_iter().find(|r| r.provider == provider).unwrap()
}

fn ids(record: &AiApiRecord) -> Vec<&str> {
    record.models.iter().map(|m| m.id.as_str()).collect()
}

/// Put a verification time in the past into each record, so that a write of the
/// refresh to it shows.
fn age_verifications(store: &GlobalSettingsStore) {
    let (mut records, active) = store.load_ai_api_registry().unwrap();
    for record in &mut records {
        record.verified_at = Some("2020-01-01T00:00:00Z".into());
    }
    store.save_ai_api_registry(records, active).unwrap();
}

fn replaced(models: usize) -> RefreshResult {
    RefreshResult::Replaced { models, cleared: ClearedSelections::default() }
}

// AAP-FR-YOEI: with no configured provider the refresh reads no key and sends
// no request, also where a record holds selections or limits.
#[test]
fn a_start_with_no_configured_provider_reads_no_key_and_sends_no_request() {
    let h = ok_harness();
    set_token_limit_impl(&h.store, &h.ai, "openai", TokenLimit::MaxContextSize, Some(1000))
        .unwrap();
    let reads = h.keys.reads();

    assert_eq!(refresh(&h.store, &h.ai), vec![]);

    assert_eq!(h.keys.reads(), reads);
    assert!(h.prober.calls.lock().unwrap().is_empty());
}

// AAP-FR-EHSG, AAP-FR-VDHN, AAP-FR-IJCX, AAP-FR-EDJX: each configured provider,
// active or not, takes the new list with its model data, and nothing else of its
// record changes. A second refresh finds nothing to write.
#[test]
fn each_configured_provider_takes_the_new_list_and_keeps_the_rest_of_its_record() {
    let h = ok_harness();
    verify(&h, "openai", OPENAI, "sk-openai-1111");
    // This one lists nothing, so its list starts as the bundled catalog.
    h.prober.set_models(&[]);
    verify(&h, "anthropic", ANTHROPIC, "sk-ant-2222");
    assert_eq!(record(&h.store, "anthropic").models_origin, ModelsOrigin::Catalog);
    set_active_impl(&h.store, &h.ai, "openai").unwrap();
    set_model_impl(&h.store, &h.ai, "openai", Some("gpt-5")).unwrap();
    set_turn_timeout_impl(&h.store, &h.ai, "openai", Some(60_000)).unwrap();
    age_verifications(&h.store);
    // A named provider holds no detected value, so the new list has none.
    let (mut records, active) = h.store.load_ai_api_registry().unwrap();
    for record in &mut records {
        record.models[0].detected_context_size = Some(1);
    }
    h.store.save_ai_api_registry(records, active).unwrap();
    let before = record(&h.store, "openai");
    let mut added = ModelOption::new("gpt-6", "GPT-6").with_declared_image_input(Some(false));
    added.detected_context_size = Some(400_000);
    h.prober.set_rich_models(vec![ModelOption::new("gpt-5", "GPT-5"), added.clone()]);
    h.prober.calls.lock().unwrap().clear();

    let reports = refresh(&h.store, &h.ai);

    assert_eq!(results(&reports), vec![("anthropic", replaced(2)), ("openai", replaced(2))]);
    let after = record(&h.store, "openai");
    assert_eq!(after.models[0].detected_context_size, None);
    assert_eq!(after.models[0].image_input_declared, before.models[0].image_input_declared);
    assert_eq!(after.models[1], added);
    assert_eq!(record(&h.store, "anthropic").models_origin, ModelsOrigin::Probed);
    assert_eq!(
        AiApiRecord { models: before.models.clone(), ..after },
        before,
        "the list is the only change"
    );
    assert_eq!(h.store.load_ai_api_registry().unwrap().1.as_deref(), Some("openai"));
    let mut calls = h.prober.calls.lock().unwrap().clone();
    calls.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(calls[0].0, format!("{ANTHROPIC}/models"));
    assert_eq!(calls[0].1.as_deref(), Some("sk-ant-2222"));
    assert_eq!(calls[1].1.as_deref(), Some("sk-openai-1111"));

    assert_eq!(
        results(&refresh(&h.store, &h.ai)),
        vec![
            ("anthropic", RefreshResult::Unchanged { models: 2 }),
            ("openai", RefreshResult::Unchanged { models: 2 })
        ]
    );
}

// AAP-FR-IJCX, AAP-FR-RIXF, AAP-FR-YOEI: each result that is not a list with a
// model leaves the record as it was and names its class.
#[test]
fn a_refresh_that_gets_no_list_changes_nothing_and_names_its_class() {
    let tls = crate::tls::TlsFailure {
        cause: crate::tls::TlsCause::Expired,
        host: "api.openai.com".into(),
    };
    type Break = Box<dyn Fn(&Harness)>;
    let error = |e: ProbeError| -> Break {
        Box::new(move |h| *h.prober.error.lock().unwrap() = Some(e.clone()))
    };
    let cases: Vec<(&str, Break)> = vec![
        (ERR_UNREACHABLE, error(ProbeError::Unreachable("no route".into()))),
        (ERR_TLS_UNTRUSTED, error(ProbeError::TlsUntrusted(tls))),
        (ERR_REJECTED, error(ProbeError::Rejected)),
        (ERR_TIMED_OUT, error(ProbeError::TimedOut)),
        (ERR_NOT_AN_AI_ENDPOINT, error(ProbeError::NotExpectedKind)),
        ("empty_list", Box::new(|h| h.prober.set_models(&[]))),
        (ERR_KEY_UNAVAILABLE, Box::new(|h| h.keys.wipe("openai"))),
        (ERR_KEYCHAIN_UNAVAILABLE, Box::new(|h| h.keys.lock_it())),
    ];
    // The list origin is `catalog` in the second row of each case: the endpoint
    // listed nothing at the verification.
    for (class, break_it) in cases {
        for listed in [&[("gpt-5", "GPT-5")][..], &[]] {
            let h = harness(FakeProber::returning(listed), FakeKeychain::new());
            verify(&h, "openai", OPENAI, "sk-openai-1111");
            set_model_impl(&h.store, &h.ai, "openai", Some("gpt-5")).unwrap();
            let before = record(&h.store, "openai");
            break_it(&h);
            h.prober.calls.lock().unwrap().clear();

            let reports = refresh(&h.store, &h.ai);

            assert_eq!(results(&reports), vec![("openai", RefreshResult::Failed(class))]);
            assert_eq!(record(&h.store, "openai"), before, "{class}");
            // AAP-FR-YOEI: with no readable key there is no request.
            let no_key = [ERR_KEY_UNAVAILABLE, ERR_KEYCHAIN_UNAVAILABLE].contains(&class);
            assert_eq!(h.prober.calls.lock().unwrap().is_empty(), no_key, "{class}");
        }
    }
}

// AAP-FR-EDJX, AAP-FR-12, AAP-FR-29: a selection that the new list does not
// offer is cleared, and the report names it.
#[test]
fn a_selection_that_the_new_list_does_not_offer_is_cleared() {
    let h = ok_harness();
    h.prober.set_rich_models(vec![with_ladder("a/old", &["high", "low"], None, false)]);
    verify_openrouter(&h);
    set_model_impl(&h.store, &h.ai, "openrouter", Some("a/old")).unwrap();
    let high = ReasoningChoice::Effort { effort: "high".into() };
    set_reasoning_impl(&h.store, &h.ai, "openrouter", Some(high.clone())).unwrap();

    // The model stays and stops offering the level.
    h.prober.set_rich_models(vec![with_ladder("a/old", &["low"], None, false)]);
    let reports = refresh(&h.store, &h.ai);
    let cleared = ClearedSelections { model: None, reasoning: Some(high) };
    assert_eq!(
        results(&reports),
        vec![("openrouter", RefreshResult::Replaced { models: 1, cleared })]
    );

    // The model goes.
    h.prober.set_models(&[("a/new", "New")]);
    let reports = refresh(&h.store, &h.ai);
    let cleared = ClearedSelections { model: Some("a/old".into()), reasoning: None };
    assert_eq!(
        results(&reports),
        vec![("openrouter", RefreshResult::Replaced { models: 1, cleared })]
    );
    let after = record(&h.store, "openrouter");
    assert_eq!((after.selected_model, after.selected_reasoning), (None, None));
}

/// A detector with a table that a test can change between two runs.
#[derive(Default)]
struct TableDetector(StdMutex<HashMap<String, (u64, &'static str)>>);

impl ModelDetector for Arc<TableDetector> {
    fn show(&self, _: &str, _: Option<&str>, id: &str) -> Result<Detected, DetectionFailure> {
        match self.0.lock().unwrap().get(id) {
            Some((size, capability)) => Ok(Detected {
                context_size: Some(*size),
                capabilities: Some(vec![capability.to_string()]),
            }),
            None => Err(DetectionFailure::Timeout),
        }
    }
}

// AAP-FR-VDHN, AAP-FR-QFED, AAP-FR-OVDB: a Custom refresh runs detection, and a
// model for which it gives no value keeps the stored values.
#[test]
fn a_custom_refresh_detects_and_keeps_the_values_of_a_failed_detection() {
    let detector = Arc::new(TableDetector::default());
    *detector.0.lock().unwrap() =
        HashMap::from([("a".into(), (1000, "tools")), ("b".into(), (2000, "vision"))]);
    let mut h = harness(FakeProber::returning(&[("a", "a"), ("b", "b")]), FakeKeychain::new());
    h.ai = h.ai.with_detector(Box::new(detector.clone()));
    verify(&h, "custom", GATEWAY, "secret-1111");
    *detector.0.lock().unwrap() = HashMap::from([("a".into(), (3000, "thinking"))]);

    let reports = refresh(&h.store, &h.ai);

    let detected: Vec<_> = record(&h.store, "custom")
        .models
        .into_iter()
        .map(|m| (m.detected_context_size, m.detected_capabilities))
        .collect();
    assert_eq!(
        detected,
        vec![
            (Some(3000), Some(vec!["thinking".to_string()])),
            (Some(2000), Some(vec!["vision".to_string()]))
        ]
    );
    let detection = reports[0].detection.as_ref().unwrap();
    assert_eq!((detection.sent, detection.failed), (2, 1));
}

/// Says that a probe is in, then waits to let it out.
type Gate = (Sender<()>, Receiver<()>);

/// A prober whose next probe, once armed, says that it is in and waits to be let
/// out. So a test acts while a refresh is in its request.
#[derive(Clone)]
struct GatedProber {
    inner: Arc<FakeProber>,
    gate: Arc<StdMutex<Option<Gate>>>,
}

impl EndpointProber for GatedProber {
    fn probe(&self, request: &ProbeRequest<'_>) -> Result<Vec<ModelOption>, ProbeError> {
        let answer = self.inner.probe(request);
        let gate = self.gate.lock().unwrap().take();
        if let Some((entered, release)) = gate {
            entered.send(()).unwrap();
            // The bound only stops a broken refresh from hanging the test.
            release.recv_timeout(Duration::from_secs(30)).unwrap();
        }
        answer
    }
}

/// Change the first record as a writer outside this module does.
fn edit(store: &GlobalSettingsStore, change: impl FnOnce(&mut AiApiRecord)) {
    let (mut records, active) = store.load_ai_api_registry().unwrap();
    change(&mut records[0]);
    store.save_ai_api_registry(records, active).unwrap();
}

// AAP-FR-VRPI: what the author does while the request is out wins over the
// refresh. A verification that fails changes nothing and discards nothing.
#[test]
fn the_authors_change_during_a_refresh_wins_over_its_result() {
    type Action = fn(&GlobalSettingsStore, &AiApiIntegrations, &FakeProber);
    let cases: [(&str, Action, bool, &[&str]); 8] = [
        (
            "verified again",
            |store, ai, prober| {
                prober.set_models(&[("author", "Author")]);
                verify_integration_impl(store, ai, "openai", OPENAI, None).unwrap();
            },
            true,
            &["author"],
        ),
        (
            "cleared",
            |store, ai, _| {
                clear_integration_impl(store, ai, "openai").unwrap();
            },
            true,
            &[],
        ),
        (
            "another writer changed the base URL",
            |store, _, _| edit(store, |r| r.base_url = Some("https://proxy.example/v1".into())),
            true,
            &["gpt-5"],
        ),
        (
            "another writer changed the masked hint",
            |store, _, _| edit(store, |r| r.masked_hint = Some("9999".into())),
            true,
            &["gpt-5"],
        ),
        (
            "another writer changed the verification time",
            |store, _, _| edit(store, |r| r.verified_at = Some("2020-01-01T00:00:00Z".into())),
            true,
            &["gpt-5"],
        ),
        (
            "an import replaced the key and kept each field",
            |store, ai, _| {
                drop(ai.lock_for_replace(&store.load_ai_api_registry().unwrap().0).unwrap());
            },
            true,
            &["gpt-5"],
        ),
        (
            "a setting changed",
            |store, ai, _| {
                set_turn_timeout_impl(store, ai, "openai", Some(60_000)).unwrap();
            },
            false,
            &["gpt-5", "gpt-6"],
        ),
        (
            "a verification that failed",
            |store, ai, prober| {
                *prober.error.lock().unwrap() = Some(ProbeError::Rejected);
                verify_integration_impl(store, ai, "openai", OPENAI, Some("sk-bad")).unwrap_err();
            },
            false,
            &["gpt-5", "gpt-6"],
        ),
    ];
    for (name, action, discarded, expected) in cases {
        let inner = FakeProber::returning(&[("gpt-5", "GPT-5")]);
        let gated = GatedProber { inner: inner.clone(), gate: Arc::default() };
        let store = GlobalSettingsStore::in_memory();
        let ai = AiApiIntegrations::new(Box::new(gated.clone()), Box::new(FakeKeychain::new()));
        verify_integration_impl(&store, &ai, "openai", OPENAI, Some("sk-one1111")).unwrap();
        inner.set_models(&[("gpt-5", "GPT-5"), ("gpt-6", "GPT-6")]);
        let (entered, is_in) = channel();
        let (let_out, release) = channel();
        *gated.gate.lock().unwrap() = Some((entered, release));

        let (reports, at_action) = std::thread::scope(|scope| {
            let running = scope.spawn(|| refresh(&store, &ai));
            is_in.recv_timeout(Duration::from_secs(30)).unwrap();
            action(&store, &ai, &inner);
            let at_action = store.load_ai_api_registry().unwrap().0;
            let_out.send(()).unwrap();
            (running.join().unwrap(), at_action)
        });

        assert_eq!(reports[0].result == RefreshResult::Discarded, discarded, "{name}");
        let (records, _) = store.load_ai_api_registry().unwrap();
        let models: Vec<&str> = records.iter().flat_map(ids).collect();
        assert_eq!(models, expected, "{name}");
        // The refresh writes the list and nothing else.
        for (after, earlier) in records.iter().zip(&at_action) {
            let but_models = AiApiRecord { models: earlier.models.clone(), ..after.clone() };
            assert_eq!(&but_models, earlier, "{name}");
        }
    }
}

// AAP-FR-VRPI: a key that the author changes before the request goes out is
// never sent to the earlier base URL.
#[test]
fn a_key_changed_before_the_request_is_not_sent_to_the_earlier_url() {
    let h = ok_harness();
    verify(&h, "openai", OPENAI, "sk-one1111");
    let targets = refresh_targets(&h.store, &h.ai).unwrap();
    verify(&h, "openai", "https://other.example/v1", "sk-two2222");
    h.prober.calls.lock().unwrap().clear();

    let report = refresh_provider(&h.store, &h.ai, &targets[0]);

    assert_eq!(report.result, RefreshResult::Discarded);
    assert!(h.prober.calls.lock().unwrap().is_empty());
}

// AAP-FR-JOQC: the windows hear of a changed record one time, and of a refresh
// that changes nothing not at all.
#[test]
fn a_changed_record_is_announced_and_an_unchanged_one_is_not() {
    let h = ok_harness();
    verify(&h, "openai", OPENAI, "sk-one1111");
    h.prober.set_models(&[("gpt-6", "GPT-6")]);
    let app = tauri::test::mock_app();
    let heard = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = heard.clone();
    tauri::Listener::listen_any(&app, AI_API_MODELS_CHANGED, move |_| {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    tauri::Manager::manage(&app, h.store);
    tauri::Manager::manage(&app, h.ai);

    for run in ["a changed record", "an unchanged record"] {
        announce_refresh(app.handle());
        assert_eq!(heard.load(std::sync::atomic::Ordering::SeqCst), 1, "{run}");
    }
}

/// A buffer of this test alone (see `session_logging`).
static BUFFER: crate::logging::LogBuffer = crate::logging::LogBuffer::new();

// AAP-FR-RIXF, AAP-FR-EDJX, AAP-FR-OVDB: a failure is one record with the provider and its
// class, and each cleared selection is a record of its own.
#[test]
fn a_failure_and_each_cleared_selection_are_logged() {
    let report = |result| RefreshReport { provider: "openai", result, detection: None };
    let sink = crate::logging::Unpublished;
    let detection = crate::ai_api::detection::DetectionReport {
        sent: 2,
        detected: 1,
        failed: 1,
        failures: Default::default(),
    };
    let detected = RefreshReport {
        provider: "custom",
        result: RefreshResult::Unchanged { models: 2 },
        detection: Some(detection),
    };
    log_refresh(&sink, &BUFFER, &detected);
    log_refresh(&sink, &BUFFER, &report(RefreshResult::Failed(ERR_REJECTED)));
    let cleared = ClearedSelections {
        model: Some("gpt-old".into()),
        reasoning: Some(ReasoningChoice::Effort { effort: "high".into() }),
    };
    log_refresh(&sink, &BUFFER, &report(RefreshResult::Replaced { models: 2, cleared }));

    let records = BUFFER
        .query(&crate::logging::LogFilter::default(), None, crate::logging::BUFFER_CAPACITY)
        .unwrap()
        .records;
    let named = |message: &str, field: &str| -> Vec<String> {
        records
            .iter()
            .filter(|r| r.message == message)
            .map(|r| format!("{}:{}", r.fields["provider"], r.fields[field]))
            .collect()
    };
    // AAP-FR-OVDB: a detection of the refresh is logged as one of a verification.
    assert_eq!(named("custom model detection finished", "failed"), [r#""custom":1"#]);
    assert_eq!(named("ai api model refresh failed", "failure"), [r#""openai":"rejected""#]);
    assert_eq!(
        named("ai api selection cleared by the model refresh", "value"),
        [r#""openai":"gpt-old""#, r#""openai":"effort:high""#]
    );
}
