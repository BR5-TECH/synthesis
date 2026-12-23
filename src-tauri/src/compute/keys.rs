//! SSH key pairs and fingerprints (CPV-FR-EKEY, CPV-FR-BOOT, CPV-FR-HKEY).

use russh::keys::ssh_key::private::{Ed25519Keypair, KeypairData};
use russh::keys::ssh_key::LineEnding;
use russh::keys::{HashAlg, PrivateKey, PublicKey};

use super::{ComputeError, ERR_PROVIDER_INVALID};
use crate::agentic::SecretString;

/// A new ed25519 key pair in the OpenSSH text forms.
pub struct KeyPair {
    pub private: SecretString,
    pub public: String,
}

pub fn generate(comment: &str) -> Result<KeyPair, ComputeError> {
    let fail = |_| ComputeError::new(ERR_PROVIDER_INVALID, "No key pair could be made.");
    let mut seed = zeroize::Zeroizing::new([0u8; 32]);
    getrandom::fill(seed.as_mut())
        .map_err(|_| ComputeError::new(ERR_PROVIDER_INVALID, "No random bytes."))?;
    let pair = Ed25519Keypair::from_seed(&seed);
    let key = PrivateKey::new(KeypairData::Ed25519(pair), comment).map_err(fail)?;
    let private = key.to_openssh(LineEnding::LF).map_err(fail)?;
    let public = key.public_key().to_openssh().map_err(fail)?;
    Ok(KeyPair { private: SecretString::new(private.to_string()), public })
}

/// The `SHA256:...` form that `ssh-keygen -l` prints.
pub fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

/// The fingerprint of a public key line, such as `ssh-ed25519 AAAA... host`.
pub fn fingerprint_of_line(line: &str) -> Result<String, ComputeError> {
    PublicKey::from_openssh(line.trim()).map(|key| fingerprint(&key)).map_err(|_| {
        ComputeError::new(ERR_PROVIDER_INVALID, "The public key of the host is not readable.")
    })
}

/// Read a private key in OpenSSH or PEM form. The error names no key text.
pub fn decode(private: &str, passphrase: Option<&str>) -> Result<PrivateKey, ComputeError> {
    russh::keys::decode_secret_key(private, passphrase).map_err(|_| {
        ComputeError::new(
            ERR_PROVIDER_INVALID,
            "The private key cannot be read. Check the key and its passphrase.",
        )
    })
}

/// The masked hint of a private key: the end of its public fingerprint, which
/// holds no part of the secret.
pub fn key_hint(key: &PrivateKey) -> String {
    let fingerprint = fingerprint(key.public_key());
    format!("…{}", &fingerprint[fingerprint.len().saturating_sub(6)..])
}
