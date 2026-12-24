//! The provider registry: records in the user-global store, secrets in the
//! application secret vault (CPV-FR-REGI, CPV-FR-VALT).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::hetzner::{self, Hetzner};
use super::provider::{ComputeProvider, PriceQuote, SshHost};
use super::{
    keys, ComputeError, DEFAULT_IDLE_MINUTES, DEFAULT_LIFETIME_MINUTES, DEFAULT_MAX_MACHINES,
    ERR_PROVIDER_INVALID, ERR_PROVIDER_MISSING, ERR_STORE, ERR_VAULT, MAX_LIFETIME_MINUTES,
};
use crate::agentic::SecretString;
use crate::github_tokens::{SecretStore, SecretUnavailable};
use crate::global_settings::GlobalSettingsStore;

pub const PROVIDER_SECRETS: &[&str] = &["compute", "providers"];
pub const MACHINE_SECRETS: &[&str] = &["compute", "machines"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    Ssh,
    Hetzner,
}

impl ProviderKind {
    /// CPV-FR-ONEP: whether the application creates and destroys the machines
    /// of this kind. Run logic asks this and names no vendor.
    pub fn provisions(self) -> bool {
        match self {
            ProviderKind::Ssh => false,
            ProviderKind::Hetzner => true,
        }
    }
}

/// CPV-FR-PUVF: when the VM of a stream is not needed any more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DestroyWhen {
    /// The pull request is merged, or the run ended with none.
    #[default]
    Merged,
    /// The work of the run is done, also where its pull request waits.
    WorkDone,
    LimitsOnly,
}

/// RNC-FR-SSHA: how an SSH host knows the author.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SshAuth {
    /// The private key is in the vault.
    #[default]
    StoredKey,
    /// The private key is in a file of this computer and is read at each use.
    KeyFile,
    /// The SSH agent of this computer signs.
    Agent,
}

/// One provider. It holds no secret.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProviderRecord {
    pub id: String,
    pub label: String,
    pub kind: ProviderKind,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth: SshAuth,
    /// The file of [`SshAuth::KeyFile`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key_path: String,
    /// The SSH host that a connection goes through.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jump_host_id: Option<String>,
    /// CPV-FR-HKEY: the confirmed host key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_fingerprint: Option<String>,
    pub server_type: String,
    pub location: String,
    pub image: String,
    /// REX-FR-SKRK: the architecture of the server type, as the last
    /// connection test read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub architecture: Option<String>,
    pub destroy_when: DestroyWhen,
    pub idle_timeout_minutes: u32,
    pub max_lifetime_minutes: u32,
    pub max_machines: u32,
    /// EXP-FR-CAPA: the runs that a host takes at one time. `None` is no limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_runs: Option<u32>,
    /// CPV-FR-SPND: the price the author confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirmed_price: Option<PriceQuote>,
    pub masked_hint: String,
}

/// A record as a surface reads it: with the fact that its kind gives.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProviderView {
    #[serde(flatten)]
    pub record: ProviderRecord,
    pub provisions: bool,
}

impl From<ProviderRecord> for ProviderView {
    fn from(record: ProviderRecord) -> Self {
        let provisions = record.kind.provisions();
        Self { record, provisions }
    }
}

/// What the author enters. An absent secret keeps the stored one.
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProviderInput {
    pub id: Option<String>,
    pub label: String,
    pub kind: ProviderKind,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth: SshAuth,
    pub key_path: String,
    pub jump_host_id: Option<String>,
    pub server_type: String,
    pub location: String,
    pub image: String,
    pub destroy_when: DestroyWhen,
    pub idle_timeout_minutes: u32,
    pub max_lifetime_minutes: u32,
    pub max_machines: u32,
    pub max_runs: Option<u32>,
    pub secret: Option<String>,
    pub passphrase: Option<String>,
}

fn invalid(message: &str) -> ComputeError {
    ComputeError::new(ERR_PROVIDER_INVALID, message)
}

