//! The files of a transfer, on the disk of each side (PMV-FR-NTAL, PMV-FR-CWJQ).
//!
//! Each move has one folder below the short data folder. Its name comes from what
//! moves, so a move that starts again finds the parts that arrived.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::MoveError;
use crate::fs::{FsAccess, OpenMode};

/// PMV-FR-NTAL.
pub const PART: usize = 4 * 1024 * 1024;
const FOLDER: &str = "mv";
/// A folder that no move used in this time is of a move that nobody continues.
const OLD: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parcel {
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
}

pub struct Shelf {
    root: PathBuf,
    folder: PathBuf,
    fs: Arc<FsAccess>,
}

impl Shelf {
    /// The folder of the move `id` below `short`.
    pub fn open(short: &Path, id: &str) -> Result<Self, MoveError> {
        let plain = !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit());
        if !plain {
            return Err(MoveError::damaged());
        }
        let fs = FsAccess::builder()
            .owned_root(short)
            .build()
            .map_err(|_| MoveError::new(super::ERR_FAILED, "The transfer has no folder."))?;
        let root = short.join(FOLDER);
        Ok(Self { folder: root.join(id), root, fs: Arc::new(fs) })
    }

    pub fn fs(&self) -> &Arc<FsAccess> {
        &self.fs
    }

    /// A file of the move. A name that leaves the folder is refused.
    pub fn file(&self, name: &str) -> Result<PathBuf, MoveError> {
        let mut parts = Path::new(name).components();
        match (parts.next(), parts.next()) {
            (Some(Component::Normal(_)), None) => Ok(self.folder.join(name)),
            _ => Err(MoveError::damaged()),
        }
    }

    pub fn describe(&self, name: &str) -> Result<Parcel, MoveError> {
        let path = self.file(name)?;
        let mut file = self.fs.open_file(&path, OpenMode::ReadOnly)?;
        let (mut part, mut digest, mut bytes) = (vec![0; 1024 * 1024], Sha256::new(), 0);
        loop {
            let read = file.read(&mut part)?;
            if read == 0 {
                break;
            }
            digest.update(&part[..read]);
            bytes += read as u64;
        }
        let sha256 = digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Parcel { name: name.to_string(), bytes, sha256 })
    }

    pub fn read(&self, name: &str, from: u64) -> Result<Vec<u8>, MoveError> {
        let path = self.file(name)?;
        let left = self.fs.file_info(&path)?.size.saturating_sub(from);
        Ok(self.fs.read_range(path, from, left.min(PART as u64))?)
    }

    fn arriving(&self, parcel: &Parcel) -> Result<PathBuf, MoveError> {
        // A parcel of another content is another file.
        let short: String = parcel.sha256.chars().take(16).collect();
        self.file(&format!("{}.{short}.part", parcel.name))
    }

    /// How much of a parcel is here.
    pub fn begin(&self, parcel: &Parcel) -> Result<u64, MoveError> {
        let path = self.arriving(parcel)?;
        if self.fs.is_file(self.file(&parcel.name)?)
            && self.describe(&parcel.name).is_ok_and(|own| own == *parcel)
        {
            return Ok(parcel.bytes);
        }
        let held = self.fs.file_info(&path).map(|info| info.size).unwrap_or(0);
        if held > parcel.bytes {
            self.fs.delete_path(&path, false)?;
            return Ok(0);
        }
        Ok(held)
    }

    /// Add one part. A part that is here already changes nothing, because a lost
    /// answer makes the sender send it again. Gives how much is here then.
    pub fn append(&self, parcel: &Parcel, from: u64, part: &[u8]) -> Result<u64, MoveError> {
        let held = self.begin(parcel)?;
        if from != held {
            return Ok(held);
        }
        let mut file = self.fs.open_file(self.arriving(parcel)?, OpenMode::Append)?;
        file.write_all(part)?;
        file.flush()?;
        Ok(held + part.len() as u64)
    }

    /// PMV-FR-CWJQ: the complete file, with the digest of the sender.
    pub fn finish(&self, parcel: &Parcel) -> Result<PathBuf, MoveError> {
        let done = self.file(&parcel.name)?;
        if self.fs.is_file(&done) && self.describe(&parcel.name).is_ok_and(|own| own == *parcel) {
            return Ok(done);
        }
        let path = self.arriving(parcel)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // An empty parcel sends no part.
        if parcel.bytes == 0 {
            self.fs.open_file(&path, OpenMode::Truncate)?;
        }
        let own = self.describe(&name)?;
        if (own.bytes, &own.sha256) != (parcel.bytes, &parcel.sha256) {
            self.fs.delete_path(&path, false)?;
            return Err(MoveError::damaged());
        }
        if self.fs.is_file(&done) {
            self.fs.delete_path(&done, false)?;
        }
        self.fs.rename_path(&path, &parcel.name)?;
        Ok(done)
    }

    pub fn remove(&self) {
        if self.fs.exists(&self.folder) {
            let _ = self.fs.delete_owned_tree(&self.folder);
        }
    }

    /// Remove what earlier moves left.
    pub fn sweep(&self) {
        for entry in self.fs.list_dir(&self.root).unwrap_or_default() {
            let path = self.root.join(&entry.name);
            // A part that arrives changes its file, and not the folder.
            let files = self.fs.list_dir(&path).unwrap_or_default();
            let all = files.iter().map(|file| path.join(&file.name)).chain([path.clone()]);
            let changed = all.filter_map(|path| self.fs.file_info(path).ok()?.modified).max();
            let age = changed.and_then(|at| at.elapsed().ok());
            if path != self.folder && age.is_some_and(|age| age > OLD) {
                let _ = self.fs.delete_owned_tree(&path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // PMV-FR-NTAL, PMV-FR-CWJQ: a transfer goes on after a break, a part that comes
    // two times counts once, and a wrong file is never used.
    #[test]
    fn a_parcel_arrives_in_parts() {
        let folder = tempfile::tempdir().unwrap();
        let short = folder.path().canonicalize().unwrap();
        let source = Shelf::open(&short, "a1").unwrap();
        let mut file =
            source.fs.open_file(source.file("code").unwrap(), OpenMode::Truncate).unwrap();
        file.write_all(b"hello world").unwrap();
        drop(file);
        let parcel = source.describe("code").unwrap();
        assert_eq!((parcel.bytes, source.read("code", 6).unwrap()), (11, b"world".to_vec()));

        let target = || Shelf::open(&short, "b2").unwrap();
        assert_eq!(target().begin(&parcel).unwrap(), 0);
        assert_eq!(target().append(&parcel, 0, b"hello ").unwrap(), 6);
        assert_eq!(target().append(&parcel, 0, b"hello ").unwrap(), 6, "the same part again");
        assert_eq!(target().begin(&parcel).unwrap(), 6, "after a restart");
        assert_eq!(target().append(&parcel, 6, b"world").unwrap(), 11);
        let done = target().finish(&parcel).unwrap();
        assert_eq!(target().fs.read_text(&done).unwrap(), "hello world");
        assert_eq!(target().begin(&parcel).unwrap(), 11, "it is not sent again");

        let wrong = Parcel { sha256: "0".repeat(64), name: "other".into(), bytes: 3 };
        target().append(&wrong, 0, b"abc").unwrap();
        assert_eq!(target().finish(&wrong).unwrap_err().code, super::super::ERR_DAMAGED);
        assert_eq!(target().begin(&wrong).unwrap(), 0);
        for name in ["../x", "a/b", ""] {
            assert!(target().file(name).is_err(), "{name}");
        }
        assert!(Shelf::open(&short, "../b2").is_err());
    }
}
