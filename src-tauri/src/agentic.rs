//! Agentic integrations — `specifications/core/AIC-agentic-integrations.md`.
//!
//! The backend home for the agent CLIs Synthesis may drive (Claude Code,
//! Codex, OpenCode). This module locates each CLI, verifies it by asking what
//! it is, learns which models it offers, records the model and reasoning
//! effort the author chose, and resolves which integration applies to the
//! open project and to each graduation stage. A stage can also name a protocol
//! agent backend of `crate::agent_protocols` (AIC-FR-HOCA).
//!
//! Three properties shape the module:
//!
//! - **Verification is what commits a configuration** (AIC-FR-06). A failed
//!   verification persists *nothing*, so an integration that was working is
//!   never degraded by an attempt against a different path or token.
//! - **Every secret here lives in the vault** (AIC-FR-20): Claude Code's
//!   tokens and Codex's optional access token. Each is written by a successful
//!   verification and never crosses the IPC boundary except as `masked_hint`.
//!   OpenCode carries no credential, and Codex in its `login_folder` mode
//!   authenticates through a login directory this module neither opens nor
//!   reads. A CLI token is written *after* the path verification succeeds
//!   (AIC-FR-28).
//! - **This module never runs an agent.** The only child process it spawns is a
//!   version probe, under a bounded timeout, with no argument derived from the
//!   open project (AIC-FR-04). `resolve_agentic_invocation` hands out the facts
//!   an invocation needs and is deliberately not a `#[tauri::command]`, so no
//!   frontend call can reach it (AIC-FR-19).
//!
//! The filesystem and the child process are behind traits (`FileProbe`,
//! `CliRunner`), so every rule below is unit-testable without a CLI installed.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::ai_shared::{
    mask_hint, normalize_base_url, redacted, BaseUrlError, EffortOption, KeyPresence, ModelOption,
    ModelReasoning, ModelsOrigin, SecretStore,
};
use crate::global_settings::{now_iso8601, GlobalSettingsStore};
use crate::log_fields;
use crate::logging::{self, Domain, LogBuffer, LogSink};
use crate::project::ProjectState;

// ---------------------------------------------------------------------------
// Typed errors
// ---------------------------------------------------------------------------
//
// The codebase's error channel is `Result<_, String>`, so a "typed" error is a
// stable string the frontend matches on. Constants rather than inline literals
// because both sides depend on the exact spelling: `src/types.ts` mirrors this
// list, and a silent divergence would leave the UI unable to tell a wrong path
// from a permissions problem.

/// Verify was asked to check an empty path (AIC-FR-05).
pub const ERR_PATH_EMPTY: &str = "path_empty";
/// Nothing exists at the path (AIC-FR-05).
pub const ERR_NOT_FOUND: &str = "not_found";
/// Something exists but cannot be executed — a permissions problem, distinct
/// from a wrong path (AIC-FR-05).
pub const ERR_NOT_EXECUTABLE: &str = "not_executable";
/// It ran, but what answered is not the vendor being verified (AIC-FR-05).
pub const ERR_NOT_THE_EXPECTED_CLI: &str = "not_the_expected_cli";
/// It could not be run at all.
pub const ERR_EXECUTION_FAILED: &str = "execution_failed";
/// A CLI ran past the bounded timeout (AIC-FR-04).
pub const ERR_TIMED_OUT: &str = "timed_out";
/// A gateway verification was asked to check an empty base URL (AIC-FR-UFNB).
pub const ERR_BASE_URL_EMPTY: &str = "base_url_empty";
/// The gateway base URL is not a well-formed absolute URL (AIC-FR-UFNB).
pub const ERR_BASE_URL_INVALID: &str = "base_url_invalid";
/// A payload field that belongs to another auth mode (AIC-FR-UFNB).
pub const ERR_WRONG_CONFIG_KIND: &str = "wrong_config_kind";
/// Detection was asked for a vendor that has no binary to find (AIC-FR-03).
pub const ERR_NOT_A_CLI_INTEGRATION: &str = "not_a_cli_integration";
/// A payload that keeps a stored token where none is stored: Claude Code's
/// (AIC-FR-26), or Codex's access token (AIC-FR-ISWS).
pub const ERR_TOKEN_MISSING: &str = "token_missing";
/// A supplied OAuth token, gateway token, or Codex access token that is not
/// shaped like one (AIC-FR-27, AIC-FR-IOWS, AIC-FR-BXFL).
pub const ERR_TOKEN_MALFORMED: &str = "token_malformed";
/// The OS credential store would not answer (AIC-FR-24).
pub const ERR_KEYCHAIN_UNAVAILABLE: &str = "keychain_unavailable";
/// A model id absent from the record's current list (AIC-FR-10).
pub const ERR_UNKNOWN_MODEL: &str = "unknown_model";
/// An effort id that AIC-FR-SFMS does not offer for the selection (AIC-FR-10).
pub const ERR_UNKNOWN_EFFORT: &str = "unknown_effort";
/// AIC-FR-10: a turn kind outside the closed set. Never stored.
pub const ERR_UNKNOWN_TURN_KIND: &str = "unknown_turn_kind";
/// Activation, or an override, naming an integration that is not verified
/// (AIC-FR-12 / AIC-FR-17).
pub const ERR_NOT_VERIFIED: &str = "not_verified";
/// AIC-FR-STRK: a stage other than `work` or `review`. Never stored.
pub const ERR_UNKNOWN_STAGE: &str = "unknown_stage";
/// No vendor carries the requested id.
pub const ERR_UNKNOWN_VENDOR: &str = "unknown_vendor";
/// An override can only be set while a project is open.
pub const ERR_NO_PROJECT: &str = "no project is open";
/// `resolve_agentic_invocation` was asked for an integration when none is
/// configured at all (AIC-FR-19).
pub const ERR_NONE_CONFIGURED: &str = "none_configured";
/// `resolve_agentic_invocation` was asked when integrations exist but none is
/// chosen (AIC-FR-19).
pub const ERR_NONE_SELECTED: &str = "none_selected";

