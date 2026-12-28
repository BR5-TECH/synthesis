//! The provider registry: records in the user-global store, secrets in the
//! application secret vault (CPV-FR-REGI, CPV-FR-VALT).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::aws::{self, login::Login, AwsSettings};
use super::hetzner;
use super::provider::{ComputeProvider, PriceQuote, SshHost};
use super::sign_ins::SignIns;
use super::size::{self, DiskSize, MachineSize};
use super::{
    keys, ComputeError, DEFAULT_IDLE_MINUTES, DEFAULT_LIFETIME_MINUTES, DEFAULT_MAX_MACHINES,
    ERR_LOGIN, ERR_PROVIDER_INVALID, ERR_PROVIDER_IN_USE, ERR_PROVIDER_MISSING, ERR_STORE,
    ERR_VAULT, MAX_LIFETIME_MINUTES,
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
    Aws,
}

/// CPV-FR-BILL: what a machine that is powered off costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PoweredOff {
    Full,
    DiskOnly,
}

/// CPV-FR-BILL: how the vendor counts the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BillingStep {
    Hour,
    Second,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Billing {
    pub powered_off: PoweredOff,
    pub step: BillingStep,
}

impl ProviderKind {
    /// CPV-FR-ONEP: whether the application creates and destroys the machines
    /// of this kind. Run logic asks this and names no vendor.
    pub fn provisions(self) -> bool {
        match self {
            ProviderKind::Ssh => false,
            ProviderKind::Hetzner | ProviderKind::Aws => true,
        }
    }

    /// CPV-FR-BILL. `None` where the application makes no machines.
    pub fn billing(self) -> Option<Billing> {
        let (powered_off, step) = match self {
            ProviderKind::Ssh => return None,
            ProviderKind::Hetzner => (PoweredOff::Full, BillingStep::Hour),
            ProviderKind::Aws => (PoweredOff::DiskOnly, BillingStep::Second),
        };
        Some(Billing { powered_off, step })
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
    /// CPV-FR-WQZD: each key that this computer has. `key_path` comes first.
    Automatic,
    /// The private key is in a file of this computer and is read at each use.
    KeyFile,
    /// The SSH agent of this computer signs.
    Agent,
    /// CPV-FR-MVJK: the host knows the author from the tailnet.
    Tailscale,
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
    /// The file of [`SshAuth::KeyFile`], and optional for [`SshAuth::Automatic`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key_path: String,
    /// The SSH host that a connection goes through.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jump_host_id: Option<String>,
    /// CPV-FR-JXME: the program that carries a connection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_command: Option<String>,
    /// CPV-FR-HKEY: the confirmed host key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_fingerprint: Option<String>,
    pub server_type: String,
    /// MSZ-FR-XJMK: `None` where the server type fixes the disk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk: Option<DiskSize>,
    pub location: String,
    pub image: String,
    /// AWP-FR-OWLF: the settings of an `aws` provider.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aws: Option<AwsSettings>,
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
    /// MSZ-FR-UGBM: a project gave this copy its size and its price.
    #[serde(skip)]
    pub sized_by_project: bool,
}

/// CLH-FR-EHCZ: the start of the id of an SSH host that is a cloud host. The id
/// says it, and no field does, because an earlier build that saves the records
/// drops a field that it does not know.
const CLOUD_HOST_PREFIX: &str = "clh-";

/// The id of the SSH host of a cloud host.
pub fn cloud_host_ssh_id(host: &str) -> String {
    format!("{CLOUD_HOST_PREFIX}{host}")
}

/// CLH-FR-EHCZ: whether the SSH host is a cloud host, which is no executor and
/// in no list of hosts.
pub fn is_cloud_host(id: &str) -> bool {
    id.starts_with(CLOUD_HOST_PREFIX)
}

/// CLH-FR-EHCZ: the refusal of a change of such a host alone.
pub(super) fn not_a_cloud_host(id: &str) -> Result<(), ComputeError> {
    match is_cloud_host(id) {
        true => Err(ComputeError::new(
            ERR_PROVIDER_IN_USE,
            "This SSH host belongs to a cloud host. Change or delete the cloud host.",
        )),
        false => Ok(()),
    }
}

/// A record as a surface reads it: with the fact that its kind gives.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderView {
    #[serde(flatten)]
    pub record: ProviderRecord,
    pub provisions: bool,
    pub billing: Option<Billing>,
    /// AWP-FR-QVEK: the author must sign in again.
    pub login_required: bool,
}

