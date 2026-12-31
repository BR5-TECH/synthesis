//! The interrupts that a remote agent waits on, for each agent and discussion,
//! in the machine store of the repository (RAC-FR-KNCT).

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::fs::{FsError, RootFs};

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Waiting {
    /// Put to the author: the next comment answers them.
    pub asked: Vec<String>,
    /// Not put to the author: the next run cancels them.
    pub unasked: Vec<String>,
}

fn path(thread: &str) -> String {
    let digest = Sha256::digest(thread.as_bytes());
    let hex: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!("remote_agents/interrupts/{hex}.json")
}

/// What waits now. A record that does not read holds nothing.
pub(super) fn load(store: &RootFs, thread: &str) -> Waiting {
    store
        .read_text(path(thread))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Keep this in place of the earlier record. Nothing removes the record.
pub(super) fn save(store: &RootFs, thread: &str, waiting: &Waiting) -> Result<(), String> {
    if *waiting == Waiting::default() {
        return match store.delete_under(store.path(), path(thread), false) {
            Ok(()) | Err(FsError::NotFound { .. }) => Ok(()),
            Err(error) => Err(error.to_string()),
        };
    }
    let text = serde_json::to_string(waiting).map_err(|e| e.to_string())?;
    store.write_text_atomic(path(thread), &text).map_err(|e| e.to_string())
}
