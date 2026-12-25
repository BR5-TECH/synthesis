//! The executors that cannot take a run now (`EXP-executor-pool.md`
//! EXP-FR-ASID). The state is in memory: after a start each executor gets a
//! new try.

use std::sync::{Mutex, MutexGuard};

use futures_util::future::join_all;

use super::manager::ComputeManager;
use super::registry::ProviderRecord;
use super::{
    ComputeError, ERR_CANCELLED, ERR_CAPACITY, ERR_CODEX_LOGIN, ERR_DEVCONTAINER,
    ERR_HOST_KEY_MISMATCH, ERR_HOST_KEY_UNCONFIRMED, ERR_IMAGE_ARCH, ERR_IMAGE_MISSING,
    ERR_IMAGE_PREPARE, ERR_LOGIN, ERR_MACHINE_LIMIT, ERR_NOT_READY, ERR_PERMISSION,
    ERR_PROVIDER_INVALID, ERR_PROVIDER_MISSING, ERR_PROVISIONING_FAILED, ERR_SETUP, ERR_SPEND,
    ERR_SSH_AGENT, ERR_SSH_APPROVAL, ERR_SSH_AUTH, ERR_SSH_KEY_LOCKED, ERR_SSH_UNREACHABLE,
    ERR_TIMEOUT, ERR_TOKEN_REJECTED, ERR_TOOL_MISSING,
};

/// EXP-FR-DOWN: how long a provider of VMs rests before the next try.
const VM_REST_MS: u64 = 5 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsideKind {
    /// EXP-FR-DOWN: a new try can succeed with no act of the author.
    NoAnswer,
    /// EXP-FR-REFS: the author must correct something.
    Refused,
}

