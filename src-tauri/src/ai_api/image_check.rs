//! The image check of a Custom model (AAP-FR-VKMX, AAP-FR-ELWB, AAP-FR-PWSH,
//! AAP-FR-OFTU, AAP-FR-QDLE, AAP-FR-SGXV, AAP-FR-ZCOB, AAP-FR-HNRT,
//! AAP-FR-MUKS).
//!
//! A Custom gateway often lists its models with no input modalities, so the
//! author checks a model against the real endpoint. The result is kept per
//! project in the project-local store (PSS-FR-KWIM), keyed by the provider, the
//! normalised base URL, and the model id.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use super::*;
use crate::agent_conversations::{
    self as conversations, CallFailure, CompletionSeam, FAIL_REJECTED, FAIL_TIMED_OUT,
    FAIL_TLS_UNTRUSTED, FAIL_UNREACHABLE,
};
use crate::project_settings::ai_image_checks::{
    load_ai_image_checks, save_ai_image_check, set_ai_image_check_enabled,
};
pub use crate::project_settings::ai_image_checks::{ImageCheckResult, ModelImageCheck};

/// AAP-FR-QDLE: the statuses with which an endpoint refuses the image itself.
const IMAGE_REFUSAL_STATUSES: [u16; 4] = [400, 413, 415, 422];

/// AAP-FR-EPOL: the models that refused images, by provider, base URL, and model
/// id. It lasts until the application ends.
static REFUSALS: Mutex<BTreeSet<(String, String, String)>> = Mutex::new(BTreeSet::new());

fn refusals() -> MutexGuard<'static, BTreeSet<(String, String, String)>> {
    REFUSALS.lock().unwrap_or_else(|e| e.into_inner())
}

/// AAP-FR-EPOL: record that `model_id` refuses images. A refusal of a Custom
/// model goes into the project, because the Custom tab shows it and has the
/// controls that take it back.
pub fn note_image_refusal(
    project: Option<&crate::fs::RootFs>,
    provider: &str,
    base_url: &str,
    model_id: &str,
) {
    if let Some(root) = project.filter(|_| provider == custom_limits::CUSTOM) {
        let check = ModelImageCheck {
            result: ImageCheckResult::Unsupported,
            ..unchecked(provider, base_url, model_id)
        };
        if save_ai_image_check(root, &check).is_ok() {
            return;
        }
    }
    refusals().insert((provider.to_string(), base_url.to_string(), model_id.to_string()));
}

/// Forget the refusals of this process.
#[cfg(test)]
pub(crate) fn forget_image_refusals_for_test() {
    refusals().clear();
}

/// An entry that no check made.
fn unchecked(provider: &str, base_url: &str, model_id: &str) -> ModelImageCheck {
    ModelImageCheck {
        provider: provider.to_string(),
        base_url: base_url.to_string(),
        model_id: model_id.to_string(),
        result: ImageCheckResult::NotChecked,
        checked_at: now_iso8601(),
        images_enabled: false,
    }
}

/// AAP-FR-VKMX: the effective image input of `model_id` of `record` in
/// `project`. `declared` is the model's own `accepts_image_input`.
pub fn effective_image_input(
    project: Option<&crate::fs::RootFs>,
    record: &AiApiRecord,
    base_url: &str,
    model_id: &str,
    declared: bool,
) -> bool {
    let key = (record.provider.clone(), base_url.to_string(), model_id.to_string());
    if refusals().contains(&key) {
        return false;
    }
    let Some(root) = project.filter(|_| record.provider == custom_limits::CUSTOM) else {
        return declared;
    };
    load_ai_image_checks(root)
        .into_iter()
        .find(|c| c.is_for(&record.provider, base_url, model_id))
        .map_or(declared, |check| {
            check.images_enabled
                && match check.result {
                    ImageCheckResult::Supported => true,
                    ImageCheckResult::Unsupported => false,
                    ImageCheckResult::NotChecked => declared,
                }
        })
}

