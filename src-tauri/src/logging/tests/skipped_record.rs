//! A stored record that a listing skips (LGC-FR-16: the emitter keeps content
//! out of the record).

use super::*;

/// The records of the shared buffer that name `id` with `message`.
fn records_naming(message: &str, id: &str) -> Vec<LogRecord> {
    let filter: LogFilter = serde_json::from_value(serde_json::json!({ "query": id })).unwrap();
    BUFFER
        .query(&filter, None, 5000)
        .expect("a page")
        .records
        .into_iter()
        .filter(|r| r.message == message)
        .collect()
}

// LGC-FR-16: a skipped record is a WARN that names the kind of record, its id
// and the kind of error, and carries no content of the file.
#[test]
fn a_skipped_record_names_its_kind_id_and_error_kind_only() {
    let id = "skipped-record-test-1";
    let error = crate::fs::FsError::Toml {
        path: std::path::PathBuf::from("/x/secret-content.toml"),
        message: "the content line".to_string(),
    };
    log_skipped_record("work stream", id, &error);

    let found = records_naming("a stored record could not be read and was skipped", id);
    assert_eq!(found.len(), 1);
    let record = &found[0];
    assert_eq!(record.level, LogLevel::Warn);
    assert_eq!(record.fields.get("record"), Some(&serde_json::json!("work stream")));
    assert_eq!(record.fields.get("error_kind"), Some(&serde_json::json!("toml")));
    let line = serde_json::to_string(record).unwrap();
    assert!(!line.contains("the content line"), "{line}");
}

// A missing record is no failure, and nothing is logged for it.
#[test]
fn a_missing_record_is_not_logged() {
    let id = "skipped-record-test-2";
    let error = crate::fs::FsError::NotFound { path: std::path::PathBuf::from("/x/gone.toml") };
    log_skipped_record("work stream", id, &error);
    assert!(records_naming("a stored record could not be read and was skipped", id).is_empty());
}
