//! The Tauri commands of the App credentials (GAC contract surface).

use std::time::Instant;

use tauri::State;

use super::{GithubAppRecord, GithubApps};
use crate::agentic::SecretString;
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{log_info, log_warn, Domain, LogSink, BUFFER};

const DOMAINS: [Domain; 2] = [Domain::Backend, Domain::Remote];

/// GAC-FR-DLXI: one operation: its name, its record, its host, its result, and
/// its time. The key, the App ID as typed, and the label stay out.
pub(super) fn log_outcome<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    operation: &str,
    record: Option<&GithubAppRecord>,
    host: &str,
    started: Instant,
    failure: Option<&str>,
) {
    let mut fields = log_fields! {
        "operation" => operation,
        "host" => record.map_or(host, |r| r.host.as_str()),
        "result" => failure.unwrap_or("done"),
        "duration_ms" => u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    };
    if let Some(record) = record {
        fields.insert("app_record_id".into(), record.id.clone().into());
        fields.insert("state".into(), format!("{:?}", record.state).to_lowercase().into());
    }
    if failure.is_none() {
        log_info(sink, &BUFFER, &DOMAINS, "github app operation finished", fields);
    } else {
        log_warn(sink, &BUFFER, &DOMAINS, "github app operation failed", fields);
    }
}

/// The stored record of `id`, for a log record alone.
fn stored(store: &GlobalSettingsStore, id: &str) -> Option<GithubAppRecord> {
    store.load_github_app_registry().ok()?.into_iter().find(|r| r.id == id)
}

/// The host of an add, or a fixed text where the typed one is no host.
fn host_of(typed: &str) -> String {
    crate::github_tokens::normalize_host(typed).unwrap_or_else(|_| "invalid".to_string())
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_github_apps(
    store: State<'_, GlobalSettingsStore>,
    apps: State<'_, GithubApps>,
) -> Result<Vec<GithubAppRecord>, String> {
    super::list_apps(&store, &apps)
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn add_github_app(
    label: String,
    app_id: String,
    private_key: String,
    host: Option<String>,
    app: crate::runtime::AppHandle,
    store: State<'_, GlobalSettingsStore>,
    apps: State<'_, GithubApps>,
) -> Result<GithubAppRecord, String> {
    let started = Instant::now();
    let key = SecretString::new(private_key);
    let host = host.unwrap_or_default();
    let outcome = super::add_app(&store, &apps, &label, &app_id, key, &host);
    let failure = outcome.as_ref().err().map(String::as_str);
    log_outcome(&app, "add", outcome.as_ref().ok(), &host_of(&host), started, failure);
    outcome
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn verify_github_app(
    id: String,
    app: crate::runtime::AppHandle,
    store: State<'_, GlobalSettingsStore>,
    apps: State<'_, GithubApps>,
) -> Result<GithubAppRecord, String> {
    let started = Instant::now();
    let outcome = super::verify_app(&store, &apps, &id);
    let known = outcome.as_ref().ok().cloned().or_else(|| stored(&store, &id));
    let failure = outcome.as_ref().err().map(String::as_str);
    log_outcome(&app, "verify", known.as_ref(), "", started, failure);
    outcome
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn rename_github_app(
    id: String,
    label: String,
    store: State<'_, GlobalSettingsStore>,
    apps: State<'_, GithubApps>,
) -> Result<GithubAppRecord, String> {
    super::rename_app(&store, &apps, &id, &label)
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn remove_github_app(
    id: String,
    app: crate::runtime::AppHandle,
    store: State<'_, GlobalSettingsStore>,
    apps: State<'_, GithubApps>,
) -> Result<(), String> {
    let started = Instant::now();
    let known = stored(&store, &id);
    let outcome = super::remove_app(&store, &apps, &id);
    let failure = outcome.as_ref().err().map(String::as_str);
    log_outcome(&app, "remove", known.as_ref(), "", started, failure);
    outcome
}
