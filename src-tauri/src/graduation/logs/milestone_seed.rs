//! GXD-FR-XEFV: the milestone seed of a dispatch, read from the run's own
//! activity stream.

use super::read::{read_page, GraduationLogPassScope, PageRequest};
use super::{paths_for, store_fs_of, GraduationLogProducer, GraduationLogStream};
use crate::graduation::GraduationRun;
use crate::tools::milestone_tool::{state_of_snapshot, MilestoneState};

/// GXD-FR-XEFV: the milestone state of the newest `milestone` record of the
/// turn's phase and pass, or `None` where there is no such record or it does
/// not read as a snapshot. A read that fails gives `None` too: the seed is a
/// convenience of the turn and never a precondition of it.
pub fn milestone_seed<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    producer: GraduationLogProducer,
) -> Option<MilestoneState> {
    let fs = store_fs_of(app)?;
    let paths = paths_for(app, &run.id).ok()?;
    // The record of the run on disk holds the newest log indexes.
    let stored = crate::graduation::runs::load_run(app, &run.id).ok()?;
    let page = read_page(
        &fs,
        &paths,
        &stored.logs,
        PageRequest {
            run_id: &run.id,
            phase_id: producer.phase_id(None).as_str(),
            scope: &GraduationLogPassScope::Pass { pass: run.pass() },
            stream: GraduationLogStream::Activity,
            cursor: None,
            limit: Some(1),
            query: None,
            kinds: Some(vec!["milestone".to_string()]),
        },
    )
    .ok()?;
    let newest = page.entries.last()?;
    let summary = newest.record.get("summary")?.as_str()?;
    state_of_snapshot(summary)
}
