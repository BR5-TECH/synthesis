//! The replay of the pending queue when a file cannot be read
//! (`GRS-graduation-run-log-storage.md` GRS-FR-KQHY, GRS-FR-CYAP, GRS-FR-MXDJ).

use super::*;
use crate::graduation::logs::records::{
    GraduationLogAttribution, GraduationLogLevel, GraduationLogOrigin, GraduationStructuredRecord,
};

fn fixture() -> (tempfile::TempDir, FsAccess, LogPaths) {
    let dir = tempfile::tempdir().unwrap();
    let fs = FsAccess::builder().allow_root(dir.path()).build().unwrap();
    let paths = LogPaths::new(dir.path().join("logs"));
    std::fs::create_dir_all(&paths.directory).unwrap();
    (dir, fs, paths)
}

fn structured(record_id: &str) -> GraduationLogRecord {
    GraduationLogRecord::Structured(GraduationStructuredRecord {
        attribution: GraduationLogAttribution {
            schema_version: 1,
            record_id: record_id.to_string(),
            sequence: 0,
            at: "2026-11-28T10:00:00Z".to_string(),
            run_id: "run-1".to_string(),
            phase_id: "work".to_string(),
            pass: Some(1),
            origin: GraduationLogOrigin::Application,
            producer: "stage_transition".to_string(),
        },
        level: GraduationLogLevel::Info,
        event: "stage_entered".to_string(),
        fields: serde_json::Map::new(),
    })
}

fn pending_line(record: &GraduationLogRecord) -> String {
    serde_json::to_string(record).unwrap()
}

fn ids_in_stream(paths: &LogPaths) -> Vec<String> {
    let bytes = std::fs::read(paths.stream(GraduationLogStream::Structured)).unwrap_or_default();
    String::from_utf8_lossy(&bytes).lines().filter_map(record_id_of_line).collect()
}

// GRS-FR-CYAP: a pending queue that exists and cannot be read stops the
// replay. It is not read as empty, so it is never cleared.
#[test]
fn an_unreadable_pending_queue_stops_the_replay_and_is_not_cleared() {
    let (_dir, fs, paths) = fixture();
    // A directory in place of the queue file: it exists, and no read of it
    // succeeds. An empty directory is also what a clear would remove.
    std::fs::create_dir_all(paths.pending()).unwrap();
    let mut indexes = GraduationLogIndexes::default();

    let outcome = replay_pending(&fs, &paths, &mut indexes);

    let failure = outcome.expect_err("the replay is refused");
    assert_eq!(failure.code, CODE_APPEND_FAILED);
    assert!(paths.pending().is_dir(), "the queue is kept");
}

// GRS-FR-MXDJ: a stream that exists and cannot be read stops the replay, so
// no pending record is appended a second time, and the queue stays.
#[test]
fn an_unreadable_stream_stops_the_replay_and_keeps_the_queue() {
    let (_dir, fs, paths) = fixture();
    std::fs::write(paths.pending(), format!("{}\n", pending_line(&structured("r-1")))).unwrap();
    std::fs::create_dir_all(paths.stream(GraduationLogStream::Structured)).unwrap();
    let mut indexes = GraduationLogIndexes::default();

    let failure = replay_pending(&fs, &paths, &mut indexes).expect_err("refused");

    assert_eq!(failure.pending_record_ids, vec!["r-1".to_string()], "the failure names the record");
    assert!(paths.pending().is_file(), "the queue is kept");
}

// GRS-FR-KQHY, GRS-FR-MXDJ: bytes that are not UTF-8 cost their own line
// alone. The replay still finds the record the stream holds, appends only the
// one it does not, and clears the queue.
#[test]
fn a_damaged_line_costs_only_itself_in_the_replay() {
    let (_dir, fs, paths) = fixture();
    let stream = paths.stream(GraduationLogStream::Structured);
    let mut held = structured("r-1");
    held.attribution_mut().sequence = 1;
    let mut stream_bytes = held.to_line().unwrap().into_bytes();
    stream_bytes.extend_from_slice(b"\n\xff\xfe broken\n");
    std::fs::write(&stream, &stream_bytes).unwrap();
    let mut queue = format!("{}\n", pending_line(&structured("r-1"))).into_bytes();
    queue.extend_from_slice(b"\xff\xfe\n");
    queue.extend_from_slice(format!("{}\n", pending_line(&structured("r-2"))).as_bytes());
    std::fs::write(paths.pending(), &queue).unwrap();
    let mut indexes = GraduationLogIndexes::default();
    indexes.structured.latest_sequence = 1;

    assert_eq!(replay_pending(&fs, &paths, &mut indexes).unwrap(), 0);

    assert_eq!(ids_in_stream(&paths), vec!["r-1".to_string(), "r-2".to_string()]);
    assert!(!paths.pending().exists(), "the queue is cleared");
}

// GRS-FR-KQHY: a missing queue holds nothing, and the replay answers at once.
#[test]
fn a_missing_pending_queue_replays_nothing() {
    let (_dir, fs, paths) = fixture();
    let mut indexes = GraduationLogIndexes::default();
    assert_eq!(replay_pending(&fs, &paths, &mut indexes).unwrap(), 0);
    assert!(ids_in_stream(&paths).is_empty());
}
