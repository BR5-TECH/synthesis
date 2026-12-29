//! A connection that the author looks at: the question of a host key, for the
//! host and for each jump host before it (CPV-FR-HKEY, CPV-FR-NYBS).

use serde::Serialize;

use super::keys::HostKey;
use super::known_hosts::{is_revoked, verdict, Verdict};
use super::login::Asks;
use super::manager::ComputeManager;
use super::registry::{not_a_cloud_host, ProviderRecord};
use super::ssh::{connect_for, SshShell};
use super::{
    ComputeError, ERR_HOST_KEY_MISMATCH, ERR_HOST_KEY_UNCONFIRMED, ERR_PROVIDER_INVALID,
    ERR_SSH_AUTH, ERR_SSH_KEY_LOCKED,
};
use crate::global_settings::GlobalSettingsStore;

/// The host that a question is of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KeyHost {
    pub id: String,
    pub label: String,
}

impl KeyHost {
    fn of(host: &ProviderRecord) -> Self {
        Self { id: host.id.clone(), label: host.label.clone() }
    }
}

/// What the author must confirm before a connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KeyQuestion {
    #[serde(rename = "keyHost")]
    pub host: KeyHost,
    pub fingerprint: String,
    /// CPV-FR-DKZE, CPV-FR-MISM: the author accepted another key for this host
    /// before.
    #[serde(rename = "keyDiffers")]
    pub differs: bool,
}

pub struct Refused {
    pub error: ComputeError,
    pub question: Option<KeyQuestion>,
    /// RNC-FR-VOKH: the host that refused the sign-in.
    pub sign_in_host: Option<KeyHost>,
}

impl From<ComputeError> for Refused {
    fn from(error: ComputeError) -> Self {
        Self { error, question: None, sign_in_host: None }
    }
}

fn question(host: &ProviderRecord, key: HostKey, differs: bool) -> Option<KeyQuestion> {
    Some(KeyQuestion { host: KeyHost::of(host), fingerprint: key.fingerprint, differs })
}

/// The jump hosts before a host and the host itself, the first one of the way
/// first.
fn way(manager: &ComputeManager, host: &ProviderRecord) -> Vec<ProviderRecord> {
    let mut hosts = vec![host.clone()];
    while let Some(jump) = hosts.last().and_then(|host| host.jump_host_id.clone()) {
        match manager.registry.jump_host(&jump) {
            // `host_target` refuses a longer way, and a ring.
            Some(jump) if hosts.len() < 6 => hosts.push(jump),
            _ => break,
        }
    }
    hosts.reverse();
    hosts
}

/// Connect to a host for an author who looks at it. `known` is the text of the
/// known hosts file.
// Reason: the error holds the question for the author, and one look returns it one time.
#[allow(clippy::result_large_err)]
pub async fn look(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    id: &str,
    known: &str,
    asks: Asks<'_>,
) -> Result<SshShell, Refused> {
    let provider = manager.registry.get(settings, id)?;
    for host in way(manager, &provider) {
        // CPV-FR-DKZE: also a key that was confirmed before the author revoked it.
        if let Some(pinned) = &host.host_fingerprint {
            match is_revoked(known, &host.host, host.port, pinned) {
                true => return Err(revoked(&host).into()),
                false => continue,
            }
        }
        let host = &host;
        let Err((error, key)) = connect_for(&manager.host_target(host)?, Some(asks)).await else {
            continue;
        };
        let Some(key) = key.filter(|_| error.code == ERR_HOST_KEY_UNCONFIRMED) else {
            // It is of a jump host whose key is confirmed.
            return Err(refusal(manager, host, error, None, asks).await);
        };
        let says = verdict(known, &host.host, host.port, &key);
        match says {
            // CPV-FR-GLRT.
            Verdict::Known => {
                manager.registry.update(settings, &host.id, |record| {
                    record.host_fingerprint = Some(key.fingerprint);
                })?;
                super::manager::log_info("host key was known", &host.id, "ok");
            }
            // CPV-FR-DKZE.
            Verdict::Revoked => return Err(revoked(host).into()),
            Verdict::Unknown | Verdict::Differs => {
                let question = question(host, key, says == Verdict::Differs);
                return Err(Refused { question, ..error.into() });
            }
        }
    }
    // The keys are stored now, so the target has them.
    let provider = manager.registry.get(settings, id)?;
    match connect_for(&manager.host_target(&provider)?, Some(asks)).await {
        Ok(shell) => Ok(shell),
        Err((error, key)) => Err(refusal(manager, &provider, error, key, asks).await),
    }
}

fn revoked(host: &ProviderRecord) -> ComputeError {
    ComputeError::new(
        ERR_HOST_KEY_MISMATCH,
        format!(
            "The key of {} is revoked in your ~/.ssh/known_hosts. Synthesis does not connect to it.",
            host.label
        ),
    )
}

/// Which host of the way to `provider` a failure is of, and what the author can
/// do. `key` is the one that `provider` itself showed.
async fn refusal(
    manager: &ComputeManager,
    provider: &ProviderRecord,
    error: ComputeError,
    key: Option<HostKey>,
    asks: Asks<'_>,
) -> Refused {
    if error.code == ERR_HOST_KEY_MISMATCH {
        let question = match key {
            Some(key) => question(provider, key, true),
            None => changed_on_the_way(manager, provider, asks).await,
        };
        return Refused { question, ..error.into() };
    }
    let sign_in_host = who_refused(manager, provider, &error, asks).await;
    Refused { sign_in_host, ..error.into() }
}

/// The host that refused the sign-in. A jump host comes before the host.
async fn who_refused(
    manager: &ComputeManager,
    provider: &ProviderRecord,
    error: &ComputeError,
    asks: Asks<'_>,
) -> Option<KeyHost> {
    let is_refusal =
        |error: &ComputeError| [ERR_SSH_AUTH, ERR_SSH_KEY_LOCKED].contains(&error.code);
    if !is_refusal(error) {
        return None;
    }
    let mut hosts = way(manager, provider);
    let last = hosts.pop()?;
    for host in hosts {
        let target = manager.host_target(&host).ok()?;
        if connect_for(&target, Some(asks)).await.is_err_and(|(error, _)| is_refusal(&error)) {
            return Some(KeyHost::of(&host));
        }
    }
    Some(KeyHost::of(&last))
}

/// The first jump host that shows another key than its confirmed one.
async fn changed_on_the_way(
    manager: &ComputeManager,
    provider: &ProviderRecord,
    asks: Asks<'_>,
) -> Option<KeyQuestion> {
    for host in way(manager, provider) {
        let target = manager.host_target(&host).ok()?;
        if let Err((error, Some(key))) = connect_for(&target, Some(asks)).await {
            if error.code == ERR_HOST_KEY_MISMATCH {
                return question(&host, key, true);
            }
        }
    }
    None
}

/// Store the key that the author confirmed, on the host that it is of.
pub fn confirm(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    id: &str,
    fingerprint: &str,
) -> Result<ProviderRecord, ComputeError> {
    if !fingerprint.starts_with("SHA256:") {
        return Err(ComputeError::new(ERR_PROVIDER_INVALID, "This is no host key fingerprint."));
    }
    // CLH-FR-EHCZ: the application itself read the key of a cloud host.
    not_a_cloud_host(id)?;
    manager.registry.update(settings, id, |record| {
        record.host_fingerprint = Some(fingerprint.to_string());
    })
}
