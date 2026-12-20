//! SPL-FR-NCAH: the spend records of a project are one append-only file in
//! the folder of the project in `~/.synthesis`, beside the Factory state,
//! written through `FSA-filesystem-access.md`.

use crate::factory::orchestrator::store::FactoryHome;
use crate::factory::FactoryError;

use super::model::SpendRecord;

/// SPL-FR-NCAH: every record of the project, in append order. A line that
/// does not read is skipped, so one damaged line never costs the rest.
pub fn read_records(home: &FactoryHome) -> Vec<SpendRecord> {
    let path = home.spend_path();
    if !home.dir.is_file(&path) {
        return Vec::new();
    }
    let Ok(text) = home.dir.read_text(&path) else { return Vec::new() };
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<SpendRecord>(l).ok())
        .collect()
}

/// SPL-FR-NCAH: append one record in a single write.
pub fn append(home: &FactoryHome, record: &SpendRecord) -> Result<(), FactoryError> {
    let line = serde_json::to_string(record).map_err(|_| FactoryError::state_unavailable())?;
    home.dir.append_lines(home.spend_path(), &[line]).map_err(|_| FactoryError::state_unavailable())
}