impl From<ProviderRecord> for ProviderView {
    fn from(record: ProviderRecord) -> Self {
        let (provisions, billing) = (record.kind.provisions(), record.kind.billing());
        Self { record, provisions, billing, login_required: false }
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
    pub proxy_command: Option<String>,
    pub server_type: String,
    pub disk: Option<DiskSize>,
    pub location: String,
    pub image: String,
    pub destroy_when: DestroyWhen,
    pub idle_timeout_minutes: u32,
    pub max_lifetime_minutes: u32,
    pub max_machines: u32,
    pub max_runs: Option<u32>,
    pub secret: Option<String>,
    pub passphrase: Option<String>,
    pub aws: Option<AwsSettings>,
    /// AWP-FR-WXNB: the completed sign-in that the provider uses from now.
    pub sign_in_id: Option<String>,
}

const LONGEST_PROXY_COMMAND: usize = 4096;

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
        ProviderKind::Hetzner => Arc::new(hetzner::adapter(
            registry.secret(&record.id)?,
            &record.server_type,
            &record.location,
            &record.image,
        )),
        ProviderKind::Aws => Arc::new(aws::adapter(
            registry.login(&record.id)?,
            record.aws.clone().unwrap_or_default(),
            &record.location,
            record.size(),
            &record.image,
        )),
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
    pub sign_ins: SignIns,
    /// Held from the read of the records to their write.
    writes: std::sync::Mutex<()>,
}