fn stored(error: String) -> ComputeError {
    ComputeError::new(ERR_STORE, format!("The settings could not be saved: {error}"))
}

fn vault() -> ComputeError {
    ComputeError::new(ERR_VAULT, "The system keychain is not available.")
}

fn passphrase_id(id: &str) -> String {
    format!("{id}:passphrase")
}

/// Makes the adapter of a record. A new vendor is added here and nowhere else.
pub type Adapters = Arc<
    dyn Fn(&Registry, &ProviderRecord) -> Result<Arc<dyn ComputeProvider>, ComputeError>
        + Send
        + Sync,
>;

fn vendor_adapter(
    registry: &Registry,
    record: &ProviderRecord,
) -> Result<Arc<dyn ComputeProvider>, ComputeError> {
    Ok(match record.kind {
        ProviderKind::Ssh => Arc::new(SshHost { host: record.host.clone() }),
        ProviderKind::Hetzner => Arc::new(Hetzner {
            base: hetzner::API.to_string(),
            token: registry.secret(&record.id)?,
            server_type: record.server_type.clone(),
            location: record.location.clone(),
            image: record.image.clone(),
        }),
    })
}

/// A secret store that answers one token and stores nothing.
struct OneToken(SecretString);

impl SecretStore for OneToken {
    fn set(&self, _: &str, _: &str) -> Result<(), SecretUnavailable> {
        Err(SecretUnavailable("read only".into()))
    }
    fn get(&self, _: &str) -> Result<Option<String>, SecretUnavailable> {
        Ok(Some(self.0.expose().to_string()))
    }
    fn delete(&self, _: &str) -> Result<(), SecretUnavailable> {
        Err(SecretUnavailable("read only".into()))
    }
}

pub struct Registry {
    pub secrets: Arc<dyn SecretStore>,
    pub adapters: Adapters,
    /// The records of the last read, for the jump host of a connection.
    known: std::sync::Mutex<Vec<ProviderRecord>>,
}