/// What a failure of a machine means for the next runs. `None` where it says
/// nothing of the executor, such as a cancel or lost edits.
pub fn aside_kind(code: &str) -> Option<AsideKind> {
    match code {
        ERR_SSH_UNREACHABLE
        | ERR_TIMEOUT
        | ERR_CAPACITY
        | ERR_PROVISIONING_FAILED
        | ERR_MACHINE_LIMIT => Some(AsideKind::NoAnswer),
        // On the laptop the agent comes back. A service on a host has none.
        ERR_SSH_AGENT if cfg!(feature = "desktop") => Some(AsideKind::NoAnswer),
        ERR_SSH_AGENT
        | ERR_TOKEN_REJECTED
        | ERR_LOGIN
        | ERR_PERMISSION
        | ERR_SSH_AUTH
        | ERR_SSH_KEY_LOCKED
        | ERR_SSH_APPROVAL
        | ERR_HOST_KEY_MISMATCH
        | ERR_HOST_KEY_UNCONFIRMED
        | ERR_NOT_READY
        | ERR_SETUP
        | ERR_IMAGE_MISSING
        | ERR_IMAGE_ARCH
        | ERR_IMAGE_PREPARE
        | ERR_TOOL_MISSING
        | ERR_SPEND
        | ERR_PROVIDER_MISSING
        | ERR_PROVIDER_INVALID
        | ERR_CODEX_LOGIN
        | ERR_DEVCONTAINER => Some(AsideKind::Refused),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetAside {
    pub provider_id: String,
    /// The one project that it is set aside for. `None` for every project.
    pub project_key: Option<String>,
    pub kind: AsideKind,
    pub code: &'static str,
    pub message: String,
    /// The instant of the next try of the application.
    pub retry_at_ms: u64,
}

#[derive(Default)]
pub struct SetAsides {
    held: Mutex<Vec<SetAside>>,
    /// EXP-FR-OVDN: the providers whose last refusal an act of the author ended,
    /// each with its project where the act was for one project.
    corrected: Mutex<Vec<(String, Option<String>)>>,
}

impl SetAsides {
    fn lock(&self) -> MutexGuard<'_, Vec<SetAside>> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn corrections(&self) -> MutexGuard<'_, Vec<(String, Option<String>)>> {
        self.corrected.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// EXP-FR-OVDN: the author removed the cause of a refusal. `project_key` is
    /// `None` where that is so for each project.
    pub fn correct(&self, provider_id: &str, project_key: Option<&str>) {
        self.lock().retain(|s| {
            s.provider_id != provider_id
                || (project_key.is_some() && s.project_key.as_deref() != project_key)
        });
        let next = (provider_id.to_string(), project_key.map(str::to_string));
        let mut corrected = self.corrections();
        if !corrected.contains(&next) {
            corrected.push(next);
        }
    }

    /// Whether a run that the executor refused can go on there by itself.
    pub fn is_corrected(&self, provider_id: &str, project_key: &str) -> bool {
        self.of(provider_id, project_key).is_none()
            && self.corrections().iter().any(|(id, project)| {
                id == provider_id && project.as_deref().is_none_or(|key| key == project_key)
            })
    }

    /// EXP-FR-ASID: note a failure. `tries` counts the stops of one run on this
    /// executor in a row, so a machine that answers and fails again is tried
    /// less often. Gives whether the executor is set aside.
    pub fn note(
        &self,
        provider: &ProviderRecord,
        project_key: &str,
        failure: &ComputeError,
        tries: u32,
        now_ms: u64,
    ) -> bool {
        let Some(kind) = aside_kind(failure.code) else { return false };
        let rest = if provider.kind.provisions() { VM_REST_MS } else { 0 };
        let next = SetAside {
            provider_id: provider.id.clone(),
            project_key: (kind == AsideKind::Refused).then(|| project_key.to_string()),
            kind,
            code: failure.code,
            message: failure.message.clone(),
            retry_at_ms: now_ms + rest + u64::from(tries.saturating_sub(1).min(10)) * 60_000,
        };
        self.corrections().retain(|(id, project)| {
            id != &next.provider_id || project.as_deref().is_some_and(|key| key != project_key)
        });
        let mut held = self.lock();
        held.retain(|s| s.provider_id != next.provider_id || s.project_key != next.project_key);
        held.push(next);
        true
    }

    /// Why `provider_id` takes no new run of the project.
    pub fn of(&self, provider_id: &str, project_key: &str) -> Option<SetAside> {
        self.lock()
            .iter()
            .find(|s| {
                s.provider_id == provider_id
                    && s.project_key.as_deref().is_none_or(|key| key == project_key)
            })
            .cloned()
    }

    /// EXP-FR-REFS: the author saved the pool of the project.
    pub fn forget_refusals(&self, project_key: &str) {
        self.lock().retain(|s| s.project_key.as_deref() != Some(project_key));
    }

    fn due(&self, now_ms: u64) -> Vec<String> {
        let held = self.lock();
        let due = held.iter().filter(|s| s.kind == AsideKind::NoAnswer && s.retry_at_ms <= now_ms);
        due.map(|s| s.provider_id.clone()).collect()
    }

    fn answered(&self, provider_id: &str) {
        self.lock().retain(|s| s.provider_id != provider_id || s.kind != AsideKind::NoAnswer);
    }
}

impl ComputeManager {
    /// EXP-FR-DOWN: try each executor that did not answer. An executor that
    /// answers with another failure answered: the next turn tells the author.
    /// Gives whether one is back.
    pub async fn retry_set_aside(&self, providers: &[ProviderRecord]) -> bool {
        let tries = self.aside.due((self.now_ms)()).into_iter().map(|id| async move {
            let provider = providers.iter().find(|p| p.id == id);
            let back = match provider {
                None => true,
                Some(provider) => match self.try_provider(provider).await {
                    Ok(()) => true,
                    Err(error) if error.code == ERR_CANCELLED => false,
                    Err(error) => aside_kind(error.code) != Some(AsideKind::NoAnswer),
                },
            };
            if back {
                self.aside.answered(&id);
                super::manager::log_info("executor answers again", &id, "ok");
            }
            back
        });
        join_all(tries).await.contains(&true)
    }

    async fn try_provider(&self, provider: &ProviderRecord) -> Result<(), ComputeError> {
        if provider.kind.provisions() {
            let adapter = self.registry.adapter(provider)?;
            return super::manager::blocking(move || adapter.quote().map(|_| ())).await;
        }
        let target = self.host_target(provider)?;
        self.connector.connect(&target).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::{ERR_EDITS_LEFT, ERR_MACHINE_DESTROYED, ERR_REMOTE_COMMAND};

    // EXP-FR-DOWN, EXP-FR-REFS, EXP-FR-STAY: what each failure says of the
    // executor.
    #[test]
    fn each_failure_has_one_meaning_for_the_executor() {
        for (kind, codes) in [
            (
                Some(AsideKind::NoAnswer),
                &[
                    ERR_SSH_UNREACHABLE,
                    ERR_TIMEOUT,
                    ERR_CAPACITY,
                    ERR_PROVISIONING_FAILED,
                    ERR_MACHINE_LIMIT,
                ][..],
            ),
            (
                Some(AsideKind::Refused),
                &[
                    ERR_TOKEN_REJECTED,
                    ERR_SSH_AUTH,
                    ERR_SSH_APPROVAL,
                    ERR_HOST_KEY_MISMATCH,
                    ERR_IMAGE_MISSING,
                ],
            ),
            (None, &[ERR_CANCELLED, ERR_MACHINE_DESTROYED, ERR_EDITS_LEFT, ERR_REMOTE_COMMAND, ""]),
        ] {
            for code in codes {
                assert_eq!(aside_kind(code), kind, "{code}");
            }
        }
    }
}