/// AAP-FR-QDLE, AAP-FR-SGXV: what the outcome of the check call means. `Ok` is
/// a result to store; `Err` is the typed error, and nothing is stored.
pub fn classify_image_check(outcome: &Result<(), CallFailure>) -> Result<ImageCheckResult, String> {
    let failure = match outcome {
        Ok(()) => return Ok(ImageCheckResult::Supported),
        Err(failure) => failure,
    };
    match failure.status {
        Some(status)
            if IMAGE_REFUSAL_STATUSES.contains(&status)
                || (!matches!(status, 401 | 403 | 429)
                    && conversations::names_the_image(failure)) =>
        {
            return Ok(ImageCheckResult::Unsupported);
        }
        Some(401 | 403) => return Err(ERR_REJECTED.to_string()),
        Some(_) => return Err(ERR_CHECK_FAILED.to_string()),
        None => {}
    }
    Err(match failure.failure {
        FAIL_TLS_UNTRUSTED => failure
            .tls
            .as_ref()
            .map(|tls| tls.wire())
            .unwrap_or_else(|| FAIL_TLS_UNTRUSTED.to_string()),
        FAIL_REJECTED => ERR_REJECTED.to_string(),
        FAIL_TIMED_OUT => ERR_TIMED_OUT.to_string(),
        FAIL_UNREACHABLE => ERR_UNREACHABLE.to_string(),
        _ => ERR_CHECK_FAILED.to_string(),
    })
}

/// What one check did, for its log record (AAP-FR-MUKS).
pub struct ImageCheckRun {
    pub outcome: Result<ModelImageCheck, String>,
    /// The status the endpoint answered with, where it answered with one.
    pub status: Option<u16>,
}

/// AAP-FR-PWSH, AAP-FR-OFTU, AAP-FR-QDLE, AAP-FR-SGXV: check one model of the
/// verified Custom provider and store the result in `project`.
pub fn check_model_images_impl(
    store: &GlobalSettingsStore,
    ai: &AiApiIntegrations,
    project: Option<&crate::fs::RootFs>,
    seam: &dyn CompletionSeam,
    provider: &str,
    model_id: &str,
) -> ImageCheckRun {
    let refused = |error: &str| ImageCheckRun { outcome: Err(error.to_string()), status: None };
    // AAP-FR-PWSH: every provider other than Custom, a known one or not.
    if provider != custom_limits::CUSTOM {
        return refused(ERR_IMAGE_CHECK_UNSUPPORTED);
    }
    let Some(root) = project else {
        return refused(ERR_NO_PROJECT_OPEN);
    };
    // AAP-FR-PWSH: the key and the base URL of AAP-FR-34, with its refusals.
    let mut endpoint = match resolve_ai_api_endpoint(store, ai, None, provider, model_id, None) {
        Ok(endpoint) => endpoint,
        Err(error) => return refused(&error),
    };
    // AAP-FR-OFTU: no reasoning, and a short output limit.
    endpoint.reasoning = None;
    endpoint.max_output_tokens = Some(conversations::IMAGE_CHECK_OUTPUT_LIMIT);
    let call = conversations::image_check_call(seam, &endpoint);
    let status = call.as_ref().err().and_then(|f| f.status);
    let outcome = classify_image_check(&call).and_then(|result| {
        let check = ModelImageCheck {
            provider: provider.to_string(),
            base_url: endpoint.base_url.clone(),
            model_id: model_id.to_string(),
            result,
            checked_at: now_iso8601(),
            images_enabled: result == ImageCheckResult::Supported,
        };
        save_ai_image_check(root, &check)?;
        // AAP-FR-EPOL: the new result is the one that counts.
        refusals().remove(&(
            check.provider.clone(),
            check.base_url.clone(),
            check.model_id.clone(),
        ));
        Ok(check)
    });
    ImageCheckRun { outcome, status }
}

/// AAP-FR-MUKS: the record of one check. It holds the provider, the model, the
/// result or the typed error, the status, and the duration. Never the key, the
/// URL path, the image, or the answer. A TLS error names the host, as every
/// `tls_untrusted` error of this module does (AAP-FR-HZTB).
pub fn log_image_check<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    provider: &str,
    model_id: &str,
    run: &ImageCheckRun,
    duration_ms: u64,
) {
    let mut fields = log_fields! {
        "provider" => provider,
        "model" => model_id,
        "durationMs" => duration_ms,
    };
    if let Some(status) = run.status {
        fields.insert("status".to_string(), serde_json::json!(status));
    }
    if let Ok(check) = &run.outcome {
        fields.insert("result".to_string(), serde_json::json!(check.result));
    }
    log_config_outcome(sink, buffer, "ai api image check", &run.outcome, fields);
}

