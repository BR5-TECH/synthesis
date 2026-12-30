//! `list_drift_checks()` and `read_drift_check(check_id)`.

use tauri::{AppHandle, Runtime};

use super::model::{DriftCheck, DriftChecks, DriftFile, SpecificationRow, SpecificationState};
use super::text::text_hash;
use super::{load_home, run_states, unknown_check};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::settings::project_root;
use crate::factory::FactoryError;
use crate::fs::RootFs;
use crate::logging::LogBuffer;

/// DRF-FR-DMRS: each specification of the project with whether it changed since
/// its last check. Only a file with a last check is read.
fn specifications<R: Runtime>(
    app: &AppHandle<R>,
    root: &RootFs,
    file: &DriftFile,
) -> Vec<SpecificationRow> {
    let state = |path: &str| {
        let Some(last) = file.specifications.get(path) else { return SpecificationState::Never };
        match root.read_text(path) {
            Ok(text) if text_hash(&text) == last.text_hash => SpecificationState::Unchanged,
            _ => SpecificationState::Changed,
        }
    };
    crate::factory::hld::specs::list_specification_links(app, root)
        .into_iter()
        .map(|link| SpecificationRow { state: state(&link.path), path: link.path })
        .collect()
}

/// DRF contract surface: `list_drift_checks()` on the calling thread.
pub fn list_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
) -> Result<DriftChecks, FactoryError> {
    let op = Op::start(app, buffer, "list_drift_checks");
    let run = || {
        let (_, file) = load_home(app)?;
        let state = run_states(app);
        Ok(DriftChecks {
            checks: file
                .checks
                .iter()
                .rev()
                .map(|c| c.summary(c.state(&state), file.known_open(c)))
                .collect(),
            specifications: specifications(app, &project_root(app)?, &file),
        })
    };
    let found = run().map_err(|e| op.refuse(e))?;
    let count = |s| found.specifications.iter().filter(|row| row.state == s).count();
    op.done(crate::log_fields! {
        "checks" => found.checks.len(),
        "specifications" => found.specifications.len(),
        "never" => count(SpecificationState::Never),
        "changed" => count(SpecificationState::Changed),
    });
    Ok(found)
}

/// DRF contract surface: `read_drift_check(check_id)` on the calling thread.
pub fn read_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    check_id: &str,
) -> Result<DriftCheck, FactoryError> {
    let op = Op::start(app, buffer, "read_drift_check");
    let run = || {
        let (_, file) = load_home(app)?;
        let check = file.check(check_id).ok_or_else(unknown_check)?;
        Ok(check.view(check.state(run_states(app)), file.known_open(check)))
    };
    let found: DriftCheck = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "check_id" => check_id,
        "parts" => found.parts.len(),
        "differences" => found.differences.len(),
    });
    Ok(found)
}
