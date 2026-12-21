//! SPL-FR-NCAH: the spend records of a project are one append-only file in
//! the folder of the project in `~/.synthesis`, beside the Factory state,
//! written through `FSA-filesystem-access.md`.

use tauri::{AppHandle, Runtime};

use crate::factory::orchestrator::store::FactoryHome;
use crate::factory::FactoryError;
use crate::project_settings::factory_settings::FactoryLimit;

use super::model::{reached_scopes, spend_of, Spend, SpendRecord, SpendScope};

/// The records of the project, and whether the file could not be read.
#[derive(Debug, Default)]
pub struct Ledger {
    pub records: Vec<SpendRecord>,
    /// The file is there, but it could not be read.
    pub unreadable: bool,
}

impl Ledger {
    /// SPL-FR-TNGS, SPL-FR-HYLY: the spend of a scope. While the file cannot
    /// be read, a scope with a limit counts as reached, so the cost gate
    /// fails closed.
    pub fn spend_of(&self, scope: &SpendScope, limits: &[FactoryLimit]) -> Spend {
        let mut spend = spend_of(&self.records, scope, limits);
        if self.unreadable && spend.limit.is_some() {
            spend.reached = true;
        }
        spend
    }

    /// SPL-FR-HYLY: each scope with a limit that is reached. While the file
    /// cannot be read, that is each scope with a limit.
    pub fn reached_scopes(&self, limits: &[FactoryLimit]) -> Vec<SpendScope> {
        if self.unreadable {
            return limits.iter().map(|l| SpendScope::of_limit(&l.scope)).collect();
        }
        reached_scopes(&self.records, limits)
    }
}

/// SPL-FR-NCAH: every record of the project, in append order. A line that
/// does not read is skipped, so one damaged line never costs the rest. A
/// file that is there and cannot be read is logged and marked unreadable.
pub fn read_ledger<R: Runtime>(app: &AppHandle<R>, home: &FactoryHome) -> Ledger {
    let path = home.spend_path();
    if !home.dir.is_file(&path) {
        return Ledger::default();
    }
    match home.dir.read_text(&path) {
        Ok(text) => Ledger { records: parse(&text), unreadable: false },
        Err(e) => {
            crate::logging::log_warn(
                app,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend],
                "factory spend records not readable; each limit counts as reached",
                crate::log_fields! { "error" => e.kind_name() },
            );
            Ledger { records: Vec::new(), unreadable: true }
        }
    }
}

/// SPL-FR-NCAH: the records of the file, with no log. A file that cannot be
/// read gives no record.
pub fn read_records(home: &FactoryHome) -> Vec<SpendRecord> {
    let path = home.spend_path();
    if !home.dir.is_file(&path) {
        return Vec::new();
    }
    home.dir.read_text(&path).map(|text| parse(&text)).unwrap_or_default()
}

fn parse(text: &str) -> Vec<SpendRecord> {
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
