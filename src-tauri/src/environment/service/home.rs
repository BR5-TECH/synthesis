//! The folder of the service (RNV-FR-HOME, RNV-FR-ONLY).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::fs::{FsAccess, RootFs};

/// Another folder, for a test and for a second environment of one user.
pub const HOME_VARIABLE: &str = "SYNTHESIS_HOST_HOME";

#[derive(Clone)]
pub struct Home {
    fs: RootFs,
}

fn failed(what: &str, error: impl std::fmt::Display) -> String {
    format!("{what}: {error}")
}

impl Home {
    pub fn default_path() -> Option<PathBuf> {
        std::env::var_os(HOME_VARIABLE)
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|home| home.join(".synthesis-host")))
    }

    /// Open the folder, and make it where it is not there. Only its user can
    /// read it.
    pub fn open(path: &Path) -> Result<Self, String> {
        crate::fs::private_folder(path)
            .map_err(|error| failed("The folder of the service cannot be made", error))?;
        let access = FsAccess::builder()
            .allow_root(path)
            .build()
            .map_err(|error| failed("The folder of the service cannot be opened", error))?;
        Ok(Self { fs: RootFs::new(path.to_path_buf(), Arc::new(access)) })
    }

    pub fn path(&self) -> &Path {
        self.fs.path()
    }

    pub fn socket(&self) -> PathBuf {
        self.path().join("service.sock")
    }

    fn file(&self, name: &str) -> PathBuf {
        self.path().join(name)
    }

    pub fn read(&self, name: &str) -> Option<String> {
        self.fs.read_text(self.file(name)).ok()
    }

    pub fn exists(&self, name: &str) -> bool {
        self.fs.exists(self.file(name))
    }

    pub fn write(&self, name: &str, text: &str) -> Result<(), String> {
        self.fs
            .write_text_atomic(self.file(name), text)
            .map_err(|error| failed("A file of the service cannot be written", error))
    }

    pub fn remove(&self, name: &str) -> Result<(), String> {
        if !self.exists(name) {
            return Ok(());
        }
        self.fs
            .delete_under(self.path(), name, false)
            .map_err(|error| failed("A file of the service cannot be removed", error))
    }

    pub fn read_json<T: serde::de::DeserializeOwned + Default>(&self, name: &str) -> T {
        self.read(name).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    pub fn write_json<T: serde::Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let text = serde_json::to_string_pretty(value)
            .map_err(|error| failed("A file of the service cannot be written", error))?;
        self.write(name, &text)
    }
}
