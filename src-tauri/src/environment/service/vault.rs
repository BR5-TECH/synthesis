//! The secrets of an environment (RNV-FR-VLTF … RNV-FR-LOST).
//!
//! One file holds the whole object of the vault, encrypted. In the mode `locked`
//! the key is in memory and on the laptops of the author. In the mode `kept` it
//! is also in a file beside the secrets.

use std::sync::{Arc, Mutex, MutexGuard};

use base64::Engine as _;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use serde::{Deserialize, Serialize};

use super::home::Home;
use crate::secret_vault::VaultBackend;

const SECRETS: &str = "secrets";
const KEY: &str = "secrets.key";
/// Binds the bytes to their use.
const PURPOSE: &[u8] = b"synthesis environment secrets 1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Locked,
    Kept,
}

type Key = [u8; 32];

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("a random source");
    bytes
}

fn text_of(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn bytes_of(text: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(text.trim()).ok()
}

fn key_of(text: &str) -> Option<Key> {
    bytes_of(text)?.try_into().ok()
}

fn cipher(key: &Key) -> LessSafeKey {
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).expect("a key of 32 bytes"))
}

fn encrypt(key: &Key, text: &str) -> String {
    let nonce: [u8; NONCE_LEN] = random();
    let mut bytes = text.as_bytes().to_vec();
    cipher(key)
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(PURPOSE),
            &mut bytes,
        )
        .expect("a text that fits in memory");
    text_of(&[&nonce[..], &bytes[..]].concat())
}

fn decrypt(key: &Key, stored: &str) -> Option<String> {
    let bytes = bytes_of(stored)?;
    let (nonce, sealed) = bytes.split_at_checked(NONCE_LEN)?;
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let mut sealed = sealed.to_vec();
    let text = cipher(key).open_in_place(nonce, Aad::from(PURPOSE), &mut sealed).ok()?;
    String::from_utf8(text.to_vec()).ok()
}

struct State {
    /// `None` while the service is locked.
    key: Option<Key>,
}

/// The encrypted file, and its key where the service has it.
#[derive(Clone)]
pub struct Secrets {
    home: Home,
    state: Arc<Mutex<State>>,
}

impl Secrets {
    pub fn open(home: Home) -> Self {
        let kept = home.read(KEY).as_deref().and_then(key_of);
        // With no secrets there is nothing to lock.
        let key = kept.or_else(|| (!home.exists(SECRETS)).then(random));
        Self { home, state: Arc::new(Mutex::new(State { key })) }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn is_locked(&self) -> bool {
        self.state().key.is_none()
    }

    pub fn mode(&self) -> Mode {
        if self.home.exists(KEY) {
            Mode::Kept
        } else {
            Mode::Locked
        }
    }

    /// RNV-FR-LCKD: the key, for the keychain of a laptop.
    pub fn key_text(&self) -> Option<String> {
        self.state().key.as_ref().map(|key| text_of(key))
    }

    /// RNV-FR-LCKD: whether the key opens the secrets. An unlocked service stays
    /// as it is.
    pub fn unlock(&self, key: &str) -> bool {
        let mut state = self.state();
        if state.key.is_some() {
            return false;
        }
        let Some(key) = key_of(key) else { return false };
        let opens = self.home.read(SECRETS).is_some_and(|stored| decrypt(&key, &stored).is_some());
        if opens {
            state.key = Some(key);
        }
        opens
    }

    /// RNV-FR-MODE.
    pub fn set_mode(&self, mode: Mode) -> Result<(), String> {
        let mut state = self.state();
        let key = state.key.ok_or_else(locked)?;
        match mode {
            Mode::Kept => self.home.write(KEY, &text_of(&key)),
            Mode::Locked if !self.home.exists(KEY) => Ok(()),
            Mode::Locked => {
                // The old key was in a file, so it opens nothing from here on.
                let new: Key = random();
                if let Some(stored) = self.home.read(SECRETS) {
                    let text = decrypt(&key, &stored).ok_or("The secrets cannot be read.")?;
                    self.home.write(SECRETS, &encrypt(&new, &text))?;
                }
                state.key = Some(new);
                self.home.remove(KEY)
            }
        }
    }

    /// RNV-FR-LOST.
    pub fn reset(&self) -> Result<(), String> {
        let mut state = self.state();
        self.home.remove(SECRETS)?;
        self.home.remove(KEY)?;
        state.key = Some(random());
        Ok(())
    }
}

fn locked() -> String {
    "the secrets of the environment are locked".to_string()
}

impl VaultBackend for Secrets {
    fn read(&self) -> Result<Option<String>, String> {
        let state = self.state();
        let key = state.key.as_ref().ok_or_else(locked)?;
        match self.home.read(SECRETS) {
            None if self.home.exists(SECRETS) => Err("the secrets cannot be read".to_string()),
            None => Ok(None),
            Some(stored) => decrypt(key, &stored)
                .map(Some)
                .ok_or_else(|| "the secrets cannot be decrypted".to_string()),
        }
    }

