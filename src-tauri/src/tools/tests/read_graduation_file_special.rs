//! RGF-FR-07, RGF-FR-09, RGF-FR-BBFK: the read of the run's working copy takes
//! only a regular file, and at most 16 MiB of it.

use super::*;
use crate::tools::file_read::{
    not_regular_refusal, too_large_refusal, MAX_READ_BYTES, NOT_REGULAR, TOO_LARGE,
};

fn working_copy() -> (tempfile::TempDir, FsAccess) {
    let dir = tempfile::TempDir::new().unwrap();
    let access = FsAccess::builder().allow_root(dir.path()).build().expect("the working copy");
    (dir, access)
}

fn at(access: &FsAccess, root: &std::path::Path, path: &str) -> Result<String, ToolRefusal> {
    read(
        access,
        root,
        &ReadGraduationFileArgs { path: path.to_string(), offset: None, limit: None },
    )
}

fn sized(root: &std::path::Path, rel: &str, len: u64) {
    let file = std::fs::File::create(root.join(rel)).unwrap();
    file.set_len(len).unwrap();
}

// RGF-FR-BBFK: a FIFO is the retryable not-a-regular-file refusal, and the call
// does not wait for a writer.
#[cfg(unix)]
#[test]
fn a_fifo_is_refused_and_never_blocks() {
    let (dir, access) = working_copy();
    // A writer waits on the FIFO, so a read that opens it gets data and fails
    // the test at once instead of waiting for ever.
    let writer = crate::tools::tests::fifo_writer::FifoWriter::make(&dir.path().join("pipe"));

    let refusal = at(&access, dir.path(), "pipe").expect_err("a FIFO is not a regular file");

    assert_eq!(refusal, not_regular_refusal());
    assert!(refusal.retryable());
    assert_eq!(refusal.to_string(), NOT_REGULAR);
    writer.release();
}

// RGF-FR-07, RGF-FR-09, RGF-FR-BBFK: a file over 16 MiB is the not-retryable
// too-large refusal, also for a line range. A file of exactly 16 MiB is read
// whole.
#[test]
fn a_file_over_the_limit_is_refused_and_one_at_the_limit_is_read() {
    let (dir, access) = working_copy();
    sized(dir.path(), "huge.txt", MAX_READ_BYTES + 1);
    sized(dir.path(), "full.txt", MAX_READ_BYTES);

    let whole = at(&access, dir.path(), "huge.txt").expect_err("over the limit");
    let ranged = read(
        &access,
        dir.path(),
        &ReadGraduationFileArgs { path: "huge.txt".to_string(), offset: Some(3), limit: Some(1) },
    )
    .expect_err("a range does not change the limit");
    for refusal in [whole, ranged] {
        assert_eq!(refusal, too_large_refusal(TOO_LARGE));
        assert!(!refusal.retryable());
    }

    let text = at(&access, dir.path(), "full.txt").expect("at the limit");
    assert_eq!(text.len() as u64, MAX_READ_BYTES);
}
