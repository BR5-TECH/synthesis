//! The refresh of the stored model lists at application start
//! (`AAP-ai-api-integrations.md` AAP-FR-EHSG).
//!
//! Each backend process runs it one time, in the background. It writes only
//! what a provider answered with: a model list with at least one model, and the
//! selections that list no longer offers. Every other result leaves the
//! registry as it was.

use tauri::{Manager, Runtime};

use super::*;
use crate::project_scope::events::emit_local;

/// AAP-FR-JOQC: the event `"ai api models changed"`.
pub const AI_API_MODELS_CHANGED: &str = "ai-api-models-changed";

/// AAP-FR-RIXF: the failure classes that no probe error gives.
const EMPTY_LIST: &str = "empty_list";
const STORE_UNAVAILABLE: &str = "store_unavailable";

/// One configured provider, as the registry held it when its refresh started.
pub(crate) struct Target {
    descriptor: &'static AiApiProvider,
    record: AiApiRecord,
    revision: u64,
}

impl Target {
    /// AAP-FR-VRPI: whether the author's configuration is still the one that
    /// this refresh started from.
    fn holds(&self, revisions: &Revisions, records: &[AiApiRecord]) -> bool {
        let provider = self.descriptor.provider;
        let started = &self.record;
        revisions.get(provider).copied().unwrap_or(0) == self.revision
            && records.iter().any(|r| {
                r.provider == provider
                    && r.base_url == started.base_url
                    && r.masked_hint == started.masked_hint
                    && r.verified_at == started.verified_at
            })
    }
}

/// What the refresh of one provider did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RefreshResult {
    /// The stored record changed.
    Replaced { models: usize, cleared: ClearedSelections },
    /// The provider answered with what the registry holds.
    Unchanged { models: usize },
    /// AAP-FR-VRPI: the author changed the provider while the refresh ran.
    Discarded,
    /// AAP-FR-RIXF: the failure class. Nothing changed.
    Failed(&'static str),
}

/// The account of one provider's refresh, for the log and the event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RefreshReport {
    pub provider: &'static str,
    pub result: RefreshResult,
    /// AAP-FR-OVDB: present where a detection ran.
    pub detection: Option<detection::DetectionReport>,
}

/// AAP-FR-YOEI: the providers that a refresh reads. It reads the registry alone,
/// so a start with no configured provider makes no keyring access.
pub(super) fn refresh_targets(
    store: &GlobalSettingsStore,
    ai: &AiApiIntegrations,
) -> Result<Vec<Target>, String> {
    let revisions = ai.write_lock.lock().map_err(|e| format!("ai api registry poisoned: {e}"))?;
    let (records, _) = store.load_ai_api_registry()?;
    Ok(records
        .into_iter()
        .filter_map(|record| {
            let descriptor = provider_descriptor(&record.provider)?;
            if state_assuming_key(&record, descriptor.key_required) != IntegrationState::Verified {
                return None;
            }
            let revision = revisions.get(descriptor.provider).copied().unwrap_or(0);
            Some(Target { descriptor, record, revision })
        })
        .collect())
}

/// AAP-FR-EHSG: refresh each configured provider on a thread of its own, so one
/// that does not answer delays no other. `report` gets each result as it lands.
pub(crate) fn refresh_model_lists(
    store: &GlobalSettingsStore,
    ai: &AiApiIntegrations,
    targets: &[Target],
    report: &(dyn Fn(RefreshReport) + Sync),
) {
    std::thread::scope(|scope| {
        for target in targets {
            scope.spawn(move || report(refresh_provider(store, ai, target)));
        }
    });
}

pub(super) fn refresh_provider(
    store: &GlobalSettingsStore,
    ai: &AiApiIntegrations,
    target: &Target,
) -> RefreshReport {
    let mut detection = None;
    let result =
        try_refresh(store, ai, target, &mut detection).unwrap_or_else(RefreshResult::Failed);
    RefreshReport { provider: target.descriptor.provider, result, detection }
}

fn try_refresh(
    store: &GlobalSettingsStore,
    ai: &AiApiIntegrations,
    target: &Target,
    detection: &mut Option<detection::DetectionReport>,
) -> Result<RefreshResult, &'static str> {
    let descriptor = target.descriptor;
    let key = ai.secrets.get(descriptor.provider).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE)?;
    // AAP-FR-VRPI: checked after the key read and before the request, so a key
    // that the author changed just now does not go to the earlier base URL.
    {
        let revisions = ai.write_lock.lock().map_err(|_| STORE_UNAVAILABLE)?;
        let (records, _) = store.load_ai_api_registry().map_err(|_| STORE_UNAVAILABLE)?;
        if !target.holds(&revisions, &records) {
            return Ok(RefreshResult::Discarded);
        }
    }
    let key = key.filter(|k| !k.is_empty()).ok_or(ERR_KEY_UNAVAILABLE)?;
    let base_url = target.record.base_url.as_deref().unwrap_or_default();
    // AAP-FR-VDHN: the probe of a verification.
    let (models, detected) =
        read_models(ai, descriptor, base_url, Some(&key)).map_err(failure_class)?;
    *detection = detected;
    // AAP-FR-IJCX: an empty list replaces nothing, and no catalog stands in.
    if models.is_empty() {
        return Err(EMPTY_LIST);
    }
    apply(store, ai, target, models)
}

