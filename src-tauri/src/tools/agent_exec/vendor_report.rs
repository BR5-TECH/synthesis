//! The report file that a CLI writes about its own turn (EAC-FR-ISRB,
//! EAC-FR-DMFI). It carries the usage and the failure message of a CLI whose
//! output holds neither, and it never carries an answer.

use std::path::PathBuf;

use super::*;

/// EAC-FR-ISRB: the most bytes of a report that are read.
const LIMIT_REPORT: u64 = 4 * 1024 * 1024;

/// The report of one launch: a file in a folder of that launch alone, below the
/// session-state directory.
pub(super) struct VendorReport<'a> {
    pub vendor: &'a str,
    pub path: PathBuf,
}

impl VendorReport<'_> {
    /// The text of the report, or `None` where it cannot be read. No content of
    /// it reaches a record.
    pub(super) fn read<S>(&self, sink: &S, fs: &FsAccess) -> Option<String>
    where
        S: LogSink + Clone + Send + 'static,
    {
        let bytes = match fs.read_regular_bytes(&self.path, LIMIT_REPORT) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.warn(sink, "agent report not read", error.kind_name());
                return None;
            }
        };
        let text = String::from_utf8(bytes).ok();
        if text.is_none() {
            self.warn(sink, "agent report not read", "not_utf8");
        }
        text
    }

    /// EAC-FR-DMFI: deletes the folder, where there is one.
    pub(super) fn delete<S>(&self, sink: &S, fs: &FsAccess)
    where
        S: LogSink + Clone + Send + 'static,
    {
        let Some(folder) = self.path.parent().filter(|folder| fs.file_info(folder).is_ok()) else {
            return;
        };
        if let Err(error) = fs.delete_path(folder, true) {
            self.warn(sink, "agent report folder not deleted", error.kind_name());
        }
    }

    fn warn<S>(&self, sink: &S, message: &str, cause: &str)
    where
        S: LogSink + Clone + Send + 'static,
    {
        logging::log_warn(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            message,
            log_fields! { "vendor" => self.vendor, "cause" => cause },
        );
    }
}
