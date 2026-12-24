//! The files of the service of a remote environment that no `FsAccess` can
//! serve (`RNV-remote-environments.md`): the lock and the log that a process
//! holds open, the folder that must stand before an access to it, and the
//! packages that a laptop sends as a stream.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{app_data_dir, FsAccess, FsError, FsResult, RootFs};

/// Take a lock file for the life of the returned handle. `None` where another
/// process holds it. The system frees the lock when the process ends.
pub fn lock_file(path: &Path) -> io::Result<Option<fs::File>> {
    let file = fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(error)) => Err(error),
    }
}

/// RNC-FR-INST: the folder of the downloaded packages of one build. The packages
/// of other builds have no use any more, so they are removed.
pub fn service_packages(build: &str) -> FsResult<RootFs> {
    let folder = app_data_dir()?.join("host-packages");
    fs::create_dir_all(folder.join(build)).map_err(FsError::Io)?;
    for entry in fs::read_dir(&folder).map_err(FsError::Io)?.flatten() {
        if entry.file_name().to_string_lossy() != build {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    let folder = folder.join(build);
    let access = FsAccess::builder()
        .allow_root(&folder)
        .build()
        .map_err(|error| FsError::Io(io::Error::other(error.to_string())))?;
    Ok(RootFs::new(folder, std::sync::Arc::new(access)))
}

/// Read a file as a stream, for a copy that is too large to hold.
pub async fn open_stream(path: &Path) -> io::Result<tokio::fs::File> {
    tokio::fs::File::open(path).await
}

/// Open a file for the output of a child process, which adds to its end.
pub fn append_file(path: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new().create(true).append(true).open(path)
}

/// Make a folder that only its owner can read. The mode is set each time, so a
/// folder that stood there with another mode is corrected.
pub fn private_folder(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// RNV-FR-HOME: the one folder of the service of a remote environment. Where it
/// is set, both user-scoped roots stand in it, so the service shares no store
/// with a desktop application on the same computer.
static SERVICE_HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub(super) fn service_home() -> Option<&'static PathBuf> {
    SERVICE_HOME.get()
}

/// Set the folder of the service, before anything reads a root.
pub fn use_service_home(home: PathBuf) {
    let _ = SERVICE_HOME.set(home);
}
