//! The rollback of a proposal update that did not complete (DCP-FR-FKMH,
//! PCP-FR-RVSN, CEP-FR-AXEV).
//!
//! An update writes the hunks file and the record of one proposal, and then
//! appends one comment. Where a later step fails, each file goes back to the
//! bytes it held before the update. A file that the update created where none
//! stood is removed. The three proposal stores share this one rollback.

use std::path::PathBuf;

use crate::fs::{FsError, RootFs};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

/// What one file held before the update.
enum Prior {
    /// No file stood at the path.
    Absent,
    /// The bytes the file held.
    Text(String),
    /// The file could not be read. A rollback leaves it as the update left it,
    /// because nothing that it held is known.
    Unreadable,
}

/// The files of one proposal that an update writes, with what each held before.
pub struct UpdateRollback<'a> {
    root: &'a RootFs,
    files: Vec<(PathBuf, Prior)>,
}

impl<'a> UpdateRollback<'a> {
    /// Read what each of `paths` holds now, before the update writes any.
    pub fn capture(root: &'a RootFs, paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let files = paths
            .into_iter()
            .map(|path| {
                let prior = match root.read_text(&path) {
                    Ok(text) => Prior::Text(text),
                    Err(FsError::NotFound { .. }) => Prior::Absent,
                    Err(_) => Prior::Unreadable,
                };
                (path, prior)
            })
            .collect();
        Self { root, files }
    }

    /// Put each file back as it was, in the order it was captured. A file that
    /// was absent is removed. Every step that fails is recorded as an `ERROR`
    /// that names `op` and the file, and the other files are still restored.
    pub fn restore<S>(&self, sink: &S, op: &str)
    where
        S: LogSink + Clone + Send + 'static,
    {
        for (path, prior) in &self.files {
            let outcome = match prior {
                Prior::Text(text) => self.root.write_text_atomic(path, text),
                Prior::Absent => match self.root.access().delete_path(path, false) {
                    Err(FsError::NotFound { .. }) => Ok(()),
                    removed => removed,
                },
                Prior::Unreadable => {
                    logging::log_error(
                        sink,
                        &BUFFER,
                        &[Domain::Backend],
                        "a proposal update could not restore a file it did not read",
                        log_fields! { "op" => op, "path" => path.display().to_string() },
                    );
                    continue;
                }
            };
            if let Err(error) = outcome {
                logging::log_error(
                    sink,
                    &BUFFER,
                    &[Domain::Backend],
                    "a proposal update could not restore a file",
                    log_fields! {
                        "op" => op,
                        "path" => path.display().to_string(),
                        "error" => error.to_string(),
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sink that publishes nothing, for a test.
    #[derive(Clone)]
    struct Silent;
    impl LogSink for Silent {
        fn publish(&self, _state: &crate::logging::BufferState) {}
    }

    // DCP-FR-FKMH, CEP-FR-AXEV: a file the update changed gets its bytes back,
    // and a file the update created where none stood is removed.
    #[test]
    fn a_rollback_restores_each_file_and_removes_a_created_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = RootFs::for_root(dir.path());
        let record = dir.path().join("p1.toml");
        let hunks = dir.path().join("p1.hunks");
        std::fs::write(&record, "before").unwrap();
        let rollback = UpdateRollback::capture(&root, [hunks.clone(), record.clone()]);

        std::fs::write(&hunks, "created").unwrap();
        std::fs::write(&record, "after").unwrap();
        rollback.restore(&Silent, "test");
        assert!(std::fs::metadata(&hunks).is_err(), "the created file is removed");
        assert_eq!(std::fs::read_to_string(&record).unwrap(), "before");

        // A rollback before any write changes nothing and records nothing.
        rollback.restore(&Silent, "test::again");
        assert!(std::fs::metadata(&hunks).is_err());
        assert_eq!(std::fs::read_to_string(&record).unwrap(), "before");
        let filter: crate::logging::LogFilter =
            serde_json::from_value(serde_json::json!({ "query": "test::again" })).unwrap();
        assert!(BUFFER.query(&filter, None, 100).unwrap().records.is_empty());
    }

    // DCP-FR-FKMH: a restore step that fails is an ERROR that names the file,
    // and the files after it are still restored.
    #[test]
    fn a_failed_step_is_recorded_and_the_rest_are_restored() {
        let dir = tempfile::tempdir().unwrap();
        let root = RootFs::for_root(dir.path());
        let first = dir.path().join("p1.hunks");
        let second = dir.path().join("p1.toml");
        std::fs::write(&first, "hunks before").unwrap();
        std::fs::write(&second, "record before").unwrap();
        let rollback = UpdateRollback::capture(&root, [first.clone(), second.clone()]);

        // A folder with an entry now stands where the first file was, so its
        // bytes cannot be written back.
        std::fs::remove_file(&first).unwrap();
        std::fs::create_dir(&first).unwrap();
        std::fs::write(first.join("inside"), "x").unwrap();
        std::fs::write(&second, "record after").unwrap();
        rollback.restore(&Silent, "test::failed_step");

        assert_eq!(std::fs::read_to_string(&second).unwrap(), "record before");
        let filter: crate::logging::LogFilter =
            serde_json::from_value(serde_json::json!({ "query": "test::failed_step" })).unwrap();
        let records = BUFFER.query(&filter, None, 100).unwrap().records;
        assert_eq!(records.len(), 1, "one record for the failed step");
        assert_eq!(
            records[0].fields.get("path"),
            Some(&serde_json::json!(first.display().to_string()))
        );
    }

    // DCP-FR-FKMH: a file that could not be read before the update is left as
    // the update left it, and the gap is recorded as an ERROR.
    #[test]
    fn a_file_that_could_not_be_read_is_left_and_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let root = RootFs::for_root(dir.path());
        // A folder stands where the file should be, so it cannot be read.
        let odd = dir.path().join("p1.hunks");
        std::fs::create_dir(&odd).unwrap();
        let rollback = UpdateRollback::capture(&root, [odd.clone()]);
        rollback.restore(&Silent, "test::unreadable");
        assert!(odd.is_dir(), "nothing is removed");
        let filter: crate::logging::LogFilter =
            serde_json::from_value(serde_json::json!({ "query": "test::unreadable" })).unwrap();
        let records = BUFFER.query(&filter, None, 100).unwrap().records;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].level, crate::logging::LogLevel::Error);
    }
}