/// AIC-FR-STRK: a stage override that names a protocol backend the registry
/// does not hold. Never stored.
pub const ERR_UNKNOWN_BACKEND: &str = "unknown_backend";
/// AIC-FR-STRK: a stage override that names a backend which does not serve
/// that stage. Never stored.
pub const ERR_STAGE_NOT_SERVED: &str = "stage_not_served";
/// AIC-FR-ZTTQ: the protocol backend of a stage override does not serve the
/// stage now.
pub const ERR_STAGE_BACKEND_UNAVAILABLE: &str = "stage_backend_unavailable";
/// AIC-FR-HOCA: the prefix of a stage override that names a protocol backend.
pub const PROTOCOL_OVERRIDE_PREFIX: &str = "protocol:";

/// A variable name that the Docker client process or the executor owns (AIC-FR-XTEZ).
pub const ERR_ENV_VAR_RESERVED: &str = "env_var_reserved";
/// An `env_vars` entry is not `NAME=value` (AIC-FR-XTEZ).
pub const ERR_ENV_VAR_INVALID: &str = "env_var_invalid";
/// The token variable name is not usable (AIC-FR-CVPW).
pub const ERR_TOKEN_VAR_INVALID: &str = "token_var_invalid";

/// AIC-FR-04: how long a version probe may take before the child is killed.
/// Generous enough for a cold start of a Node-based CLI, short enough that a
/// hung binary cannot wedge the settings surface.
pub const VERIFY_TIMEOUT: Duration = Duration::from_secs(10);

/// AIC-FR-32: the service name of the **earlier** one-entry-per-vendor keyring
/// layout.
///
/// Nothing writes to it any more — every agent credential lives in the
/// application secret vault (`ASV-application-secret-vault.md` ASV-FR-01) — but
/// it is what a migration candidate names, so a machine that stored credentials
/// under the old layout has them adopted into the one entry on the next launch.
pub const LEGACY_KEYCHAIN_SERVICE: &str = "com.synthesis.agentic-integration";

/// AIC-FR-20: the vault namespace this module owns
/// (`ASV-application-secret-vault.md` ASV-FR-03). An agent credential — an
/// OAuth token, a gateway token, or a Codex access token — is addressed at
/// `["agentic", "vendors", <vendor_id>]` and nowhere else. Codex's own login
/// directory is outside the vault entirely (ASV-FR-32).
pub const VAULT_NAMESPACE: &[&str] = &["agentic", "vendors"];

/// AIC-FR-KAVY: the variable that carries the Codex access token into one
/// container (`../infra/CDX-codex-cli-protocol.md` CDX-FR-EUBZ).
pub const CODEX_ACCESS_TOKEN_ENV: &str = "CODEX_ACCESS_TOKEN";

/// AIC-FR-BXFL: the longest Codex access token accepted, in bytes.
pub const CODEX_ACCESS_TOKEN_MAX_BYTES: usize = 16384;

/// AIC-FR-BXFL: is this already-trimmed value shaped like a Codex access token?
///
/// Structural only: non-empty, at most 16384 bytes, and no whitespace or
/// control character. No service is asked whether the token is genuine.
pub fn is_valid_codex_access_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= CODEX_ACCESS_TOKEN_MAX_BYTES
        && !token.chars().any(|c| is_token_space(c) || c.is_control())
}

