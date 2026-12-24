//! The secrets of a laptop for its environments, in its secret vault
//! (RNC-FR-LKEY, RNV-FR-LCKD).

use crate::environment::tls::Identity;
use crate::secret_vault::{global, path, Mutation, SecretPath};

const NAMESPACE: &str = "environments";

fn identity_path() -> SecretPath {
    path(&[NAMESPACE, "laptop", "identity"])
}

fn vault_key_path(environment: &str) -> SecretPath {
    path(&[NAMESPACE, "vaultKeys", environment])
}

/// The key pair of this laptop, made at its first use.
pub fn identity() -> Result<Identity, String> {
    let unavailable = |_| "The system keychain is not available.".to_string();
    if let Some(text) = global().read_secret(&identity_path()).map_err(unavailable)? {
        return Identity::from_text(&text);
    }
    let made = Identity::generate()?;
    let set = Mutation::Set { path: identity_path(), secret: made.to_text() };
    global().apply_secret_mutations(&[set]).map_err(unavailable)?;
    Ok(made)
}

/// The key of the secrets of an environment.
pub fn vault_key(environment: &str) -> Option<String> {
    global().read_secret(&vault_key_path(environment)).ok().flatten()
}

/// Whether the key is kept now. A key that is there already is not written
/// again, because each write asks the keychain.
pub fn keep_vault_key(environment: &str, key: &str) -> bool {
    if vault_key(environment).as_deref() == Some(key) {
        return true;
    }
    let set = Mutation::Set { path: vault_key_path(environment), secret: key.to_string() };
    global().apply_secret_mutations(&[set]).is_ok()
}

pub fn forget_vault_key(environment: &str) {
    if vault_key(environment).is_some() {
        let remove = Mutation::Remove { path: vault_key_path(environment) };
        let _ = global().apply_secret_mutations(&[remove]);
    }
}
