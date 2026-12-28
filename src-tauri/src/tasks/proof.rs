//! The stored proof of delivery of a task (`DRS-task-storage.md`
//! DRS-FR-SIMY, `POD-proof-of-delivery.md` POD-FR-YQXC).
//!
//! The page and its record stand directly in the folder of the task, beside
//! `files/`, so the proof never makes a task inconsistent and a delete of the
//! task removes it. The write is an act of the host and no edit of the author:
//! it is allowed while a run holds the task, and it changes no byte of the
//! record, the prompt, or the images.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{task_dir, task_locations, with_task_lock};
use crate::fs;

/// The page of the stored proof, inside the folder of a task.
pub const PROOF_PAGE_FILE: &str = "proof.html";
/// The record of the stored proof, inside the folder of a task.
pub const PROOF_RECORD_FILE: &str = "proof.toml";

/// The most bytes a read takes of a stored file. POD sets no size, so the
/// bound is a guard of the host's memory alone.
pub const PROOF_READ_LIMIT: u64 = 256 * 1024 * 1024;

/// POD contract surface `StoredProofRecord`: `proof.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredProofRecord {
    pub run_id: String,
    pub run_name: String,
    /// RFC 3339 UTC: the time of creation of the run.
    pub run_created_at: String,
    /// The OpenSpec change, for an apply run alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
    /// RFC 3339 UTC.
    pub saved_at: String,
}

/// The stored proof of one task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredProof {
    pub record: StoredProofRecord,
    pub page: Vec<u8>,
}

/// DRS-FR-SIMY: store `page` as the proof of the task `id`, in place of the
/// one it holds. A record that cannot be written leaves the stored proof as it
/// was. A task that is not in the project is the "not found" of the module and
/// creates nothing.
pub fn write_stored_proof(
    root: &fs::RootFs,
    id: &str,
    page: &[u8],
    record: &StoredProofRecord,
) -> Result<(), String> {
    let text = toml::to_string(record).map_err(|e| e.to_string())?;
    with_task_lock(id, || {
        let dir = task_dir(root, id)?;
        let store = root.synthesis_root();
        let page_path = dir.join(PROOF_PAGE_FILE);
        let before = read_file(&store, &page_path);
        store.write_bytes_atomic(&page_path, page).map_err(|e| {
            warn("stored proof page could not be written", id, e.kind_name());
            e.to_string()
        })?;
        if let Err(error) = store.write_text_atomic(dir.join(PROOF_RECORD_FILE), &text) {
            warn("stored proof record could not be written", id, error.kind_name());
            // The old record stands, so the old page goes back beside it.
            let restored = match before {
                Some(bytes) => store.write_bytes_atomic(&page_path, &bytes),
                None => store.access().delete_path(&page_path, false),
            };
            if let Err(error) = restored {
                warn("stored proof page could not be put back", id, error.kind_name());
            }
            return Err(error.to_string());
        }
        Ok(())
    })
}

/// The record of the stored proof of the task `id`, or `None` where the task
/// holds no whole proof.
pub fn read_stored_proof_record(root: &fs::RootFs, id: &str) -> Option<StoredProofRecord> {
    let dir = task_dir(root, id).ok()?;
    record_in(&root.synthesis_root(), id, &dir)
}

/// The stored proof of the task `id`: its record and its page.
pub fn read_stored_proof(root: &fs::RootFs, id: &str) -> Option<StoredProof> {
    let dir = task_dir(root, id).ok()?;
    let store = root.synthesis_root();
    let record = record_in(&store, id, &dir)?;
    let page = read_file(&store, &dir.join(PROOF_PAGE_FILE));
    if page.is_none() {
        warn("stored proof page could not be read", id, "unreadable");
    }
    let page = page?;
    Some(StoredProof { record, page })
}

/// Every task of the project that holds a stored proof, with its record.
pub fn find_stored_proofs(root: &fs::RootFs) -> Vec<(String, StoredProofRecord)> {
    let store = root.synthesis_root();
    task_locations(root)
        .into_iter()
        .filter_map(|(id, dir)| record_in(&store, &id, &dir).map(|record| (id, record)))
        .collect()
}

/// The record in the folder `dir` of the task `id`, where the page stands
/// beside it.
fn record_in(store: &fs::RootFs, id: &str, dir: &Path) -> Option<StoredProofRecord> {
    // A task with no page holds no proof, which is no fault.
    let page = store.file_info(dir.join(PROOF_PAGE_FILE)).ok()?;
    let record: Option<StoredProofRecord> = (page.kind == fs::EntryKind::File)
        .then(|| read_file(store, &dir.join(PROOF_RECORD_FILE)))
        .flatten()
        .and_then(|text| toml::from_str(std::str::from_utf8(&text).ok()?).ok());
    if record.is_none() {
        warn("stored proof could not be read", id, "unreadable");
    }
    record
}

/// One record of a stored proof that could not be read or written. It names
/// the task and the kind of the fault, never a path or text of the page.
fn warn(message: &str, id: &str, cause: &str) {
    crate::logging::log_warn(
        &crate::logging::Unpublished,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        message,
        crate::log_fields! { "task_id" => id.to_string(), "cause" => cause.to_string() },
    );
}

/// The bytes of a regular file. The task folder can hold content of another
/// machine, so a link or a special file is not read.
fn read_file(store: &fs::RootFs, path: &Path) -> Option<Vec<u8>> {
    store.access().read_regular_bytes(path, PROOF_READ_LIMIT).ok()
}

#[cfg(test)]
mod tests;