impl Registry {
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            secrets,
            adapters: Arc::new(vendor_adapter),
            sign_ins: SignIns::default(),
            known: Default::default(),
            writes: Default::default(),
        }
    }

    pub fn list(
        &self,
        settings: &GlobalSettingsStore,
    ) -> Result<Vec<ProviderRecord>, ComputeError> {
        let records = settings.load_compute_providers().map_err(stored)?;
        self.remember(records.clone());
        Ok(records)
    }

    fn writes(&self) -> std::sync::MutexGuard<'_, ()> {
        self.writes.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn remember(&self, records: Vec<ProviderRecord>) {
        *self.known.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = records;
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
                "The compute provider of this project is not in Settings → Machines → Compute. Choose another one.",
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
        self.lent(secrets).adapter(record)
    }

    /// The adapter of a record with a sign-in that is not stored.
    pub fn adapter_with_sign_in(
        &self,
        record: &ProviderRecord,
        sign_in_id: &str,
    ) -> Result<Arc<dyn ComputeProvider>, ComputeError> {
        let lent = self.lent(self.secrets.clone());
        lent.sign_ins.put(&record.id, self.held_sign_in(sign_in_id)?);
        lent.adapter(record)
    }

    /// The same adapters over other credentials.
    fn lent(&self, secrets: Arc<dyn SecretStore>) -> Registry {
        Registry {
            secrets,
            adapters: self.adapters.clone(),
            sign_ins: SignIns::default(),
            known: Default::default(),
            writes: Default::default(),
        }
    }

    pub fn held_sign_in(&self, id: &str) -> Result<Arc<Login>, ComputeError> {
        self.sign_ins.held(id).ok_or_else(|| {
            ComputeError::new(ERR_LOGIN, "This sign-in is not here any more. Sign in again.")
        })
    }

    /// The stored login of a provider.
    fn login(&self, id: &str) -> Result<Arc<Login>, ComputeError> {
        self.sign_ins.of(id, || {
            let text = self.secrets.get(id).map_err(|_| vault())?;
            Ok(Login::open((self.secrets.clone(), id.to_string()), text.as_deref(), None))
        })
    }

    /// A record as a surface reads it.
    pub fn view(&self, record: ProviderRecord) -> ProviderView {
        let login_required = self.sign_ins.is_refused(&record.id);
        ProviderView { login_required, ..ProviderView::from(record) }
    }

    /// The record that `input` makes, with no change of the store.
    pub fn candidate(
        &self,
        settings: &GlobalSettingsStore,
        input: &ProviderInput,
    ) -> Result<ProviderRecord, ComputeError> {
        let previous = match &input.id {
            Some(id) => Some(self.get(settings, id)?),
            None => None,
        };
        let mut record = validate(input, previous.as_ref())?;
        if let Some(aws) = &mut record.aws {
            // The login says where it is from, and not the form.
            (aws.start_url, aws.sso_region) = match (&input.sign_in_id, &previous) {
                (Some(id), _) => self.held_sign_in(id)?.origin(),
                (None, Some(ProviderRecord { aws: Some(before), .. })) => {
                    (before.start_url.clone(), before.sso_region.clone())
                }
                (None, _) => return Err(invalid("Sign in to AWS first.")),
            };
        }
        Ok(record)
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
        let _write = self.writes();
        let mut records = self.list(settings)?;
        let is_new = input.id.is_none();
        let mut record = self.candidate(settings, &input)?;
        // A login is no text that the author enters.
        let secret = input
            .secret
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && input.kind != ProviderKind::Aws);
        let passphrase = input.passphrase.as_deref().filter(|s| !s.is_empty());
        let previous = records.iter().find(|known| Some(&known.id) == input.id.as_ref());
        let stored_key = input.kind != ProviderKind::Ssh || input.auth == SshAuth::StoredKey;
        let had_key =
            previous.is_some_and(|p| p.kind != ProviderKind::Ssh || p.auth == SshAuth::StoredKey);
        let secret = secret.filter(|_| stored_key);
        let reads_files = matches!(input.auth, SshAuth::KeyFile | SshAuth::Automatic);
        if !stored_key {
            record.masked_hint = match input.auth {
                SshAuth::Automatic if record.key_path.is_empty() => {
                    "keys of the computer".to_string()
                }
                SshAuth::Agent => "SSH agent".to_string(),
                SshAuth::Tailscale => "Tailscale SSH".to_string(),
                _ => record.key_path.clone(),
            };
            self.secrets.delete(&record.id).map_err(|_| vault())?;
            match passphrase {
                Some(passphrase) if reads_files => {
                    self.secrets.set(&passphrase_id(&record.id), passphrase).map_err(|_| vault())?
                }
                _ if !reads_files => {
                    self.secrets.delete(&passphrase_id(&record.id)).map_err(|_| vault())?
                }
                _ => {}
            }
        }
        if stored_key && !had_key && secret.is_none() {
            match input.kind {
                ProviderKind::Ssh => return Err(invalid("Enter the private key of the SSH user.")),
                ProviderKind::Hetzner => return Err(invalid("Enter the API token.")),
                ProviderKind::Aws => {}
            }
        }
        if let Some(secret) = secret {
            record.masked_hint = match record.kind {
                ProviderKind::Ssh => {
                    // A key file ends with a new line, which the trim removed.
                    keys::key_hint(&keys::decode(&format!("{secret}\n"), passphrase)?)
                }
                ProviderKind::Hetzner | ProviderKind::Aws => {
                    crate::github_tokens::mask_hint(secret)
                }
            };
            let text = match record.kind {
                ProviderKind::Ssh => format!("{secret}\n"),
                ProviderKind::Hetzner | ProviderKind::Aws => secret.to_string(),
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
        let login = input.sign_in_id.as_deref().filter(|_| record.kind == ProviderKind::Aws);
        if let Some(login) = login.map(|id| self.held_sign_in(id)).transpose()? {
            // The login before it writes no more, so it cannot replace this one
            // in the vault.
            if let Some(before) = self.sign_ins.put(&record.id, login.clone()) {
                before.release();
            }
            if let Err(error) = login.keep((self.secrets.clone(), record.id.clone())) {
                self.sign_ins.drop_provider(&record.id);
                return Err(error);
            }
        }
        match records.iter_mut().find(|r| r.id == record.id) {
            Some(slot) => *slot = record.clone(),
            None => records.push(record.clone()),
        }
        if let Err(error) = settings.save_compute_providers(records) {
            if is_new {
                self.sign_ins.drop_provider(&record.id);
                let _ = self.secrets.delete(&record.id);
                let _ = self.secrets.delete(&passphrase_id(&record.id));
            }
            return Err(stored(error));
        }
        Ok(record)
    }

    /// CLH-FR-EHCZ: add the SSH host of a cloud host, or replace it. Its key is in
    /// the vault already.
    pub fn put_cloud_host(
        &self,
        settings: &GlobalSettingsStore,
        record: ProviderRecord,
    ) -> Result<(), ComputeError> {
        let _write = self.writes();
        let mut records = self.list(settings)?;
        records.retain(|known| known.id != record.id);
        records.push(record);
        settings.save_compute_providers(records.clone()).map_err(stored)?;
        self.remember(records);
        Ok(())
    }

    /// Change one stored record.
    pub fn update(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
        change: impl FnOnce(&mut ProviderRecord),
    ) -> Result<ProviderRecord, ComputeError> {
        let _write = self.writes();
        let mut records = self.list(settings)?;
        let record = records
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or_else(|| ComputeError::new(ERR_PROVIDER_MISSING, "No such provider."))?;
        change(record);
        let changed = record.clone();
        settings.save_compute_providers(records.clone()).map_err(stored)?;
        // The next connection can go through this host.
        self.remember(records);
        Ok(changed)
    }

    pub fn remove(&self, settings: &GlobalSettingsStore, id: &str) -> Result<(), ComputeError> {
        let _write = self.writes();
        let mut records = self.list(settings)?;
        records.retain(|r| r.id != id);
        if let Some(login) = self.sign_ins.drop_provider(id) {
            login.release();
        }
        self.secrets.delete(id).map_err(|_| vault())?;
        self.secrets.delete(&passphrase_id(id)).map_err(|_| vault())?;
        settings.save_compute_providers(records).map_err(stored)
    }
}

