//! The carry of the stored assignments into a new worktree
//! (`WTC-worktree-context.md` WTC-FR-LBCY, `ASC-artifact-scanning.md`
//! ASC-FR-16).
//!
//! The application does not commit `.synthesis/library.toml`, so a worktree
//! made from a commit does not have the marks the author made after it. This
//! makes the new worktree's copy the same as the working copy of the source.

use super::{fsa, library_toml_path, LIBRARY_TOML_REL};

/// What [`carry_assignments`] did to the target's `library.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carried {
    /// The target already held the same bytes, or neither root has the file.
    Unchanged,
    /// The target's copy was written with the source's bytes.
    Written,
    /// The source has no file, so the target's copy was removed.
    Removed,
}

/// WTC-FR-LBCY: make `target`'s `.synthesis/library.toml` the same as
/// `source`'s, byte for byte. The bytes are copied rather than parsed, so a
/// file the parser cannot read and the author's own layout carry as they are.
pub fn carry_assignments(
    source: &crate::fs::RootFs,
    target: &crate::fs::RootFs,
) -> fsa::FsResult<Carried> {
    // SBS-FR-MJRC: the file is in the synthesis root, which every worktree shares.
    let (source, target) = (&source.synthesis_root(), &target.synthesis_root());
    let source_path = library_toml_path(source);
    let target_path = library_toml_path(target);
    let wanted = match source.read_bytes(&source_path) {
        Ok(bytes) => Some(bytes),
        Err(fsa::FsError::NotFound { .. }) => None,
        Err(e) => return Err(e),
    };
    let current = match target.read_bytes(&target_path) {
        Ok(bytes) => Some(bytes),
        Err(fsa::FsError::NotFound { .. }) => None,
        Err(e) => return Err(e),
    };
    match (wanted, current) {
        (Some(wanted), Some(current)) if wanted == current => Ok(Carried::Unchanged),
        (Some(wanted), _) => {
            target.write_bytes_atomic(&target_path, &wanted)?;
            Ok(Carried::Written)
        }
        (None, Some(_)) => {
            target.delete_under(target.path(), LIBRARY_TOML_REL, false)?;
            Ok(Carried::Removed)
        }
        (None, None) => Ok(Carried::Unchanged),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::RootFs;

    fn roots() -> (tempfile::TempDir, tempfile::TempDir, RootFs, RootFs) {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let source = RootFs::for_root(a.path());
        let target = RootFs::for_root(b.path());
        (a, b, source, target)
    }

    fn put(root: &RootFs, bytes: &[u8]) {
        root.write_bytes_atomic(library_toml_path(root), bytes).unwrap();
    }

    fn get(root: &RootFs) -> Option<Vec<u8>> {
        root.read_bytes(library_toml_path(root)).ok()
    }

    // WTC-FR-LBCY: a target with no file gets the source's bytes.
    #[test]
    fn a_target_without_the_file_gets_the_source_bytes() {
        let (_a, _b, source, target) = roots();
        let bytes = b"[assignments.\"docs/HLD.md\"]\ntype = \"doc\"\nscope = \"file\"\n";
        put(&source, bytes);
        assert_eq!(carry_assignments(&source, &target).unwrap(), Carried::Written);
        assert_eq!(get(&target).as_deref(), Some(&bytes[..]));
    }

    // WTC-FR-LBCY: a different target copy is replaced, byte for byte, also
    // when the source is not TOML the parser reads.
    #[test]
    fn a_different_target_copy_is_replaced_byte_for_byte() {
        let (_a, _b, source, target) = roots();
        put(&target, b"[assignments]\n");
        put(&source, b"# the author's layout\nnot = [valid\n");
        assert_eq!(carry_assignments(&source, &target).unwrap(), Carried::Written);
        assert_eq!(get(&target).as_deref(), Some(&b"# the author's layout\nnot = [valid\n"[..]));
    }

    // WTC-FR-LBCY: the same bytes cause no write. An atomic write replaces the
    // file, so the same inode shows that nothing was written.
    #[cfg(unix)]
    #[test]
    fn the_same_bytes_cause_no_write() {
        use std::os::unix::fs::MetadataExt;
        let (_a, b, source, target) = roots();
        put(&source, b"[assignments]\n");
        put(&target, b"[assignments]\n");
        let file = b.path().join(".synthesis/library.toml");
        let before = std::fs::metadata(&file).unwrap().ino();
        assert_eq!(carry_assignments(&source, &target).unwrap(), Carried::Unchanged);
        assert_eq!(std::fs::metadata(&file).unwrap().ino(), before);
    }

    // WTC-FR-LBCY: a target copy that cannot be read is an error, and is not
    // taken as "no file" and written over.
    #[cfg(unix)]
    #[test]
    fn a_target_copy_that_cannot_be_read_is_an_error_and_is_kept() {
        let (_a, b, source, target) = roots();
        put(&source, b"[assignments]\n");
        std::fs::create_dir_all(b.path().join(".synthesis")).unwrap();
        std::fs::write(b.path().join("elsewhere.toml"), b"x").unwrap();
        let link = b.path().join(".synthesis/library.toml");
        std::os::unix::fs::symlink(b.path().join("elsewhere.toml"), &link).unwrap();
        assert!(carry_assignments(&source, &target).is_err());
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    }

    // WTC-FR-LBCY: a source with no file removes the target's copy.
    #[test]
    fn a_source_without_the_file_removes_the_target_copy() {
        let (_a, _b, source, target) = roots();
        put(&target, b"[assignments]\n");
        assert_eq!(carry_assignments(&source, &target).unwrap(), Carried::Removed);
        assert_eq!(get(&target), None);
    }

    // WTC-FR-LBCY: with no file on either side nothing changes.
    #[test]
    fn no_file_on_either_side_changes_nothing() {
        let (_a, _b, source, target) = roots();
        assert_eq!(carry_assignments(&source, &target).unwrap(), Carried::Unchanged);
        assert_eq!(get(&target), None);
    }
}
