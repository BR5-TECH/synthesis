//! FBR-FR-CJCH, FBR-FR-NHUT, FBR-FR-DFFE, FOR-FR-FHCP: the journal of the
//! changes of status. It is one append-only file in the folder of the project
//! in `~/.synthesis`. The Factory state keeps the statuses of the last
//! computation, so a restart loses no change and adds none.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use crate::factory::orchestrator::model::ItemStatus;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::store::{update, FactoryHome};
use crate::factory::FactoryError;
use crate::logging::{log_warn, Domain, LogBuffer};

/// FBR-FR-DFFE: how many records a journal keeps when a project opens.
pub const MAX_RECORDS: usize = 5000;

/// The statuses of one computation, by item id.
pub type Statuses = BTreeMap<String, ItemStatus>;

/// FBR-FR-CJCH: one change of status.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalRecord {
    pub at: String,
    pub item_id: String,
    /// `None` for an item that entered the plan (FBR-FR-NHUT).
    #[serde(default)]
    pub before: Option<ItemStatus>,
    pub after: ItemStatus,
}

/// FBR-FR-CJCH: the changes from `before` to `now`. An item that left the plan
/// makes no record.
pub fn changes(before: &Statuses, now: &Statuses, at: &str) -> Vec<JournalRecord> {
    now.iter()
        .filter(|(id, status)| before.get(*id) != Some(status))
        .map(|(id, status)| JournalRecord {
            at: at.to_string(),
            item_id: id.clone(),
            before: before.get(id).copied(),
            after: *status,
        })
        .collect()
}

fn parse(text: &str) -> Vec<JournalRecord> {
    text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn lines_of(records: &[JournalRecord]) -> Vec<String> {
    records.iter().filter_map(|r| serde_json::to_string(r).ok()).collect()
}

/// FBR-FR-DFFE, FBR-FR-UENR: every record in append order. A line that cannot
/// be read is skipped. A file that is there and cannot be read is an error.
pub fn read(home: &FactoryHome) -> Result<Vec<JournalRecord>, FactoryError> {
    let path = home.journal_path();
    if !home.dir.is_file(&path) {
        return Ok(Vec::new());
    }
    let text = home.dir.read_text(&path).map_err(|_| FactoryError::state_unavailable())?;
    Ok(parse(&text))
}

/// FOR-FR-FHCP: write the changes since the last computation. The statuses are
/// stored after the records, so a journal that cannot be written loses no
/// change: the next computation tries again.
pub fn note<R: Runtime>(app: &AppHandle<R>, buffer: &'static LogBuffer, snapshot: &Snapshot) {
    let now: Statuses = snapshot.view.items.iter().map(|i| (i.item_id.clone(), i.status)).collect();
    if snapshot.store.last_statuses.as_ref() == Some(&now) {
        return;
    }
    let home = &snapshot.home;
    let written = update(home, |state| {
        // FBR-FR-NHUT: the first computation has nothing to compare with.
        if let Some(before) = &state.last_statuses {
            let records = changes(before, &now, &crate::notes::now_rfc3339());
            if !records.is_empty() {
                home.dir
                    .append_lines(home.journal_path(), &lines_of(&records))
                    .map_err(|_| FactoryError::state_unavailable())?;
            }
        }
        state.last_statuses = Some(now.clone());
        Ok(())
    });
    if let Err(e) = written {
        log_warn(
            app,
            buffer,
            &[Domain::Backend],
            "factory journal not written",
            crate::log_fields! { "code" => &e.code },
        );
    }
}

/// FBR-FR-DFFE: keep the newest records of a journal that is too long.
pub fn trim(home: &FactoryHome) -> Result<(), FactoryError> {
    let records = read(home)?;
    if records.len() <= MAX_RECORDS {
        return Ok(());
    }
    let mut text = lines_of(&records[records.len() - MAX_RECORDS..]).join("\n");
    text.push('\n');
    home.dir
        .write_text_atomic(home.journal_path(), &text)
        .map_err(|_| FactoryError::state_unavailable())
}
