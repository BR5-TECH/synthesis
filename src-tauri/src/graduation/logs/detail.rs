//! The detail of the calls of a run: what each one ran and what came back
//! (`GRS-graduation-run-log-storage.md` GRS-FR-XSRH, GRS-FR-VSYG,
//! GRS-FR-XLMB).
//!
//! It stands in a file of its own, `detail.jsonl`, so that no read of a page
//! carries it. It is not part of the mandatory record: a detail that cannot be
//! written stops nothing, and the record of its call says so.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::fs::{FsAccess, FsError};
use crate::tools::agent_exec::descriptor::call::CallDetail;

use super::records::DetailRef;
use super::writer::LogPaths;

/// Two appends that measure the file at the same time would name one place.
static APPEND: Mutex<()> = Mutex::new(());

/// GRS contract surface: one line of `detail.jsonl`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct DetailRecord {
    record_id: String,
    #[serde(flatten)]
    detail: CallDetail,
}

/// GRS-FR-XSRH: append one detail, and answer where it stands.
pub fn append(
    fs: &FsAccess,
    paths: &LogPaths,
    record_id: &str,
    detail: &CallDetail,
) -> Result<DetailRef, FsError> {
    let record = DetailRecord { record_id: record_id.to_string(), detail: detail.clone() };
    // A struct of strings, integers and lists always serializes.
    let line = serde_json::to_string(&record).unwrap_or_default();
    let path = paths.detail();
    let _one_at_a_time = APPEND.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let offset = match fs.file_info(&path) {
        Ok(info) => info.size,
        Err(FsError::NotFound { .. }) => 0,
        Err(error) => return Err(error),
    };
    let length = line.len() as u64;
    fs.append_lines(&path, &[line])?;
    Ok(DetailRef::Kept { offset, length })
}

/// GRS-FR-XLMB: the detail that `at` names, or `None` where the file no longer
/// gives the one of `record_id` there.
pub fn read(fs: &FsAccess, paths: &LogPaths, record_id: &str, at: DetailRef) -> Option<CallDetail> {
    let DetailRef::Kept { offset, length } = at else { return None };
    let bytes = fs.read_range(paths.detail(), offset, length).ok()?;
    let record: DetailRecord = serde_json::from_slice(&bytes).ok()?;
    (record.record_id == record_id).then_some(record.detail)
}