/// AIC-FR-BXFL: the whitespace a Codex access token is trimmed of and may not
/// hold. It is the set the settings UI uses (ECMAScript whitespace), so that
/// both sides judge one token the same way: Unicode whitespace and U+FEFF, but
/// not U+0085, which is a control character and so is refused, never trimmed.
pub fn is_token_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// AIC-FR-BXFL: a supplied Codex access token, trimmed.
pub fn trim_codex_access_token(raw: &str) -> &str {
    raw.trim_matches(is_token_space)
}

/// The one prefix an OAuth token may carry (AIC-FR-27).
const OAUTH_TOKEN_PREFIX: &str = "sk-ant-oat01-";

/// AIC-FR-27: `^sk-ant-oat01-[A-Za-z0-9_-]+$`, and nothing else.
///
/// Spelled out rather than compiled as a regex because the pattern is anchored
/// at both ends and has one repetition group, which `strip_prefix` plus a
/// character predicate expresses exactly — and because a hand-rolled check
/// cannot be mis-anchored by a later edit the way a regex literal can.
///
/// The check is **structural and complete**: it decides whether a value is
/// shaped like a token and nothing more. Ownership, expiry, authenticity, and
/// reachability are deliberately not tested — no service is contacted and no CLI
/// is run — so a well-formed token that has been revoked passes here and fails
/// wherever it is eventually presented.
pub fn is_valid_oauth_token(token: &str) -> bool {
    match token.strip_prefix(OAUTH_TOKEN_PREFIX) {
        // `[A-Za-z0-9_-]+` — one or more, so a bare prefix does not pass.
        Some(rest) => {
            !rest.is_empty()
                && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        }
        None => false,
    }
}

mod catalog;
mod codex_models;
mod commands;
mod efforts;
mod gateway;
mod launch;
mod logs;
mod operations;
mod records;
mod registry;
mod resolution;
mod runner;
mod stages;
mod verify_cli_auth;

pub use catalog::*;
pub use codex_models::*;
pub use commands::*;
pub use efforts::*;
pub use gateway::*;
pub use launch::*;
use logs::*;
pub use operations::*;
pub use records::*;
pub use registry::*;
pub use resolution::*;
pub use runner::*;
pub use stages::*;
use verify_cli_auth::*;

// ---------------------------------------------------------------------------
// Managed state
// ---------------------------------------------------------------------------

/// The module's collaborators, as Tauri-managed state. The registry itself is
/// not here — it lives in the user-global store (GSS-FR-14), which
/// `GlobalSettingsStore` owns.
pub struct AgenticIntegrations {
    probe: Box<dyn FileProbe>,
    runner: Box<dyn CliRunner>,
    secrets: Box<dyn SecretStore>,
    /// The bearer secrets of the protocol backends, read for presence only:
    /// a stage that names a backend serves only while the backend does
    /// (AIC-FR-TYCZ, PAB-FR-ZOVN).
    protocol_secrets: std::sync::Arc<dyn SecretStore>,
    /// Where this machine's user home is, which is what a vendor that
    /// authenticates through its own login directory is resolved against
    /// (AIC-FR-30). Held here rather than read at the call site so the location
    /// stays this module's to own — and so a test can point it at a scratch
    /// directory without touching the real one.
    home: Option<PathBuf>,
    /// Serialises read-modify-write cycles over the registry. Each mutating
    /// command reads the registry, edits it, and writes it back; without this
    /// two concurrent `invoke`s could interleave and one would silently discard
    /// the other's record.
    write_lock: Mutex<()>,
}

impl Default for AgenticIntegrations {
    fn default() -> Self {
        Self::new(
            Box::new(RealFileProbe),
            Box::new(RealCliRunner),
            Box::new(crate::secret_vault::VaultSecrets::new(
                crate::secret_vault::global(),
                VAULT_NAMESPACE,
            )),
        )
        .with_protocol_secrets(crate::agent_protocols::vault_secrets())
    }
}

impl AgenticIntegrations {
    pub fn new(
        probe: Box<dyn FileProbe>,
        runner: Box<dyn CliRunner>,
        secrets: Box<dyn SecretStore>,
    ) -> Self {
        Self {
            probe,
            runner,
            secrets,
            protocol_secrets: std::sync::Arc::new(crate::agent_protocols::NoSecrets),
            home: dirs::home_dir(),
            write_lock: Mutex::new(()),
        }
    }

    /// The same collaborators with another store for the bearer secrets of the
    /// protocol backends (AIC-FR-TYCZ).
    pub fn with_protocol_secrets(mut self, secrets: std::sync::Arc<dyn SecretStore>) -> Self {
        self.protocol_secrets = secrets;
        self
    }

    /// The same collaborators with the user home pointed somewhere else, so a
    /// test can exercise Codex's login-directory resolution (AIC-FR-30) against
    /// a scratch directory rather than against the machine's real one.
    pub fn with_home(mut self, home: impl Into<PathBuf>) -> Self {
        self.home = Some(home.into());
        self
    }
}

#[cfg(test)]
mod tests;
