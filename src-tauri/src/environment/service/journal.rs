//! The log of the service in a file (`RNV-remote-environments.md`,
//! "Non-functional requirements"). The buffer of the application ends with the
//! process, and the author can want to know why it ended.

use std::io::Write as _;
use std::sync::Mutex;

use tauri::Listener;

use super::home::Home;
use crate::logging::{Cursor, LogFilter, BUFFER, LOG_RECORDS_APPENDED};
use crate::runtime::AppHandle;

pub const FILE: &str = "service.log";
/// This log and the one before it hold at most 10 MiB.
const LIMIT: u64 = 5 * 1024 * 1024;
const AT_ONCE: usize = 1000;

/// Write each record of the application to the file, one line of JSON each.
pub fn keep(app: &AppHandle, home: &Home) {
    let path = home.path().join(FILE);
    let last = Mutex::new(0u64);
    app.listen_any(LOG_RECORDS_APPENDED, move |_| {
        let mut last = last.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let page = BUFFER.query(&LogFilter::default(), Some(Cursor::After(*last)), AT_ONCE);
        let Ok(page) = page else { return };
        let Some(newest) = page.records.last() else { return };
        *last = newest.sequence;
        crate::fs::turn_log(&path, LIMIT);
        // A full disk stops no work.
        if let Ok(mut file) = crate::fs::append_file(&path) {
            for record in &page.records {
                let line = serde_json::to_string(record).unwrap_or_default();
                let _ = writeln!(file, "{line}");
            }
        }
    });
}
