//! SSH key pairs and fingerprints (CPV-FR-EKEY, CPV-FR-BOOT, CPV-FR-HKEY).

use russh::keys::ssh_key::private::{Ed25519Keypair, KeypairData};
use russh::keys::ssh_key::LineEnding;
use russh::keys::{HashAlg, PrivateKey, PublicKey};

use super::{ComputeError, ERR_PROVIDER_INVALID};
use crate::agentic::SecretString;

/// No key file is larger.
const MOST_KEY_BYTES: u64 = 64 * 1024;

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

/// The key that a host showed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostKey {
    /// As a line of a known hosts file names it, such as `ssh-ed25519`.
    pub algorithm: String,
    pub fingerprint: String,
}

pub fn host_key(key: &PublicKey) -> HostKey {
    HostKey { algorithm: key.algorithm().to_string(), fingerprint: fingerprint(key) }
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

/// A private key of a file, for a sign-in that tries more than one.
pub enum FileKey {
    Ready(Box<PrivateKey>),
    /// It needs a passphrase, or another one.
    Locked,
    /// No file, or no key.
    Absent,
}

/// CPV-FR-WQZD: the key of a file, with the passphrase where it needs one.
pub fn try_file(path: &str, passphrase: Option<&str>) -> FileKey {
    let Ok(text) = read_file(path) else { return FileKey::Absent };
    match russh::keys::decode_secret_key(text.expose(), None) {
        Ok(key) => FileKey::Ready(Box::new(key)),
        Err(russh::keys::Error::KeyIsEncrypted) => {
            match russh::keys::decode_secret_key(text.expose(), Some(passphrase.unwrap_or(""))) {
                Ok(key) => FileKey::Ready(Box::new(key)),
                Err(_) => FileKey::Locked,
            }
        }
        Err(_) => FileKey::Absent,
    }
}

/// RNC-FR-SSHA: the key in a file that the author named. `~` is the home folder.
pub fn read_file(path: &str) -> Result<SecretString, ComputeError> {
    let failed =
        || ComputeError::new(ERR_PROVIDER_INVALID, format!("The key file {path} cannot be read."));
    let text = crate::fs::read_user_text(path, MOST_KEY_BYTES).ok_or_else(failed)?;
    Ok(SecretString::new(text))
}

/// The masked hint of a private key: the end of its public fingerprint, which
/// holds no part of the secret.
pub fn key_hint(key: &PrivateKey) -> String {
    let fingerprint = fingerprint(key.public_key());
    format!("…{}", &fingerprint[fingerprint.len().saturating_sub(6)..])
}
