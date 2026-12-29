//! RFT-FR-05, RFT-FR-UDBH, RFT-FR-LHSW: only a regular file is read, and at
//! most 64 MiB of it.

use super::*;

/// A file of `len` bytes, all zero. The file is sparse, so a large one costs
/// no disk.
fn sized(root: &std::path::Path, rel: &str, len: u64) {
    let file = std::fs::File::create(root.join(rel)).unwrap();
    file.set_len(len).unwrap();
}

// RFT-FR-UDBH: a FIFO is the retryable not-a-regular-file refusal, and the
// call returns at once instead of waiting for a writer.
#[cfg(unix)]
#[test]
fn a_fifo_is_refused_and_never_blocks() {
    let project = project();
    // A writer waits on the FIFO, so a read that opens it gets data and fails
    // the test at once instead of waiting for ever.
    let writer = crate::tools::tests::fifo_writer::FifoWriter::make(&project.root.join("pipe"));

    let refusal = project.at("pipe").expect_err("a FIFO is not a regular file");

    assert_eq!(refusal, not_regular_refusal());
    assert_eq!(refusal.kind(), ToolErrorKind::InvalidArgs);
    assert!(refusal.retryable());
    assert_eq!(refusal.to_string(), NOT_REGULAR);
    writer.release();
}

// RFT-FR-LHSW: a file over 64 MiB is the not-retryable too-large refusal, also
// for a call that names a line range.
#[test]
fn a_file_over_the_limit_is_refused_also_for_a_line_range() {
    let project = project();
    sized(&project.root, "huge.txt", MAX_READ_BYTES + 1);

    let whole = project.at("huge.txt").expect_err("over the limit");
    let ranged = project
        .read(ReadFileArgs { path: "huge.txt".to_string(), offset: Some(0), limit: Some(1) })
        .expect_err("a range does not change the limit");

    for refusal in [whole, ranged] {
        assert_eq!(refusal, too_large_refusal(TOO_LARGE));
        assert_eq!(refusal.kind(), ToolErrorKind::Other);
        assert!(!refusal.retryable());
        assert_eq!(refusal.to_string(), TOO_LARGE);
        assert!(TOO_LARGE.contains(&format!("{} MiB", MAX_READ_BYTES >> 20)));
    }
}

// RFT-FR-05, RFT-FR-06, RFT-FR-LHSW: a file of exactly 64 MiB is read whole.
#[test]
fn a_file_at_the_limit_is_read_whole() {
    let project = project();
    sized(&project.root, "full.txt", MAX_READ_BYTES);

    let text = project.at("full.txt").expect("at the limit");

    assert_eq!(text.len() as u64, MAX_READ_BYTES);
}

// RFT-FR-LHSW, RFT-FR-20: the refusal record names the reason and carries no
// byte of the file.
#[test]
fn the_too_large_record_carries_no_content() {
    static BUFFER: LogBuffer = LogBuffer::new();
    let project = project();
    std::fs::write(project.root.join("huge.txt"), BINARY_MARKER).unwrap();
    let huge = std::fs::OpenOptions::new().write(true).open(project.root.join("huge.txt"));
    huge.unwrap().set_len(MAX_READ_BYTES + 1).unwrap();

    let tool = project.logged_tool(&BUFFER);
    let args = ReadFileArgs { path: "huge.txt".to_string(), offset: None, limit: None };
    assert!(block_on(tool.call(args)).is_err());

    let rendered = rendered_records(&BUFFER);
    assert!(rendered.contains("file_too_large"), "the record names the reason: {rendered}");
    assert!(!rendered.contains(BINARY_MARKER), "no byte of the file reaches a record");
}
