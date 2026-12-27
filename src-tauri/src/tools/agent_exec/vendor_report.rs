//! The report file that a CLI writes about its own turn (EAC-FR-ISRB,
//! EAC-FR-DMFI). It carries the usage and the failure message of a CLI whose
//! output holds neither, and it never carries an answer.

use std::path::Path;

use super::*;

/// EAC-FR-ISRB: the most bytes of a report that are read.
const LIMIT_REPORT: u64 = 4 * 1024 * 1024;

/// The text of the report `file`, relative to the session-state directory
/// `state`, or `None` where the launch has none that can be read. Its folder is
/// deleted in each case. No content of the report reaches a record.
pub(super) fn take<S>(
    sink: &S,
    fs: &FsAccess,
    vendor: &str,
    state: Option<&Path>,
    file: Option<&str>,
) -> Option<String>
where
    S: LogSink + Clone + Send + 'static,
{
    let path = state?.join(file?);
    let warn = |message: &str, cause: String| {
        logging::log_warn(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            message,
            log_fields! { "vendor" => vendor, "cause" => cause },
        );
    };
    let text = match fs.read_regular_bytes(&path, LIMIT_REPORT).map(String::from_utf8) {
        Ok(Ok(text)) => Some(text),
        Ok(Err(_)) => {
            warn("agent report not read", "not_utf8".to_string());
            None
        }
        Err(error) => {
            warn("agent report not read", error.kind_name().to_string());
            None
        }
    };
    if let Some(folder) = path.parent().filter(|folder| fs.file_info(folder).is_ok()) {
        if let Err(error) = fs.delete_path(folder, true) {
            warn("agent report folder not deleted", error.kind_name().to_string());
        }
    }
    text
}
