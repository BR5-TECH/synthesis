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

/// RNV-FR-INST: the files of a package, by their names. Another file of the folder
/// is not of the program.
#[cfg(all(unix, not(feature = "desktop")))]
const PACKAGE_FILES: &[&str] = &[
    "synthesis-host",
    "libonnxruntime.so",
    "libonnxruntime.dylib",
    "LICENSE-onnxruntime",
    "microsandbox-runtime.tar.gz",
];

/// Copy the package in `from` to `<bin>/<build>`, and let `<bin>/current` name it.
#[cfg(all(unix, not(feature = "desktop")))]
pub fn install_program(from: &Path, bin: &Path, build: &str) -> io::Result<()> {
    let to = bin.join(build);
    if from.canonicalize()? != to.canonicalize().unwrap_or_default() {
        private_folder(bin)?;
        let part = bin.join(format!(".part-{}", std::process::id()));
        fs::create_dir_all(&part)?;
        for name in PACKAGE_FILES.iter().filter(|name| from.join(name).is_file()) {
            fs::copy(from.join(name), part.join(name))?;
        }
        let _ = fs::remove_dir_all(&to);
        fs::rename(&part, &to)?;
    }
    let link = bin.join(format!(".current-{}", std::process::id()));
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(build, &link)?;
    fs::rename(link, bin.join("current"))
}

/// Remove the programs of other builds, each of which has more than 100 MB.
#[cfg(all(unix, not(feature = "desktop")))]
pub fn remove_other_programs(bin: &Path, build: &str) {
    for entry in fs::read_dir(bin).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if name != build && name != "current" {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// RNV-FR-UNST: remove the programs of every build.
#[cfg(all(unix, not(feature = "desktop")))]
pub fn remove_programs(bin: &Path) -> io::Result<()> {
    match fs::remove_dir_all(bin) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Make one folder. Its parent must be there.
pub fn make_folder(path: &Path) -> io::Result<()> {
    fs::create_dir(path)
}

/// Read a file as a stream, for a copy that is too large to hold.
pub async fn open_stream(path: &Path) -> io::Result<tokio::fs::File> {
    tokio::fs::File::open(path).await
}

/// Open a file for the output of a child process, which adds to its end.
pub fn append_file(path: &Path) -> io::Result<fs::File> {
    let mut open = fs::OpenOptions::new();
    open.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    open.open(path)
}

/// Write a file that only its owner can read. An earlier file goes first, so its
/// mode does not stay.
pub fn write_private_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    remove_private_file(path)?;
    let mut open = fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    io::Write::write_all(&mut open.open(path)?, bytes)
}

/// Remove a file of [`write_private_file`]. A file that is gone is no error.
pub fn remove_private_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Let only the owner of a file read it.
pub fn private_file(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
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

/// RNV-FR-LOCK: a lock file that several holders share. It is free again when
/// the last one drops it, or ends.
#[derive(Debug)]
pub struct Lock(#[allow(dead_code)] fs::File); // Held for its life alone.

/// A look at a lock takes it for a moment, so a first refusal can be that.
const LOCK_TRIES: u32 = 20;
/// The holder writes one small file, so ten seconds is a program that hangs.
const EXCLUSIVE_TRIES: u32 = 1_000;
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_millis(10);

impl Lock {
    fn open(path: &Path) -> io::Result<fs::File> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::OpenOptions::new().create(true).truncate(false).write(true).read(true).open(path)
    }

    pub fn shared(path: &Path) -> io::Result<Option<Self>> {
        let file = Self::open(path)?;
        for _ in 0..LOCK_TRIES {
            match file.try_lock_shared() {
                Ok(()) => return Ok(Some(Self(file))),
                Err(fs::TryLockError::WouldBlock) => std::thread::sleep(LOCK_WAIT),
                Err(fs::TryLockError::Error(error)) => return Err(error),
            }
        }
        Ok(None)
    }

    /// Wait for the lock alone, for a change of a file that takes a moment.
    pub fn exclusive(path: &Path) -> io::Result<Self> {
        let file = Self::open(path)?;
        for _ in 0..EXCLUSIVE_TRIES {
            match file.try_lock() {
                Ok(()) => return Ok(Self(file)),
                Err(fs::TryLockError::WouldBlock) => std::thread::sleep(LOCK_WAIT),
                Err(fs::TryLockError::Error(error)) => return Err(error),
            }
        }
        Err(io::Error::new(io::ErrorKind::WouldBlock, "another program holds the file"))
    }

    /// Whether somebody holds the lock.
    pub fn is_held(path: &Path) -> bool {
        if !path.is_file() {
            return false;
        }
        let Ok(file) = Self::open(path) else { return false };
        matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock))
    }
}

/// The folder of the locks of the projects. Every program of the user has the
/// same one, whatever its home for data is.
pub fn project_locks() -> Option<PathBuf> {
    #[cfg(test)]
    return Some(std::env::temp_dir().join(format!("synthesis-locks-{}", std::process::id())));
    #[cfg(not(test))]
    dirs::home_dir().map(|home| home.join(".synthesis/locks"))
}

/// RNV-FR-HLOG: write the systemd unit of the user.
pub fn write_user_unit(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, text)
}

/// Move a log away where it is larger than `limit`, so that a log and the one
/// before it hold at most twice as much.
pub fn turn_log(path: &Path, limit: u64) {
    if fs::metadata(path).is_ok_and(|file| file.len() > limit) {
        let _ = fs::rename(path, path.with_extension("log.1"));
    }
}