/// AWP-FR-OWLF, AWP-FR-WQQT.
fn checked_aws(
    settings: AwsSettings,
    region: &str,
    image: &str,
) -> Result<AwsSettings, ComputeError> {
    let word = |text: &str| {
        !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "+=,.@_-".contains(c))
    };
    let id = |text: &str, prefix: &str| {
        let rest = text.strip_prefix(prefix);
        rest.is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric()))
    };
    let settings = AwsSettings {
        account_id: settings.account_id.trim().to_string(),
        account_name: settings.account_name.trim().to_string(),
        role_name: settings.role_name.trim().to_string(),
        subnet_id: settings.subnet_id.trim().to_string(),
        disk_gb: 0,
        ..settings
    };
    let digits = settings.account_id.chars().all(|c| c.is_ascii_digit());
    if settings.account_id.len() != 12 || !digits || !word(&settings.role_name) {
        return Err(invalid("Choose an AWS account and a role."));
    }
    if !aws::is_region(region) {
        return Err(invalid("Enter an AWS region, for example us-east-1."));
    }
    if image != aws::DEFAULT_IMAGE && !id(image, "ami-") {
        return Err(invalid("Enter the image ubuntu-24.04, or the id of an AMI."));
    }
    if !settings.subnet_id.is_empty() && !id(&settings.subnet_id, "subnet-") {
        return Err(invalid("Enter the id of a subnet, which starts with subnet-."));
    }
    Ok(settings)
}

/// CPV-FR-UJNO: the user account of this computer, as `ssh` uses it.
pub(super) fn local_user() -> String {
    let named = |name: &str| std::env::var(name).ok().filter(|user| !user.is_empty());
    let home = || Some(dirs::home_dir()?.file_name()?.to_string_lossy().into_owned());
    ["USER", "LOGNAME", "USERNAME"].into_iter().find_map(named).or_else(home).unwrap_or_default()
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
            record.user = match input.user.trim() {
                "" => local_user(),
                user => user.to_string(),
            };
            record.port = if input.port == 0 { 22 } else { input.port };
            record.auth = input.auth;
            record.key_path = match input.auth {
                SshAuth::KeyFile | SshAuth::Automatic => input.key_path.trim().to_string(),
                _ => String::new(),
            };
            if input.auth == SshAuth::KeyFile && record.key_path.is_empty() {
                return Err(invalid("Enter the path of the private key."));
            }
            record.jump_host_id = input.jump_host_id.clone().filter(|id| !id.is_empty());
            if record.jump_host_id.as_ref() == Some(&record.id) {
                return Err(invalid("A host cannot be its own jump host."));
            }
            let command = input.proxy_command.as_deref().map(str::trim).unwrap_or_default();
            record.proxy_command = Some(command.to_string()).filter(|text| !text.is_empty());
            if record.proxy_command.is_some() && record.jump_host_id.is_some() {
                return Err(invalid("Use a jump host or a proxy command, and not both."));
            }
            if command.len() > LONGEST_PROXY_COMMAND || command.contains(['\n', '\r', '\0']) {
                return Err(invalid("Enter the proxy command in one line."));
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
        ProviderKind::Hetzner | ProviderKind::Aws => {
            let entered = MachineSize { server_type: input.server_type.clone(), disk: input.disk };
            let size = size::checked(input.kind, &entered)?;
            let facts = input.kind.facts();
            record.server_type = size.server_type;
            record.disk = size.disk;
            record.location = text(&input.location, facts.map_or("", |facts| facts.location));
            record.image = text(&input.image, facts.map_or("", |facts| facts.image));
            record.port = 22;
            record.user = "root".to_string();
            if !size::is_plain(&record.location) || !size::is_plain(&record.image) {
                return Err(invalid("Use letters, digits, and dashes in the server settings."));
            }
            if input.kind == ProviderKind::Aws {
                let settings = input.aws.clone().unwrap_or_default();
                record.aws = Some(checked_aws(settings, &record.location, &record.image)?);
            }
            record.architecture = previous
                .filter(|p| p.server_type == record.server_type)
                .and_then(|p| p.architecture.clone());
            // A change of the price or of the limits asks for a new confirmation.
            record.confirmed_price = previous
                .filter(|p| p.spend_terms() == record.spend_terms())
                .and_then(|p| p.confirmed_price.clone());
        }
    }
    Ok(record)
}