impl Registry {
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        Self { secrets, adapters: Arc::new(vendor_adapter), known: Default::default() }
    }

    pub fn list(
        &self,
        settings: &GlobalSettingsStore,
    ) -> Result<Vec<ProviderRecord>, ComputeError> {
        let records = settings.load_compute_providers().map_err(stored)?;
        *self.known.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = records.clone();
        Ok(records)
    }

    /// The record of a jump host.
    pub fn jump_host(&self, id: &str) -> Option<ProviderRecord> {
        let known = self.known.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        known.iter().find(|record| record.id == id && !record.kind.provisions()).cloned()
    }

    pub fn get(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
    ) -> Result<ProviderRecord, ComputeError> {
        self.list(settings)?.into_iter().find(|record| record.id == id).ok_or_else(|| {
            ComputeError::new(
                ERR_PROVIDER_MISSING,
                "The compute provider of this project is not in Global settings. Choose another one.",
            )
        })
    }

    pub fn secret(&self, id: &str) -> Result<SecretString, ComputeError> {
        self.secrets
            .get(id)
            .map_err(|_| vault())?
            .map(SecretString::new)
            .ok_or_else(|| invalid("This provider has no stored secret. Edit it and enter one."))
    }

    pub fn passphrase(&self, id: &str) -> Result<Option<SecretString>, ComputeError> {
        Ok(self.secrets.get(&passphrase_id(id)).map_err(|_| vault())?.map(SecretString::new))
    }

    /// The adapter of a record with a token that is not stored.
    pub fn adapter_with_token(
        &self,
        record: &ProviderRecord,
        token: &str,
    ) -> Result<Arc<dyn ComputeProvider>, ComputeError> {
        let secrets = Arc::new(OneToken(SecretString::new(token.trim().to_string())));
        (self.adapters)(
            &Registry { secrets, adapters: self.adapters.clone(), known: Default::default() },
            record,
        )
    }

    /// The adapter of one record (CPV-FR-ONEP).
    pub fn adapter(
        &self,
        record: &ProviderRecord,
    ) -> Result<Arc<dyn ComputeProvider>, ComputeError> {
        (self.adapters)(self, record)
    }

    /// Add or change a record, with its secret.
    pub fn save(
        &self,
        settings: &GlobalSettingsStore,
        input: ProviderInput,
    ) -> Result<ProviderRecord, ComputeError> {
        let mut records = self.list(settings)?;
        let previous = match &input.id {
            Some(id) => Some(self.get(settings, id)?),
            None => None,
        };
        let mut record = validate(&input, previous.as_ref())?;
        let secret = input.secret.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let passphrase = input.passphrase.as_deref().filter(|s| !s.is_empty());
        let stored_key = input.kind != ProviderKind::Ssh || input.auth == SshAuth::StoredKey;
        let had_key = previous
            .as_ref()
            .is_some_and(|p| p.kind != ProviderKind::Ssh || p.auth == SshAuth::StoredKey);
        let secret = secret.filter(|_| stored_key);
        if !stored_key {
            record.masked_hint = match input.auth {
                SshAuth::Agent => "SSH agent".to_string(),
                _ => record.key_path.clone(),
            };
            self.secrets.delete(&record.id).map_err(|_| vault())?;
            match passphrase {
                Some(passphrase) if input.auth == SshAuth::KeyFile => {
                    self.secrets.set(&passphrase_id(&record.id), passphrase).map_err(|_| vault())?
                }
                _ if input.auth == SshAuth::Agent => {
                    self.secrets.delete(&passphrase_id(&record.id)).map_err(|_| vault())?
                }
                _ => {}
            }
        }
        if stored_key && !had_key && secret.is_none() {
            return Err(invalid(match input.kind {
                ProviderKind::Ssh => "Enter the private key of the SSH user.",
                ProviderKind::Hetzner => "Enter the API token.",
            }));
        }
        if let Some(secret) = secret {
            record.masked_hint = match record.kind {
                ProviderKind::Ssh => {
                    // A key file ends with a new line, which the trim removed.
                    keys::key_hint(&keys::decode(&format!("{secret}\n"), passphrase)?)
                }
                ProviderKind::Hetzner => crate::github_tokens::mask_hint(secret),
            };
            let text = match record.kind {
                ProviderKind::Ssh => format!("{secret}\n"),
                ProviderKind::Hetzner => secret.to_string(),
            };
            self.secrets.set(&record.id, &text).map_err(|_| vault())?;
            match passphrase {
                Some(passphrase) => {
                    self.secrets.set(&passphrase_id(&record.id), passphrase).map_err(|_| vault())?
                }
                None => {
                    self.secrets.delete(&passphrase_id(&record.id)).map_err(|_| vault())?;
                }
            }
        }
        match records.iter_mut().find(|r| r.id == record.id) {
            Some(slot) => *slot = record.clone(),
            None => records.push(record.clone()),
        }
        if let Err(error) = settings.save_compute_providers(records) {
            if previous.is_none() {
                let _ = self.secrets.delete(&record.id);
                let _ = self.secrets.delete(&passphrase_id(&record.id));
            }
            return Err(stored(error));
        }
        Ok(record)
    }

    /// Change one stored record.
    pub fn update(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
        change: impl FnOnce(&mut ProviderRecord),
    ) -> Result<ProviderRecord, ComputeError> {
        let mut records = self.list(settings)?;
        let record = records
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or_else(|| ComputeError::new(ERR_PROVIDER_MISSING, "No such provider."))?;
        change(record);
        let changed = record.clone();
        settings.save_compute_providers(records).map_err(stored)?;
        Ok(changed)
    }

    pub fn remove(&self, settings: &GlobalSettingsStore, id: &str) -> Result<(), ComputeError> {
        let mut records = self.list(settings)?;
        records.retain(|r| r.id != id);
        self.secrets.delete(id).map_err(|_| vault())?;
        self.secrets.delete(&passphrase_id(id)).map_err(|_| vault())?;
        settings.save_compute_providers(records).map_err(stored)
    }
}

