//! Compute providers: the machines that a remote implementation run uses.
//!
//! Specification: `specifications/core/CPV-compute-providers.md`.

pub mod aws;
pub mod cloud_init;
pub mod commands;
pub mod config_hosts;
pub mod folders;
pub mod hetzner;
pub mod host_keys;
pub mod host_tools;
pub mod hosts;
pub mod keys;
pub mod known_hosts;
pub mod ledger;
pub mod login;
pub mod manager;
pub mod notices;
pub mod provider;
pub mod proxy;
pub mod quit;
pub mod registry;
pub mod set_aside;
pub mod setup;
pub mod setup_commands;
pub mod shell;
pub mod sign_ins;
pub mod size;
pub mod size_commands;
pub mod ssh;
pub mod ssh_config;
pub mod views;

#[cfg(test)]
pub(crate) mod tests;

/// CPV-FR-ERRS: a typed failure. The message is a sentence for the author that
/// says what to do. It holds no secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComputeError {
    pub code: &'static str,
    pub message: String,
}

pub const ERR_PROVISIONING_FAILED: &str = "provisioning_failed";
pub const ERR_CAPACITY: &str = "capacity_unavailable";
pub const ERR_TOKEN_REJECTED: &str = "token_rejected";
/// The sign-in of the vendor ended (CPV-FR-KCEX).
pub const ERR_LOGIN: &str = "login_required";
/// The role of the sign-in lacks a right (AWP-FR-RKQY).
pub const ERR_PERMISSION: &str = "permission_missing";
pub const ERR_SSH_UNREACHABLE: &str = "ssh_unreachable";
pub const ERR_SSH_AUTH: &str = "ssh_auth_failed";
/// CPV-FR-HVXK: each key was refused, and a key file needs a passphrase.
pub const ERR_SSH_KEY_LOCKED: &str = "ssh_key_locked";
/// REX-FR-YCNV: what `sudo` on a host of the author answers.
pub const ERR_SUDO_PASSWORD: &str = "sudo_password_refused";
pub const ERR_SUDO_PERMISSION: &str = "sudo_not_permitted";
/// CPV-FR-SBLD: the author must approve the connection in the browser.
pub const ERR_SSH_APPROVAL: &str = "ssh_needs_approval";
/// The agent can answer at the next try, for example after the laptop wakes up.
pub const ERR_SSH_AGENT: &str = "ssh_agent_unavailable";
pub const ERR_HOST_KEY_MISMATCH: &str = "host_key_mismatch";
pub const ERR_HOST_KEY_UNCONFIRMED: &str = "host_key_unconfirmed";
pub const ERR_NOT_READY: &str = "machine_not_ready";
pub const ERR_SETUP: &str = "machine_setup_failed";
pub const ERR_MACHINE_DESTROYED: &str = "machine_destroyed";
pub const ERR_IMAGE_MISSING: &str = "image_missing";
pub const ERR_IMAGE_ARCH: &str = "image_architecture";
pub const ERR_IMAGE_PREPARE: &str = "image_prepare_failed";
pub const ERR_TOOL_MISSING: &str = "tool_missing";
/// REX-FR-PVYF, REX-FR-CJSE: only the author goes on without the edits.
pub const ERR_EDITS_LEFT: &str = "edits_not_returned";
pub const ERR_TIMEOUT: &str = "remote_timeout";
pub const ERR_SPEND: &str = "spend_not_confirmed";
pub const ERR_MACHINE_LIMIT: &str = "machine_limit";
pub const ERR_PROVIDER_IN_USE: &str = "provider_in_use";
pub const ERR_PROVIDER_MISSING: &str = "provider_missing";
pub const ERR_PROVIDER_INVALID: &str = "provider_invalid";
pub const ERR_VAULT: &str = "keychain_unavailable";
pub const ERR_STORE: &str = "compute_store_failed";
pub const ERR_CANCELLED: &str = "cancelled";
pub const ERR_REMOTE_COMMAND: &str = "remote_command_failed";
pub const ERR_CODEX_LOGIN: &str = "codex_login_folder";
pub const ERR_DEVCONTAINER: &str = "devcontainer_unsupported";
pub const ERR_POOL_INVALID: &str = "executor_pool_invalid";

impl ComputeError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }

    /// REX-FR-REST: whether a new try can succeed with no action of the author.
    pub fn is_transient(&self) -> bool {
        matches!(
            self.code,
            ERR_PROVISIONING_FAILED | ERR_CAPACITY | ERR_SSH_UNREACHABLE | ERR_NOT_READY
        )
    }

    /// The form a command answers: the code, then the sentence.
    pub fn wire(&self) -> String {
        format!("{}: {}", self.code, self.message)
    }
}

impl std::fmt::Display for ComputeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.wire())
    }
}

impl std::error::Error for ComputeError {}

/// The default limits of a provider (CPV-FR-DFLT).
pub const DEFAULT_IDLE_MINUTES: u32 = 30;
pub const DEFAULT_LIFETIME_MINUTES: u32 = 8 * 60;
pub const MAX_LIFETIME_MINUTES: u32 = 24 * 60;
pub const DEFAULT_MAX_MACHINES: u32 = 2;
