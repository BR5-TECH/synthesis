//! The bearer secrets of the protocol backends in the application secret
//! vault (PAB-FR-NYOG, PAB-FR-INUJ, PAB-FR-LPSA).

use std::collections::HashMap;
use std::sync::Arc;

use crate::ai_shared::{SecretStore, SecretUnavailable};
use crate::secret_vault::{Mutation, SecretPath, Vault, VaultError};

/// PAB-FR-NYOG: the vault object that holds every backend's secrets.
pub const VAULT_NAMESPACE: &[&str] = &["agentic", "protocols"];
/// PAB-FR-NYOG: the leaf of a backend's bearer secret.
pub const BEARER_LEAF: &str = "bearer";

/// PAB-FR-NYOG: `["agentic", "protocols", <id>]`, the object of one backend.
pub fn backend_path(id: &str) -> SecretPath {
    let mut path: SecretPath = VAULT_NAMESPACE.iter().map(|s| (*s).to_string()).collect();
    path.push(id.to_string());
    path
}

/// PAB-FR-NYOG: `["agentic", "protocols", <id>, "bearer"]`.
pub fn bearer_path(id: &str) -> SecretPath {
    let mut path = backend_path(id);
    path.push(BEARER_LEAF.to_string());
    path
}

/// The vault, presented as the `SecretStore` of this module. `set` and `get`
/// address the bearer leaf; `delete` removes the backend's whole object, so a
/// removed backend leaves no secret behind (PAB-FR-LPSA).
pub struct ProtocolVaultSecrets {
    vault: Arc<Vault>,
}

impl ProtocolVaultSecrets {
    pub fn new(vault: Arc<Vault>) -> Self {
        Self { vault }
    }
}

/// ASV-FR-31: every vault failure is the one error read as
/// `keychain_unavailable`. It names an outcome, never a path or a secret.
fn unavailable(error: VaultError) -> SecretUnavailable {
    SecretUnavailable(error.code().to_string())
}

impl SecretStore for ProtocolVaultSecrets {
    fn set(&self, id: &str, secret: &str) -> Result<(), SecretUnavailable> {
        self.vault
            .apply_secret_mutations(&[Mutation::Set {
                path: bearer_path(id),
                secret: secret.to_string(),
            }])
            .map_err(unavailable)
    }

    fn get(&self, id: &str) -> Result<Option<String>, SecretUnavailable> {
        self.vault.read_secret(&bearer_path(id)).map_err(unavailable)
    }

    fn delete(&self, id: &str) -> Result<(), SecretUnavailable> {
        self.vault
            .apply_secret_mutations(&[Mutation::Remove { path: backend_path(id) }])
            .map_err(unavailable)
    }

    fn presence(&self, ids: &[&str]) -> Result<HashMap<String, bool>, SecretUnavailable> {
        let paths: Vec<SecretPath> = ids.iter().map(|id| bearer_path(id)).collect();
        let answers = self.vault.secret_presence(&paths).map_err(unavailable)?;
        Ok(ids
            .iter()
            .zip(paths.iter())
            .map(|(id, path)| ((*id).to_string(), answers.get(path).copied().unwrap_or(false)))
            .collect())
    }
}

/// The production store: the process-wide vault.
pub fn vault_secrets() -> Arc<dyn SecretStore> {
    Arc::new(ProtocolVaultSecrets::new(crate::secret_vault::global()))
}

/// A store that holds nothing and accepts nothing. The default of a caller
/// that has no vault, such as a test of another module.
pub struct NoSecrets;

impl SecretStore for NoSecrets {
    fn set(&self, _id: &str, _secret: &str) -> Result<(), SecretUnavailable> {
        Err(SecretUnavailable("no_store".into()))
    }

    fn get(&self, _id: &str) -> Result<Option<String>, SecretUnavailable> {
        Ok(None)
    }

    fn delete(&self, _id: &str) -> Result<(), SecretUnavailable> {
        Ok(())
    }
}
