//! The tests of `specifications/core/GAC-github-app-credential.md`. The API,
//! the clock, and the vault are fakes, so no test needs a network or time.
//!
//! `key-pkcs1.pem` and `key-pkcs8.pem` are one key that was made for these
//! tests. It belongs to no App.

mod http;
mod records;
mod tokens;

use std::sync::atomic::{AtomicI64, Ordering as AtomicOrdering};
use std::sync::Arc;

use super::*;
use crate::github_tokens::SecretUnavailable;

pub(crate) const PKCS1: &str = include_str!("key-pkcs1.pem");
pub(crate) const PKCS8: &str = include_str!("key-pkcs8.pem");
pub(crate) const NOW: i64 = 1_790_000_000;

#[derive(Default)]
pub(crate) struct FakeVault {
    entries: Mutex<HashMap<String, String>>,
    pub(crate) broken: std::sync::atomic::AtomicBool,
}

impl FakeVault {
    fn check(&self) -> Result<(), SecretUnavailable> {
        match self.broken.load(AtomicOrdering::SeqCst) {
            true => Err(SecretUnavailable("locked".into())),
            false => Ok(()),
        }
    }
    pub(crate) fn ids(&self) -> Vec<String> {
        locked(&self.entries).keys().cloned().collect()
    }
}

impl SecretStore for Arc<FakeVault> {
    fn set(&self, id: &str, secret: &str) -> Result<(), SecretUnavailable> {
        self.check()?;
        locked(&self.entries).insert(id.into(), secret.into());
        Ok(())
    }
    fn get(&self, id: &str) -> Result<Option<String>, SecretUnavailable> {
        self.check()?;
        Ok(locked(&self.entries).get(id).cloned())
    }
    fn delete(&self, id: &str) -> Result<(), SecretUnavailable> {
        self.check()?;
        locked(&self.entries).remove(id);
        Ok(())
    }
}

/// A GitHub whose answers a test sets, and that counts each request.
pub(crate) struct FakeApi {
    pub(crate) app: Mutex<Result<AppFacts, AppApiError>>,
    /// The App IDs that are installed, with the installation, by `iss`.
    pub(crate) installed: Mutex<HashMap<u64, Result<Installation, AppApiError>>>,
    pub(crate) lifetime: AtomicI64,
    pub(crate) clock: Arc<AtomicI64>,
    pub(crate) app_reads: AtomicI64,
    pub(crate) accounts: Mutex<Result<Vec<InstalledOn>, AppApiError>>,
    pub(crate) lookups: Mutex<Vec<String>>,
    pub(crate) mints: Mutex<Vec<String>>,
    /// Runs inside each mint, for the tests of parallel reads.
    pub(crate) in_mint: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

/// The `iss` claim of a JWT.
pub(crate) fn issuer(jwt: &SecretString) -> u64 {
    claims(jwt)["iss"].as_str().unwrap().parse().unwrap()
}

pub(crate) fn claims(jwt: &SecretString) -> serde_json::Value {
    use base64::Engine;
    let part = jwt.expose().split('.').nth(1).unwrap();
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(part).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

impl GithubAppApi for Arc<FakeApi> {
    fn app(&self, _host: &str, _jwt: &SecretString) -> Result<AppFacts, AppApiError> {
        self.app_reads.fetch_add(1, AtomicOrdering::SeqCst);
        locked(&self.app).clone()
    }
    fn installations(
        &self,
        _host: &str,
        _jwt: &SecretString,
    ) -> Result<Vec<InstalledOn>, AppApiError> {
        locked(&self.accounts).clone()
    }
    fn installation(
        &self,
        host: &str,
        jwt: &SecretString,
        owner: &str,
        repo: &str,
    ) -> Result<Option<Installation>, AppApiError> {
        locked(&self.lookups).push(format!("{} {host} {owner}/{repo}", issuer(jwt)));
        locked(&self.installed).get(&issuer(jwt)).cloned().transpose()
    }
    fn mint(
        &self,
        _host: &str,
        jwt: &SecretString,
        installation: u64,
        repo: &str,
    ) -> Result<MintedToken, AppApiError> {
        let hook = locked(&self.in_mint).clone();
        if let Some(hook) = hook {
            hook();
        }
        let mut mints = locked(&self.mints);
        mints.push(format!("{} {installation} {repo}", issuer(jwt)));
        Ok(MintedToken {
            secret: SecretString::new(format!("ghs_{}_{}", issuer(jwt), mints.len())),
            expires_at: self.clock.load(AtomicOrdering::SeqCst)
                + self.lifetime.load(AtomicOrdering::SeqCst),
        })
    }
}

pub(crate) fn facts(slug: &str) -> AppFacts {
    AppFacts {
        slug: slug.into(),
        name: format!("The {slug}"),
        permissions: NEEDED_PERMISSIONS
            .iter()
            .map(|(name, level)| (name.to_string(), level.to_string()))
            .collect(),
        organization: None,
    }
}

pub(crate) struct Harness {
    pub(crate) store: GlobalSettingsStore,
    pub(crate) apps: Arc<GithubApps>,
    pub(crate) vault: Arc<FakeVault>,
    pub(crate) api: Arc<FakeApi>,
    pub(crate) clock: Arc<AtomicI64>,
}

pub(crate) fn harness() -> Harness {
    let vault = Arc::new(FakeVault::default());
    let clock = Arc::new(AtomicI64::new(NOW));
    let api = Arc::new(FakeApi {
        app: Mutex::new(Ok(facts("helper"))),
        installed: Mutex::default(),
        lifetime: AtomicI64::new(3600),
        clock: clock.clone(),
        app_reads: AtomicI64::new(0),
        accounts: Mutex::new(Ok(Vec::new())),
        lookups: Mutex::default(),
        mints: Mutex::default(),
        in_mint: Mutex::default(),
    });
    let time = clock.clone();
    let apps = Arc::new(GithubApps::new(
        Box::new(vault.clone()),
        Box::new(api.clone()),
        Box::new(move || time.load(AtomicOrdering::SeqCst)),
    ));
    Harness { store: GlobalSettingsStore::in_memory(), apps, vault, api, clock }
}

impl Harness {
    pub(crate) fn add(&self, app_id: &str, label: &str) -> Result<GithubAppRecord, String> {
        add_app(&self.store, &self.apps, label, app_id, SecretString::new(PKCS1.into()), "")
    }

    /// The App is installed on every repository.
    pub(crate) fn install(&self, app_id: u64) {
        locked(&self.api.installed)
            .insert(app_id, Ok(Installation { id: app_id * 10, suspended: false }));
    }

    pub(crate) fn resolve(&self, repo: &str) -> Result<Option<AppToken>, String> {
        resolve_app_token(
            &crate::logging::Unpublished,
            &self.store,
            &self.apps,
            "github.com",
            "acme",
            repo,
        )
    }

    pub(crate) fn mints(&self) -> usize {
        locked(&self.api.mints).len()
    }
}
