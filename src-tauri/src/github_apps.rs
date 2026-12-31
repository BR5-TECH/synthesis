//! GitHub App credentials — `specifications/core/GAC-github-app-credential.md`.
//!
//! An App is an identity of its own on GitHub. This module keeps the App ID
//! and the private key of each App the author owns, and makes the short-lived
//! installation tokens from them. The key is in the vault alone, and a token is
//! in the memory of the process alone (GAC-FR-SNEK).
//!
//! An App record is no token of `github_tokens` (GAC-FR-OSVB): it is in no
//! token list and in no project binding. The pull request tools and the pull
//! request end of a run are the callers of [`resolve_app_token`].
//!
//! The API and the clock are behind seams, so the tests need no network and no
//! real time.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::agentic::SecretString;
use crate::github_tokens::{
    github_web_base, host::stored_host, normalize_host, SecretStore, ERR_DUPLICATE_LABEL,
    ERR_GITHUB_UNREACHABLE, ERR_KEYCHAIN_UNAVAILABLE,
};
use crate::global_settings::{now_iso8601, GlobalSettingsStore};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

mod api;
#[cfg(test)]
pub(crate) use api::app_facts_at;
pub(crate) use api::unix_seconds;
pub mod commands;
mod key;

pub use api::{
    AppApiError, AppFacts, GithubAppApi, HttpGithubAppApi, Installation, InstalledOn, MintedToken,
};
use key::AppKey;

/// GAC-FR-QPWD: the text is no usable RSA private key.
pub const ERR_APP_KEY_INVALID: &str = "github_app_key_invalid";
/// GAC-FR-ZXSR: the App ID is no positive whole number.
pub const ERR_APP_ID_INVALID: &str = "github_app_id_invalid";
/// GAC-FR-ZXSR: the App is stored already for this host.
pub const ERR_DUPLICATE_APP: &str = "duplicate_github_app";
/// GAC-FR-TIIW: GitHub refused the App ID and the key.
pub const ERR_APP_REJECTED: &str = "github_app_rejected";
/// GAC-FR-TIIW: the installation is suspended.
pub const ERR_APP_SUSPENDED: &str = "github_app_suspended";
/// No App record carries the requested id.
pub const ERR_UNKNOWN_APP: &str = "unknown_github_app";

/// GAC-FR-SNEK: the vault namespace of the private keys.
pub const VAULT_NAMESPACE: &[&str] = &["github", "apps"];

/// GAC-FR-LOMM: a token with less life than this is replaced.
const RENEW_BELOW_SECS: i64 = 600;
/// GAC-FR-RXDK: how long "not installed" is kept.
const NOT_INSTALLED_SECS: i64 = 300;

/// GAC-FR-YBEK: what the work on a pull request needs, as GitHub names it.
/// Without `contents: read` GitHub refuses a new pull request with "not all refs
/// are readable", and without `contents: write` an App cannot end a task.
pub const NEEDED_PERMISSIONS: &[(&str, &str)] = &[
    ("pull_requests", "write"),
    ("issues", "write"),
    ("contents", "write"),
    ("checks", "read"),
    ("statuses", "read"),
];

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppState {
    #[default]
    Valid,
    Invalid,
    /// Derived when the records are listed, never stored (GAC-FR-SUQS).
    Unavailable,
}

/// GAC-FR-XIKQ: one account that installed the App. GitHub gives a permission that
/// was added to the App later only after the account accepts it.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct AppInstallation {
    pub account: String,
    pub url: String,
    pub suspended: bool,
    pub missing_permissions: Vec<String>,
}

/// GAC-FR-ZDUZ: one App. It is the stored shape and the shape on the wire, and
/// it holds nothing that is or comes from a secret.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct GithubAppRecord {
    pub id: String,
    pub label: String,
    pub host: String,
    pub app_id: u64,
    /// GitHub shows the App as `<slug>[bot]`.
    pub slug: String,
    pub name: String,
    pub added_at: String,
    pub last_verified_at: Option<String>,
    pub state: AppState,
    pub missing_permissions: Vec<String>,
    /// Where the owner changes the permissions of the App.
    pub permissions_url: String,
    /// Where the App is installed on an account.
    pub install_url: String,
    // The tables stand last: TOML writes no plain value after a table.
    pub installations: Vec<AppInstallation>,
    pub permissions: BTreeMap<String, String>,
}

/// GAC-FR-JEOI: a token that acts as an App on one repository.
#[derive(Debug)]
pub struct AppToken {
    pub secret: SecretString,
    pub slug: String,
}

/// What the module keeps for one App and one repository (GAC-FR-SKDB). The
/// lock of the slot is held during the request, so parallel reads make one.
#[derive(Default)]
struct Slot {
    token: Option<(SecretString, i64)>,
    not_installed_until: Option<i64>,
}

