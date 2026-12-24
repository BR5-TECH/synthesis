//! The launch credential of `../core/AIC-agentic-integrations.md` AIC-FR-30, in
//! the form a container gets it: the variables it forwards by name, and the
//! mount it carries (EAC-FR-05, EAC-FR-15, EAC-FR-16, EAC-FR-QHIU).
//!
//! One composition for a turn and for an interactive terminal (EAC-FR-DQZP), so
//! the two cannot come to disagree about what a credential gives a container.

use std::collections::{BTreeMap, BTreeSet};

use super::cli_agents::CliAgent;
use super::descriptor::{self, BindMount};
use crate::agentic::{self, AgentLaunchCredential, LaunchMaterial, SecretString};

/// What one credential gives one container.
#[derive(Default)]
pub struct CredentialParts {
    /// EAC-FR-15: forwarded by name; a value never reaches an argument vector.
    pub env_names: Vec<String>,
    pub env: BTreeMap<String, SecretString>,
    /// AIC-FR-ISOC / EAC-FR-QHIU: the variables whose values a record may not
    /// carry.
    pub masked_env: BTreeSet<String>,
    pub mounts: Vec<BindMount>,
    /// Container paths this application chose, never a secret.
    pub env_literals: Vec<(String, String)>,
    /// EAC-FR-29: a credential's location, which a record may not carry either:
    /// the host spelling and the container spelling of a credential mount.
    pub masked_paths: Vec<String>,
}

/// EAC-FR-15 / EAC-FR-16 / EAC-FR-QHIU: `credential` in the form a container of
/// `cli` gets it. The only refusal is a login directory that cannot be a mount
/// source.
pub fn credential_parts(
    cli: &dyn CliAgent,
    credential: AgentLaunchCredential,
) -> Result<CredentialParts, String> {
    let mut parts = CredentialParts::default();
    match credential.material {
        LaunchMaterial::Environment(variables) => {
            // EAC-FR-15: the *name* goes in the argv, the value goes in the
            // client process's environment, and the runtime forwards it.
            for variable in variables {
                if variable.masked {
                    parts.masked_env.insert(variable.name.clone());
                }
                parts.env_names.push(variable.name.clone());
                parts.env.insert(variable.name, variable.value);
            }
        }
        LaunchMaterial::Mount { source, target } => {
            let source = descriptor::mount_source(&source)
                .ok_or_else(|| agentic::ERR_LOGIN_FOLDER_MISSING.to_string())?;
            let target = target.to_string_lossy().into_owned();
            // EAC-FR-16 / CDX-FR-23: read/write, because a CLI with a login
            // directory writes its session files beneath it. Nothing here
            // reads, copies, or logs a byte of it. Both spellings are masked:
            // the CLI names its own directory by the container path, and a
            // Docker diagnostic names it by the host path.
            parts.masked_paths.push(source.clone());
            parts.masked_paths.push(target.clone());
            parts.mounts.push(BindMount { source, target: target.clone(), read_only: false });
            if let Some(env) = cli.credential_mount_env() {
                parts.env_literals.push((env.to_string(), target));
            }
        }
    }
    Ok(parts)
}
