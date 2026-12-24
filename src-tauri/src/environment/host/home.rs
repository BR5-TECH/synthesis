//! The folder of the service (RNV-FR-HOME, RNV-FR-ONLY).

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use crate::fs::{FsAccess, RootFs};

/// Another folder, for a test and for a second environment of one user.
pub const HOME_VARIABLE: &str = "SYNTHESIS_HOST_HOME";

const EXPORTS: &str = "exports";

#[derive(Clone)]
pub struct Home {
    fs: RootFs,
}

fn failed(what: &str, error: impl std::fmt::Display) -> String {
    format!("{what}: {error}")
}

impl Home {
    pub fn default_path() -> Option<PathBuf> {
        std::env::var_os(HOME_VARIABLE).map(PathBuf::from).or_else(Self::usual_path)
    }

    fn usual_path() -> Option<PathBuf> {
        dirs::home_dir().map(|home| home.join(".synthesis-host"))
    }

    /// Whether this is the one folder that a start with no variable uses. The
    /// variable itself tells nothing, because `connect` gives it to each service.
    pub fn is_usual(&self) -> bool {
        Self::usual_path().is_some_and(|usual| usual == self.path())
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

    /// Only the user can read the file, as a second guard after the folder.
    pub fn write(&self, name: &str, text: &str) -> Result<(), String> {
        let path = self.file(name);
        self.fs
            .write_text_atomic(&path, text)
            .map_err(|error| failed("A file of the service cannot be written", error))?;
        crate::fs::private_file(&path)
            .map_err(|error| failed("A file of the service cannot be made private", error))
    }

    pub fn remove(&self, name: &str) -> Result<(), String> {
        if !self.exists(name) {
            return Ok(());
        }
        self.fs
            .delete_under(self.path(), name, false)
            .map_err(|error| failed("A file of the service cannot be removed", error))
    }

    /// Remove what an export left behind that no laptop took.
    pub fn sweep_exports(&self) {
        let _ = self.fs.delete_under(self.path(), EXPORTS, true);
    }

    /// A new folder for one export.
    pub fn make_export(&self) -> Result<PathBuf, String> {
        let folder = Path::new(EXPORTS).join(crate::environment::tls::random_text(8));
        self.fs
            .create_dir_under(self.path(), &folder)
            .map_err(|error| failed("A folder for the export cannot be made", error))?;
        Ok(self.path().join(folder))
    }

    /// The file of an export. Its folder is removed with it.
    pub fn take_export(&self, path: &str) -> Result<Vec<u8>, String> {
        let gone = || "The export is not there.".to_string();
        let below = Path::new(path).strip_prefix(self.file(EXPORTS)).map_err(|_| gone())?;
        let mut parts = below.components();
        // A name alone: `..` would lead to the other files of the service.
        let (Some(Component::Normal(folder)), Some(Component::Normal(_)), None) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(gone());
        };
        // An export that failed left a folder with no file.
        let bytes = self.fs.read_bytes(self.file(EXPORTS).join(below)).map_err(|_| gone());
        let folder = Path::new(EXPORTS).join(folder);
        let _ = self.fs.delete_under(self.path(), folder, true);
        bytes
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

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-FILE, RNV-FR-VLTF: a laptop takes a file of an export and no other
    // file of the service, and the folder of the service stays.
    #[test]
    fn only_a_file_of_an_export_goes_out() {
        let folder = tempfile::tempdir().unwrap();
        let home = Home::open(&folder.path().canonicalize().unwrap()).unwrap();
        home.write("secrets.key", "k").unwrap();
        let export = home.make_export().unwrap();
        let file = export.join("a.log");
        home.fs.write_text_atomic(&file, "x").unwrap();
        let path = |path: PathBuf| path.to_string_lossy().into_owned();
        for refused in [
            home.path().join("exports/../secrets.key"),
            home.path().join("secrets.key"),
            export.join("../../secrets.key"),
            export.clone(),
            PathBuf::from("/etc/hosts"),
        ] {
            assert!(home.take_export(&path(refused.clone())).is_err(), "{refused:?}");
        }
        assert_eq!(home.read("secrets.key").as_deref(), Some("k"));
        assert_eq!(home.take_export(&path(file)).unwrap(), b"x");
        assert!(!crate::fs::probe_exists(&export), "the host keeps no copy");
    }
}