/// AAP-FR-EDJX: put the new list into the record, under the registry lock.
fn apply(
    store: &GlobalSettingsStore,
    ai: &AiApiIntegrations,
    target: &Target,
    mut models: Vec<ModelOption>,
) -> Result<RefreshResult, &'static str> {
    let provider = target.descriptor.provider;
    let revisions = ai.write_lock.lock().map_err(|_| STORE_UNAVAILABLE)?;
    let (mut records, active) = store.load_ai_api_registry().map_err(|_| STORE_UNAVAILABLE)?;
    if !target.holds(&revisions, &records) {
        return Ok(RefreshResult::Discarded);
    }
    let Some(record) = records.iter_mut().find(|r| r.provider == provider) else {
        return Ok(RefreshResult::Discarded);
    };
    let before = record.clone();
    if provider == custom_limits::CUSTOM {
        keep_detected_values(&mut models, &record.models);
    }
    let count = models.len();
    let cleared = adopt_models(record, provider, models, ModelsOrigin::Probed);
    if *record == before {
        return Ok(RefreshResult::Unchanged { models: count });
    }
    store.save_ai_api_registry(records, active).map_err(|_| STORE_UNAVAILABLE)?;
    Ok(RefreshResult::Replaced { models: count, cleared })
}

/// AAP-FR-QFED: a model for which detection gave no value keeps the values that
/// the stored list holds for it.
fn keep_detected_values(models: &mut [ModelOption], stored: &[ModelOption]) {
    for model in models {
        if model.detected_context_size.is_some() || model.detected_capabilities.is_some() {
            continue;
        }
        if let Some(earlier) = stored.iter().find(|m| m.id == model.id) {
            model.detected_context_size = earlier.detected_context_size;
            model.detected_capabilities = earlier.detected_capabilities.clone();
        }
    }
}

/// AAP-FR-RIXF: the class of a failed probe. No host and no client error text.
fn failure_class(error: ProbeError) -> &'static str {
    match error {
        ProbeError::Unreachable(_) => ERR_UNREACHABLE,
        ProbeError::Rejected => ERR_REJECTED,
        ProbeError::NotExpectedKind => ERR_NOT_AN_AI_ENDPOINT,
        ProbeError::TimedOut => ERR_TIMED_OUT,
        ProbeError::TlsUntrusted(_) => ERR_TLS_UNTRUSTED,
    }
}

/// The records of one provider's refresh: its result, one record for each
/// selection that it cleared (AAP-FR-EDJX), and its detection (AAP-FR-OVDB).
pub(super) fn log_refresh<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    report: &RefreshReport,
) {
    let provider = report.provider;
    let domains = &[Domain::Ai, Domain::Remote];
    match &report.result {
        RefreshResult::Replaced { models, cleared } => {
            logging::log_info(
                sink,
                buffer,
                domains,
                "ai api models refreshed",
                log_fields! { "provider" => provider, "models" => *models },
            );
            let model = cleared.model.clone().map(|id| ("model", id));
            let reasoning =
                cleared.reasoning.as_ref().map(|c| ("reasoning", reasoning_label(Some(c))));
            for (selection, value) in model.into_iter().chain(reasoning) {
                logging::log_info(
                    sink,
                    buffer,
                    domains,
                    "ai api selection cleared by the model refresh",
                    log_fields! {
                        "provider" => provider,
                        "selection" => selection,
                        "value" => value,
                    },
                );
            }
        }
        RefreshResult::Unchanged { models } => logging::log_debug(
            sink,
            buffer,
            domains,
            "ai api model list unchanged",
            log_fields! { "provider" => provider, "models" => *models },
        ),
        RefreshResult::Discarded => logging::log_info(
            sink,
            buffer,
            domains,
            "ai api model refresh discarded",
            log_fields! { "provider" => provider },
        ),
        RefreshResult::Failed(failure) => logging::log_warn(
            sink,
            buffer,
            domains,
            "ai api model refresh failed",
            log_fields! { "provider" => provider, "failure" => *failure },
        ),
    }
    log_detection_outcome(sink, buffer, provider, report.detection.as_ref());
}

/// AAP-FR-EHSG: start the refresh of this process. It returns at once.
pub(crate) fn start_model_refresh<R: Runtime>(app: &tauri::AppHandle<R>) {
    let app = app.clone();
    std::thread::spawn(move || announce_refresh(&app));
}

/// Run the refresh over the state of `app`, log each result, and tell the
/// windows about each record that changed (AAP-FR-JOQC).
pub(super) fn announce_refresh<R: Runtime>(app: &tauri::AppHandle<R>) {
    let store = app.state::<GlobalSettingsStore>();
    let ai = app.state::<AiApiIntegrations>();
    let Ok(targets) = refresh_targets(&store, &ai) else {
        logging::log_warn(
            app,
            &logging::BUFFER,
            &[Domain::Ai],
            "ai api model refresh failed",
            log_fields! { "failure" => STORE_UNAVAILABLE },
        );
        return;
    };
    if !targets.is_empty() {
        logging::log_debug(
            app,
            &logging::BUFFER,
            &[Domain::Ai],
            "ai api model refresh started",
            log_fields! { "providers" => targets.len() },
        );
    }
    refresh_model_lists(&store, &ai, &targets, &|report| {
        log_refresh(app, &logging::BUFFER, &report);
        if matches!(report.result, RefreshResult::Replaced { .. })
            && emit_local(app, AI_API_MODELS_CHANGED, ()).is_err()
        {
            logging::log_warn(
                app,
                &logging::BUFFER,
                &[Domain::Ai],
                "the ai api models event was not sent",
                log_fields! { "provider" => report.provider },
            );
        }
    });
}