/// The normalised base URL the Custom record holds now, or `None`.
fn current_base_url(store: &GlobalSettingsStore, provider: &str) -> Result<Option<String>, String> {
    let (records, _) = store.load_ai_api_registry()?;
    Ok(records.into_iter().find(|r| r.provider == provider).and_then(|r| r.base_url))
}

/// AAP-FR-ZCOB: the stored results of the provider's current base URL.
pub fn list_model_image_checks_impl(
    store: &GlobalSettingsStore,
    project: Option<&crate::fs::RootFs>,
    provider: &str,
) -> Result<Vec<ModelImageCheck>, String> {
    let root = project.ok_or(ERR_NO_PROJECT_OPEN)?;
    if provider != custom_limits::CUSTOM {
        return Ok(Vec::new());
    }
    let Some(base_url) = current_base_url(store, provider)? else {
        return Ok(Vec::new());
    };
    Ok(load_ai_image_checks(root)
        .into_iter()
        .filter(|c| c.provider == provider && c.base_url == base_url)
        .collect())
}

/// AAP-FR-HNRT: stop or allow images for a model that does not refuse them.
pub fn set_model_images_enabled_impl(
    store: &GlobalSettingsStore,
    project: Option<&crate::fs::RootFs>,
    provider: &str,
    model_id: &str,
    enabled: bool,
) -> Result<ModelImageCheck, String> {
    let root = project.ok_or(ERR_NO_PROJECT_OPEN)?;
    if provider != custom_limits::CUSTOM {
        return Err(ERR_IMAGE_CHECK_MISSING.to_string());
    }
    let base_url = current_base_url(store, provider)?.ok_or(ERR_IMAGE_CHECK_MISSING)?;
    set_ai_image_check_enabled(root, unchecked(provider, &base_url, model_id), enabled)?
        .ok_or_else(|| ERR_IMAGE_CHECK_MISSING.to_string())
}

/// The open project's worktree root, or `None` where no project is open.
fn open_project_root(
    project: &crate::project_scope::Scoped<'_, ProjectState>,
) -> Option<crate::fs::RootFs> {
    project.require_root().ok()
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn check_ai_api_model_images(
    provider: String,
    model_id: String,
    app: crate::runtime::AppHandle,
    store: State<'_, GlobalSettingsStore>,
    ai: State<'_, AiApiIntegrations>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<ModelImageCheck, String> {
    let started = Instant::now();
    // A check can take up to 60 s, so its start is logged too.
    logging::log_debug(
        &app,
        &logging::BUFFER,
        &[Domain::Ai],
        "ai api image check started",
        log_fields! { "provider" => &provider, "model" => &model_id },
    );
    let root = open_project_root(&project);
    let run = check_model_images_impl(
        &store,
        &ai,
        root.as_ref(),
        &conversations::RigCompletion,
        &provider,
        &model_id,
    );
    log_image_check(
        &app,
        &logging::BUFFER,
        &provider,
        &model_id,
        &run,
        started.elapsed().as_millis() as u64,
    );
    run.outcome
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_ai_api_model_image_checks(
    provider: String,
    app: crate::runtime::AppHandle,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<ModelImageCheck>, String> {
    let root = open_project_root(&project);
    let result = list_model_image_checks_impl(&store, root.as_ref(), &provider);
    if let Err(error) = &result {
        logging::log_debug(
            &app,
            &logging::BUFFER,
            &[Domain::Ai],
            "ai api image checks not listed",
            log_fields! { "provider" => &provider, "error" => error },
        );
    }
    result
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_ai_api_model_images_enabled(
    provider: String,
    model_id: String,
    enabled: bool,
    app: crate::runtime::AppHandle,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<ModelImageCheck, String> {
    let root = open_project_root(&project);
    let result =
        set_model_images_enabled_impl(&store, root.as_ref(), &provider, &model_id, enabled);
    log_config_outcome(
        &app,
        &logging::BUFFER,
        "ai api model images enabled set",
        &result,
        log_fields! { "provider" => &provider, "model" => &model_id, "enabled" => enabled },
    );
    result
}