    fn write(&self, value: &str) -> Result<(), String> {
        let state = self.state();
        let key = state.key.as_ref().ok_or_else(locked)?;
        self.home.write(SECRETS, &encrypt(key, value))
    }

    fn delete(&self) -> Result<(), String> {
        self.home.remove(SECRETS)
    }

    /// No earlier build stored a secret here.
    fn read_legacy(&self, _service: &str, _account: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn delete_legacy(&self, _service: &str, _account: &str) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn everything_on_disk(home: &Home) -> String {
        [SECRETS, KEY].iter().filter_map(|name| home.read(name)).collect()
    }

    // RNV-FR-VLTF, RNV-FR-LCKD, ASV-FR-HOSV: a restart locks the secrets, the key
    // of a laptop opens them, and no secret stands on the disk.
    #[test]
    fn a_restart_locks_the_secrets_until_a_laptop_brings_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::open(dir.path()).unwrap();
        let first = Secrets::open(home.clone());
        assert!(!first.is_locked() && first.read().unwrap().is_none());
        first.write("token-1234").unwrap();
        let key = first.key_text().unwrap();
        assert!(!everything_on_disk(&home).contains("token-1234"));
        assert!(!everything_on_disk(&home).contains(&key));

        let second = Secrets::open(home.clone());
        assert!(second.is_locked() && second.key_text().is_none());
        assert!(second.read().is_err() && second.write("x").is_err());
        for wrong in ["", "not a key", &text_of(&random::<32>())] {
            assert!(!second.unlock(wrong), "{wrong}");
        }
        assert!(second.unlock(&key));
        assert_eq!(second.read().unwrap().as_deref(), Some("token-1234"));
    }

    // RNV-FR-KEPT, RNV-FR-MODE, RNV-FR-LOST.
    #[test]
    fn the_author_chooses_where_the_key_is() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::open(dir.path()).unwrap();
        let secrets = Secrets::open(home.clone());
        secrets.write("token-1234").unwrap();
        let first = secrets.key_text().unwrap();

        secrets.set_mode(Mode::Kept).unwrap();
        assert!(!Secrets::open(home.clone()).is_locked());
        assert_eq!(Secrets::open(home.clone()).mode(), Mode::Kept);

        secrets.set_mode(Mode::Locked).unwrap();
        assert_ne!(secrets.key_text().unwrap(), first, "the key of the file opens nothing");
        let again = Secrets::open(home.clone());
        assert!(again.is_locked() && !again.unlock(&first));
        assert!(again.set_mode(Mode::Kept).is_err());
        assert!(again.unlock(&secrets.key_text().unwrap()));

        let lost = Secrets::open(home);
        lost.reset().unwrap();
        assert!(!lost.is_locked() && lost.read().unwrap().is_none());
    }
}