type SlotKey = (String, String);
type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

/// The managed state: the keys, the API, the clock, and the kept tokens.
pub struct GithubApps {
    secrets: Box<dyn SecretStore>,
    api: Box<dyn GithubAppApi>,
    clock: Clock,
    write_lock: Mutex<()>,
    slots: Mutex<HashMap<SlotKey, Arc<Mutex<Slot>>>>,
}

impl Default for GithubApps {
    fn default() -> Self {
        Self::new(
            Box::new(crate::secret_vault::VaultSecrets::new(
                crate::secret_vault::global(),
                VAULT_NAMESPACE,
            )),
            Box::new(HttpGithubAppApi),
            Box::new(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
                    .unwrap_or(0)
            }),
        )
    }
}

/// GitHub names are the same in upper and lower case.
fn slot_repository(owner: &str, repo: &str) -> String {
    format!("{owner}/{repo}").to_lowercase()
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl GithubApps {
    pub fn new(secrets: Box<dyn SecretStore>, api: Box<dyn GithubAppApi>, clock: Clock) -> Self {
        Self { secrets, api, clock, write_lock: Mutex::new(()), slots: Mutex::new(HashMap::new()) }
    }

    fn slot(&self, record_id: &str, repository: &str) -> Arc<Mutex<Slot>> {
        locked(&self.slots)
            .entry((record_id.to_string(), repository.to_string()))
            .or_default()
            .clone()
    }

    /// GAC-FR-VHJY: forget what is kept for one App. A request that runs now
    /// writes into a slot that nobody reads again.
    fn forget(&self, record_id: &str) {
        locked(&self.slots).retain(|(id, _), _| id != record_id);
    }

    /// GAC-FR-QKTD: forget the tokens of one repository, because GitHub refused
    /// one. A token keeps the permissions that the App had when it was made.
    pub fn forget_app_tokens(&self, owner: &str, repo: &str) {
        let repository = slot_repository(owner, repo);
        locked(&self.slots).retain(|(_, of), _| *of != repository);
    }

    /// GAC-FR-VHJY: forget each "not installed" of the Apps in `ids`.
    fn forget_not_installed(&self, ids: &[&str]) {
        let slots: Vec<_> = locked(&self.slots)
            .iter()
            .filter(|((id, _), _)| ids.contains(&id.as_str()))
            .map(|(_, slot)| slot.clone())
            .collect();
        for slot in slots {
            locked(&slot).not_installed_until = None;
        }
    }

    fn key_of(&self, record_id: &str) -> Result<AppKey, String> {
        match self.secrets.get(record_id) {
            Ok(Some(pem)) => AppKey::parse(&SecretString::new(pem)),
            Ok(None) | Err(_) => Err(ERR_KEYCHAIN_UNAVAILABLE.to_string()),
        }
    }
}

/// GAC-FR-TIIW: the typed error of a failed App request.
fn api_error(error: AppApiError) -> String {
    match error {
        AppApiError::Rejected => ERR_APP_REJECTED.to_string(),
        AppApiError::Suspended => ERR_APP_SUSPENDED.to_string(),
        AppApiError::TlsUntrusted(failure) => failure.wire(),
        AppApiError::Limited(until) => crate::github_gate::limited_wire(until),
        AppApiError::Unreachable => ERR_GITHUB_UNREACHABLE.to_string(),
    }
}

/// GAC-FR-YBEK: the needed permissions that `granted` does not give.
pub fn missing_permissions(granted: &BTreeMap<String, String>) -> Vec<String> {
    let level = |text: &str| match text {
        "read" => 1,
        "write" => 2,
        "admin" => 3,
        _ => 0,
    };
    NEEDED_PERMISSIONS
        .iter()
        .filter(|(name, needed)| {
            granted.get(*name).map(|have| level(have)).unwrap_or(0) < level(needed)
        })
        .map(|(name, needed)| format!("{name}:{needed}"))
        .collect()
}

fn same_label(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// GAC-FR-CHIY: the label of an App that the author gave none.
fn derived_label(records: &[GithubAppRecord], name: &str) -> String {
    let base = if name.trim().is_empty() { "github app" } else { name.trim() };
    std::iter::once(base.to_string())
        .chain((2..).map(|n| format!("{base} ({n})")))
        .find(|label| !records.iter().any(|r| same_label(&r.label, label)))
        .unwrap_or_else(|| base.to_string())
}

fn new_record_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos =
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    format!("gha-{nanos:x}-{:x}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

fn apply_facts(record: &mut GithubAppRecord, facts: AppFacts, installed: Vec<InstalledOn>) {
    let web = github_web_base(&stored_host(&record.host));
    let owner = facts.organization.map_or(String::new(), |org| format!("/organizations/{org}"));
    record.permissions_url = format!("{web}{owner}/settings/apps/{}/permissions", facts.slug);
    record.install_url = format!("{web}/apps/{}/installations/new", facts.slug);
    record.installations = installed
        .into_iter()
        .map(|on| AppInstallation {
            // Only a page of the host itself is opened.
            url: if on.url.starts_with(&format!("{web}/")) {
                on.url
            } else {
                record.install_url.clone()
            },
            account: on.account,
            suspended: on.suspended,
            missing_permissions: missing_permissions(&on.permissions),
        })
        .collect();
    record.slug = facts.slug;
    record.name = facts.name;
    record.missing_permissions = missing_permissions(&facts.permissions);
    record.permissions = facts.permissions;
    record.state = AppState::Valid;
    record.last_verified_at = Some(now_iso8601());
}

/// GAC-FR-SUQS: the records. It makes no network request.
pub fn list_apps(
    store: &GlobalSettingsStore,
    apps: &GithubApps,
) -> Result<Vec<GithubAppRecord>, String> {
    let mut records = store.load_github_app_registry()?;
    let ids: Vec<&str> = records.iter().map(|r| r.id.as_str()).collect();
    let present = apps.secrets.presence(&ids).unwrap_or_default();
    for record in records.iter_mut() {
        if !present.get(&record.id).copied().unwrap_or(false) {
            record.state = AppState::Unavailable;
        }
    }
    Ok(records)
}

/// GAC-FR-IDRH: check first, then store the key, then the record.
pub fn add_app(
    store: &GlobalSettingsStore,
    apps: &GithubApps,
    label: &str,
    app_id: &str,
    private_key: SecretString,
    host: &str,
) -> Result<GithubAppRecord, String> {
    let host = normalize_host(host)?;
    let app_id = app_id
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| ERR_APP_ID_INVALID.to_string())?;
    let key = AppKey::parse(&private_key)?;
    let label = label.trim();

    let _guard = locked(&apps.write_lock);
    let mut records = store.load_github_app_registry()?;
    if records.iter().any(|r| r.app_id == app_id && stored_host(&r.host) == host) {
        return Err(ERR_DUPLICATE_APP.to_string());
    }
    if !label.is_empty() && records.iter().any(|r| same_label(&r.label, label)) {
        return Err(ERR_DUPLICATE_LABEL.to_string());
    }
    let jwt = key.request_token(app_id, (apps.clock)())?;
    let facts = apps.api.app(&host, &jwt).map_err(api_error)?;
    let installed = apps.api.installations(&host, &jwt).map_err(api_error)?;

    let id = new_record_id();
    let mut record = GithubAppRecord {
        id: id.clone(),
        label: if label.is_empty() {
            derived_label(&records, &facts.name)
        } else {
            label.to_string()
        },
        host: host.clone(),
        app_id,
        added_at: now_iso8601(),
        ..GithubAppRecord::default()
    };
    apply_facts(&mut record, facts, installed);
    apps.secrets
        .set(&id, private_key.expose())
        .map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?;
    let of_host: Vec<String> =
        records.iter().filter(|r| stored_host(&r.host) == host).map(|r| r.id.clone()).collect();
    records.push(record.clone());
    if let Err(error) = store.save_github_app_registry(records) {
        // No record names the key, so nobody could remove it later.
        let _ = apps.secrets.delete(&id);
        return Err(error);
    }
    apps.forget_not_installed(&of_host.iter().map(String::as_str).collect::<Vec<_>>());
    Ok(record)
}

/// GAC-FR-VLOJ: read the App again and write what GitHub said.
pub fn verify_app(
    store: &GlobalSettingsStore,
    apps: &GithubApps,
    id: &str,
) -> Result<GithubAppRecord, String> {
    let _guard = locked(&apps.write_lock);
    let mut records = store.load_github_app_registry()?;
    let record =
        records.iter_mut().find(|r| r.id == id).ok_or_else(|| ERR_UNKNOWN_APP.to_string())?;
    apps.forget(id);
    let jwt = apps.key_of(id)?.request_token(record.app_id, (apps.clock)())?;
    let host = stored_host(&record.host);
    let read = apps.api.app(&host, &jwt);
    match read.and_then(|facts| Ok((facts, apps.api.installations(&host, &jwt)?))) {
        Ok((facts, installed)) => apply_facts(record, facts, installed),
        Err(AppApiError::Rejected) => {
            record.state = AppState::Invalid;
            record.last_verified_at = Some(now_iso8601());
        }
        Err(other) => return Err(api_error(other)),
    }
    let record = record.clone();
    store.save_github_app_registry(records)?;
    Ok(record)
}

pub fn rename_app(
    store: &GlobalSettingsStore,
    apps: &GithubApps,
    id: &str,
    label: &str,
) -> Result<GithubAppRecord, String> {
    let label = label.trim();
    if label.is_empty() {
        return Err("label is empty".to_string());
    }
    let _guard = locked(&apps.write_lock);
    let mut records = store.load_github_app_registry()?;
    if records.iter().any(|r| r.id != id && same_label(&r.label, label)) {
        return Err(ERR_DUPLICATE_LABEL.to_string());
    }
    let record =
        records.iter_mut().find(|r| r.id == id).ok_or_else(|| ERR_UNKNOWN_APP.to_string())?;
    record.label = label.to_string();
    let record = record.clone();
    store.save_github_app_registry(records)?;
    Ok(record)
}

/// GAC-FR-LCZS: remove the key and the record. Either one can be absent.
pub fn remove_app(store: &GlobalSettingsStore, apps: &GithubApps, id: &str) -> Result<(), String> {
    let _guard = locked(&apps.write_lock);
    apps.secrets.delete(id).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?;
    apps.forget(id);
    let mut records = store.load_github_app_registry()?;
    records.retain(|r| r.id != id);
    store.save_github_app_registry(records)
}

/// GAC-FR-JEOI: the token of the first App that is installed on the
/// repository, or `None` where no App is. Any other failure ends the search
/// with its error (GAC-FR-MWAM): the caller must not act as somebody else
/// because a key is broken.
pub fn resolve_app_token<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    store: &GlobalSettingsStore,
    apps: &GithubApps,
    host: &str,
    owner: &str,
    repo: &str,
) -> Result<Option<AppToken>, String> {
    let host = stored_host(host);
    let mut records = store.load_github_app_registry()?;
    records.retain(|r| stored_host(&r.host) == host);
    records.sort_by(|a, b| a.added_at.cmp(&b.added_at));
    for record in &records {
        if let Some(secret) = token_of(sink, apps, record, &host, owner, repo)? {
            return Ok(Some(AppToken { secret, slug: record.slug.clone() }));
        }
    }
    Ok(None)
}

/// The kept token of one App for one repository, or a new one.
fn token_of<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    apps: &GithubApps,
    record: &GithubAppRecord,
    host: &str,
    owner: &str,
    repo: &str,
) -> Result<Option<SecretString>, String> {
    let slot = apps.slot(&record.id, &slot_repository(owner, repo));
    let mut slot = locked(&slot);
    let now = (apps.clock)();
    if let Some((secret, expires)) = slot.token.as_ref() {
        if expires - now >= RENEW_BELOW_SECS {
            return Ok(Some(SecretString::new(secret.expose().to_string())));
        }
    }
    if slot.not_installed_until.is_some_and(|until| now < until) {
        return Ok(None);
    }
    let started = Instant::now();
    let outcome = request_token(apps, record, host, owner, repo, now);
    log_request(sink, record, host, started, &outcome);
    match outcome? {
        None => {
            slot.token = None;
            slot.not_installed_until = Some(now + NOT_INSTALLED_SECS);
            Ok(None)
        }
        Some(minted) => {
            let answer = SecretString::new(minted.secret.expose().to_string());
            slot.not_installed_until = None;
            slot.token = Some((minted.secret, minted.expires_at));
            Ok(Some(answer))
        }
    }
}

