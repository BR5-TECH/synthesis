//! A project, a machine store, the settings of this computer, and a vault in
//! memory, for the tests of remote agents and remote delegation.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::ai_shared::{SecretStore, SecretUnavailable};
use crate::fs::RootFs;
use crate::global_settings::GlobalSettingsStore;
use crate::remote_agents::operations::Context;

#[derive(Default)]
pub(crate) struct Secrets(Mutex<HashMap<String, String>>, AtomicBool);

impl Secrets {
    /// Make each read and each write fail, as a locked keychain does.
    pub fn lock_out(&self, locked: bool) {
        self.1.store(locked, Ordering::SeqCst);
    }

    pub fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

impl SecretStore for Secrets {
    fn set(&self, id: &str, secret: &str) -> Result<(), SecretUnavailable> {
        if self.1.load(Ordering::SeqCst) {
            return Err(SecretUnavailable("locked".into()));
        }
        self.0.lock().unwrap().insert(id.to_string(), secret.to_string());
        Ok(())
    }

    fn get(&self, id: &str) -> Result<Option<String>, SecretUnavailable> {
        if self.1.load(Ordering::SeqCst) {
            return Err(SecretUnavailable("locked".into()));
        }
        Ok(self.0.lock().unwrap().get(id).cloned())
    }

    fn delete(&self, id: &str) -> Result<(), SecretUnavailable> {
        self.0.lock().unwrap().remove(id);
        Ok(())
    }
}

pub(crate) struct World {
    pub project: tempfile::TempDir,
    pub machine: tempfile::TempDir,
    pub settings: GlobalSettingsStore,
    pub secrets: Arc<Secrets>,
}

impl World {
    pub fn new() -> Self {
        Self {
            project: tempfile::tempdir().unwrap(),
            machine: tempfile::tempdir().unwrap(),
            settings: GlobalSettingsStore::in_memory(),
            secrets: Arc::default(),
        }
    }

    pub fn root(&self) -> RootFs {
        RootFs::for_root(self.project.path())
    }

    pub fn store(&self) -> RootFs {
        RootFs::for_root(self.machine.path())
    }

    pub fn context(&self) -> Context<'_> {
        Context {
            root: self.root(),
            store: self.store(),
            key: "project".into(),
            settings: &self.settings,
            tokens: self.secrets.clone(),
        }
    }

    /// Add the address as the author does, and read it.
    pub fn add(&self, url: &str, token: Option<&str>) -> String {
        let context = self.context();
        let id = context.add(url, token).unwrap();
        context.read(&id).unwrap();
        id
    }
}
