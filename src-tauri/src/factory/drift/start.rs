//! DRF-FR-KYLE to DRF-FR-VGRB: `start_drift_check(request, continues, cause)`.

use tauri::{AppHandle, Runtime};

use super::model::{
    Area, Cause, CheckState, DriftCheckSummary, DriftFile, KnownOpen, StoredCheck, MAX_REQUEST,
};
use super::planning::LivePlanTurns;
use super::progress::parts_left;
use super::{
    home, load, run_states, unknown_check, update, ERR_AGENT_UNAVAILABLE, ERR_NOTHING_LEFT,
    ERR_REQUEST_INVALID,
};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::settings::{project_root, read_record};
use crate::factory::FactoryError;
use crate::fs::RootFs;
use crate::graduation::GraduationRunState;
use crate::implementation_agents::{resolver, AgentRole, StartStep};
use crate::logging::LogBuffer;

/// DRF-FR-WQHM: an HLD file that Git ignores does not reach an agent that reads
/// a pushed branch.
pub const CAUSE_HLD_IGNORED: &str = "hld_ignored";

/// DRF-FR-SZBL: the default agent asked for a run that does its own work.
pub const ERR_OWN_WORK: &str = "own_work";

pub(super) fn new_check_id() -> String {
    format!("dc{:x}", crate::stamp::unique_nanos())
}

/// DRF-FR-VGRB: `agent_unavailable`. The `key` of the error is the cause.
fn unavailable(cause: &str) -> FactoryError {
    FactoryError {
        key: Some(cause.to_string()),
        ..FactoryError::new(
            ERR_AGENT_UNAVAILABLE,
            "The agent of the drift check cannot start. Look at Settings → Runs → Implementation.",
        )
    }
}

/// DRF-FR-WQHM: whether an HLD file of the project is one that Git ignores and does not
/// track.
pub(crate) fn hld_is_ignored(root: &RootFs) -> bool {
    let Ok(record) = read_record(root) else { return false };
    let Ok(repo) = crate::changes::open_repo(root.path()) else { return false };
    let index = repo.index().ok();
    let offset = repo
        .workdir()
        .map(crate::changes::canonicalize_lenient)
        .and_then(|top| {
            let here = crate::changes::canonicalize_lenient(root.path());
            here.strip_prefix(top).ok().map(std::path::Path::to_path_buf)
        })
        .unwrap_or_default();
    crate::factory::hld::index::hld_paths(root, &record).iter().any(|path| {
        let path = offset.join(path);
        let tracked = index.as_ref().is_some_and(|index| index.get_path(&path, 0).is_some());
        !tracked && repo.is_path_ignored(&path).unwrap_or(false)
    })
}

/// DRF-FR-VGRB, AIC-FR-HOCA: the agent of the stage `drift_check` can start.
/// Which agent it is makes no difference here: its adapter answers.
pub fn require_agent<R: Runtime>(
    app: &AppHandle<R>,
    project_key: &str,
    root: &RootFs,
) -> Result<(), FactoryError> {
    let role = AgentRole::DriftCheck;
    let agent = resolver::agent_to_check(app, project_key, role)
        .map_err(|failure| unavailable(&failure.code))?;
    if agent.reads_pushed_code() && hld_is_ignored(root) {
        return Err(unavailable(CAUSE_HLD_IGNORED));
    }
    for step in [StartStep::Configuration, StartStep::Machine] {
        agent.check_start(role, step).map_err(|cause| unavailable(&cause))?;
    }
    Ok(())
}

/// DRF-FR-KYLE, DRF-FR-IPTN: the request of the new check: the one given, or the
/// one of the check that it continues.
fn request_of(
    given: Option<String>,
    earlier: Option<&StoredCheck>,
) -> Result<String, FactoryError> {
    let given = given.map(|text| text.trim().to_string()).filter(|text| !text.is_empty());
    let request = given.or_else(|| earlier.map(|check| check.request.clone())).unwrap_or_default();
    if request.is_empty() || request.chars().count() > MAX_REQUEST {
        return Err(FactoryError::new(
            ERR_REQUEST_INVALID,
            "The request of a drift check has 1 to 4000 characters.",
        ));
    }
    Ok(request)
}