/// GAC-FR-RXDK, GAC-FR-GPFS: find the installation, then request its token.
fn request_token(
    apps: &GithubApps,
    record: &GithubAppRecord,
    host: &str,
    owner: &str,
    repo: &str,
    now: i64,
) -> Result<Option<MintedToken>, String> {
    let jwt = apps.key_of(&record.id)?.request_token(record.app_id, now)?;
    let Some(installation) = apps.api.installation(host, &jwt, owner, repo).map_err(api_error)?
    else {
        return Ok(None);
    };
    if installation.suspended {
        return Err(ERR_APP_SUSPENDED.to_string());
    }
    apps.api.mint(host, &jwt, installation.id, repo).map(Some).map_err(api_error)
}

/// GAC-FR-DLXI: ids and codes alone.
fn log_request<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    record: &GithubAppRecord,
    host: &str,
    started: Instant,
    outcome: &Result<Option<MintedToken>, String>,
) {
    let result = match outcome {
        Ok(Some(_)) => "token",
        Ok(None) => "not_installed",
        Err(code) => code.as_str(),
    };
    let fields = log_fields! {
        "app_record_id" => &record.id,
        "host" => host,
        "result" => result,
        "duration_ms" => u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    };
    let domains = [Domain::Backend, Domain::Remote];
    if outcome.is_ok() {
        logging::log_info(sink, &BUFFER, &domains, "github app token requested", fields);
    } else {
        logging::log_warn(sink, &BUFFER, &domains, "github app token request failed", fields);
    }
}

#[cfg(test)]
pub(crate) mod tests;