/// The record an input describes, or why it is not valid.
fn validate(
    input: &ProviderInput,
    previous: Option<&ProviderRecord>,
) -> Result<ProviderRecord, ComputeError> {
    let label = input.label.trim();
    if label.is_empty() {
        return Err(invalid("Enter a label."));
    }
    if previous.is_some_and(|p| p.kind != input.kind) {
        return Err(invalid("The kind of a provider cannot change."));
    }
    let or = |value: u32, default: u32| if value == 0 { default } else { value };
    let text = |value: &str, default: &str| {
        let value = value.trim();
        if value.is_empty() {
            default.to_string()
        } else {
            value.to_string()
        }
    };
    let lifetime = or(input.max_lifetime_minutes, DEFAULT_LIFETIME_MINUTES);
    if lifetime > MAX_LIFETIME_MINUTES {
        return Err(invalid("The maximum lifetime is at most 24 hours."));
    }
    let mut record = ProviderRecord {
        id: previous
            .map(|p| p.id.clone())
            .unwrap_or_else(|| format!("cp-{}", crate::notes::new_note_id())),
        label: label.to_string(),
        kind: input.kind,
        destroy_when: input.destroy_when,
        idle_timeout_minutes: or(input.idle_timeout_minutes, DEFAULT_IDLE_MINUTES),
        max_lifetime_minutes: lifetime,
        max_machines: or(input.max_machines, DEFAULT_MAX_MACHINES),
        masked_hint: previous.map(|p| p.masked_hint.clone()).unwrap_or_default(),
        ..Default::default()
    };
    match input.kind {
        ProviderKind::Ssh => {
            record.max_runs = input.max_runs.filter(|runs| *runs > 0);
            record.host = input.host.trim().to_string();
            record.user = input.user.trim().to_string();
            record.port = if input.port == 0 { 22 } else { input.port };
            record.auth = input.auth;
            record.key_path = match input.auth {
                SshAuth::KeyFile => input.key_path.trim().to_string(),
                _ => String::new(),
            };
            if input.auth == SshAuth::KeyFile && record.key_path.is_empty() {
                return Err(invalid("Enter the path of the private key."));
            }
            record.jump_host_id = input.jump_host_id.clone().filter(|id| !id.is_empty());
            if record.jump_host_id.as_ref() == Some(&record.id) {
                return Err(invalid("A host cannot be its own jump host."));
            }
            let bad = |s: &str| s.is_empty() || s.chars().any(char::is_whitespace);
            if bad(&record.host) || bad(&record.user) {
                return Err(invalid("Enter a host and a user, with no spaces."));
            }
            // The confirmed key stays only for the same host and port.
            record.host_fingerprint = previous
                .filter(|p| p.host == record.host && p.port == record.port)
                .and_then(|p| p.host_fingerprint.clone());
        }
        ProviderKind::Hetzner => {
            record.server_type = text(&input.server_type, hetzner::DEFAULT_SERVER_TYPE);
            record.location = text(&input.location, hetzner::DEFAULT_LOCATION);
            record.image = text(&input.image, hetzner::DEFAULT_IMAGE);
            record.port = 22;
            record.user = "root".to_string();
            let plain = |s: &str| {
                s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            };
            if !plain(&record.server_type) || !plain(&record.location) || !plain(&record.image) {
                return Err(invalid("Use letters, digits, and dashes in the server settings."));
            }
            record.architecture = previous
                .filter(|p| p.server_type == record.server_type)
                .and_then(|p| p.architecture.clone());
            // A change of the price or of the limits asks for a new confirmation.
            record.confirmed_price = previous
                .filter(|p| {
                    p.server_type == record.server_type
                        && p.location == record.location
                        && p.idle_timeout_minutes == record.idle_timeout_minutes
                        && p.max_lifetime_minutes == record.max_lifetime_minutes
                        && p.max_machines == record.max_machines
                })
                .and_then(|p| p.confirmed_price.clone());
        }
    }
    Ok(record)
}