/// The new check, with the parts of the one that it continues.
fn compose(
    file: &DriftFile,
    request: Option<String>,
    continues: Option<&str>,
    cause: Cause,
    run_state: impl Fn(&str) -> Option<GraduationRunState>,
    exists: impl Fn(&str) -> bool,
) -> Result<StoredCheck, FactoryError> {
    let earlier = continues.map(|id| file.check(id).ok_or_else(unknown_check)).transpose()?;
    let request = request_of(request, earlier)?;
    let nothing_left =
        || FactoryError::new(ERR_NOTHING_LEFT, "The earlier check has no part to continue.");
    let parts = match earlier {
        None => Vec::new(),
        Some(check) => {
            // A check that goes on works on its parts itself.
            if check.state(run_state).goes_on() {
                return Err(nothing_left());
            }
            let left = parts_left(check, exists);
            if left.is_empty() {
                return Err(nothing_left());
            }
            left
        }
    };
    let area = earlier.map(|check| check.area).unwrap_or_default();
    // DRF-FR-SZBL: the agent goes on with its own comparison in its own turn.
    if area == Area::Design && cause == Cause::Agent {
        let message = "That check compares the documents, which is your own work. Go on with it in this turn: compare the parts that are left, and call `report_drift` with its id.";
        return Err(FactoryError::new(ERR_OWN_WORK, message));
    }
    Ok(StoredCheck {
        area,
        continues: continues.map(str::to_string),
        scoped: earlier.is_some(),
        parts,
        ..StoredCheck::of_design(request, cause)
    })
}

/// DRF-FR-KYLE: `start_drift_check(request, continues, cause)` on the calling
/// thread. It makes the check, enqueues its run, and offers the project a
/// dispatch.
pub fn start_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    request: Option<String>,
    continues: Option<String>,
    cause: Cause,
) -> Result<DriftCheckSummary, FactoryError> {
    let op = Op::start(app, buffer, "start_drift_check");
    let run = || {
        let root = project_root(app)?;
        let home = home(app)?;
        let states = run_states(app);
        let mut check = compose(
            &load(&home)?,
            request,
            continues.as_deref().map(str::trim).filter(|id| !id.is_empty()),
            cause,
            states,
            |path| root.file_info(path).is_ok(),
        )?;
        if check.area == Area::Design {
            return super::report::start_next(app, &home, &LivePlanTurns, check);
        }
        require_agent(app, &home.project_key, &root)?;
        // The run names the check, so the check is stored first. A run that
        // cannot be stored takes its check with it.
        let mut run = crate::graduation::new_drift_run(app, &check.id, &check.request)
            .map_err(|e| FactoryError::passed_on(&e))?;
        check.run_id = Some(run.id.clone());
        update(&home, |file| {
            file.checks.push(check.clone());
            Ok(())
        })?;
        if let Err(e) = crate::graduation::enqueue_drift_run(app, &mut run) {
            update(&home, |file| {
                file.checks.retain(|held| held.id != check.id);
                Ok(())
            })?;
            return Err(FactoryError::passed_on(&e));
        }
        Ok(check)
    };
    let check = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "check_id" => &check.id,
        "run_id" => check.run_id.as_deref().unwrap_or_default(),
        "area" => check.area.as_str(),
        "cause" => check.cause.as_str(),
        "continues" => check.continues.is_some(),
        "parts" => check.parts.len(),
        "request_chars" => check.request.chars().count(),
    });
    super::emit_changed(app, &check.id);
    if check.area == Area::Design {
        // The turn can be over already.
        let (_, file) = super::load_home(app)?;
        let stored = file.check(&check.id).unwrap_or(&check);
        return Ok(stored.summary(stored.state(run_states(app)), KnownOpen::default()));
    }
    crate::graduation::advance_all_queues(app);
    Ok(check.summary(CheckState::Waiting, KnownOpen::default()))
}
