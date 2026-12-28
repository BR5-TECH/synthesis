//! CFR-FR-CKAE: tell the default agent about new conflicts, in the Dashboard
//! conversation. The agent reads them with its tools and suggests answers.

use crate::log_fields;
use crate::logging::{self, Domain};

/// Start one turn for the conflicts that a join brought.
pub fn wake<R: tauri::Runtime>(app: &tauri::AppHandle<R>, new: usize) {
    logging::log_info(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        "a join brought new conflicts",
        log_fields! { "new" => new },
    );
}
