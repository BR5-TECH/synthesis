//! The commands of `EXP-executor-pool.md` ("Contract surface").

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use super::fleet::{ExecutorState, ExecutorView, Fleet};
use super::{hold, log_executor, offer_all, shown};
use crate::compute::ledger::Placement;
use crate::compute::registry::ProviderView;
use crate::compute::{ComputeError, ERR_STORE};
use crate::graduation::*;
use crate::project::ProjectState;
use crate::project_scope::ProjectStores;
use crate::project_settings::executor_pool::{
    check_pool, codex_login_folder, uses_devcontainer, write_executor_pool_to, ExecutorPool,
    ImageDelivery,
};

pub const ERR_EXECUTOR_NOT_ELIGIBLE: &str = "executor_not_eligible";
pub const ERR_EXECUTOR_FULL: &str = "executor_full";

/// EXP-FR-LOAD: what the Execution section shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutorPoolState {
    pub pool: ExecutorPool,
    pub executors: Vec<ExecutorView>,
    /// The providers that the pool does not hold.
    pub available: Vec<ProviderView>,
    /// The providers of the pool that make virtual machines (RXU-FR-BACP).
    pub vm_providers: Vec<ProviderView>,
    pub devcontainer: bool,
    pub codex_login_folder: bool,
}

fn state_of<R: Runtime>(
    app: &AppHandle<R>,
    project: &ProjectState,
) -> Result<ExecutorPoolState, String> {
    let root = project.require_root()?;
    let fleet = Fleet::read(app).ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    // As the settings have them, and not with the size of this project.
    let (held, outside): (Vec<_>, Vec<_>) = Fleet::providers(app, &fleet.manager)
        .into_iter()
        .partition(|provider| fleet.pool.holds(Some(&provider.id)));
    let view = |provider| fleet.manager.registry.view(provider);
    Ok(ExecutorPoolState {
        executors: fleet.views(),
        available: outside.into_iter().map(view).collect(),
        vm_providers: held.into_iter().filter(|p| p.kind.provisions()).map(view).collect(),
        devcontainer: uses_devcontainer(&root),
        codex_login_folder: codex_login_folder(app, &fleet.project_key),
        pool: fleet.pool,
    })
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_executor_pool<R: Runtime>(
    app: AppHandle<R>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<ExecutorPoolState, String> {
    state_of(&app, &project)
}

/// EXP-FR-SAVE, EXP-FR-EDIT.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_executor_pool<R: Runtime>(
    pool: ExecutorPool,
    app: AppHandle<R>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<ExecutorPoolState, String> {
    let root = project.require_root()?;
    let project_key = project.slot_key();
    let manager = crate::compute::commands::manager(&app)
        .ok_or_else(|| ComputeError::new(ERR_STORE, "The settings are not available.").wire())?;
    let providers = Fleet::providers(&app, &manager);
    let login_folder = codex_login_folder(&app, &project_key);
    let saved = check_pool(&pool, &providers, uses_devcontainer(&root), login_folder)
        .and_then(|()| {
            write_executor_pool_to(&root, &pool).map_err(|e| ComputeError::new(ERR_STORE, e))
        })
        .map_err(|error| error.wire());
    logging::log_info(
        &app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "executor pool save",
        log_fields! {
            "executors" => pool.executors.len() as i64,
            "ships" => pool.image_delivery == ImageDelivery::Ship,
            "saved" => saved.is_ok(),
        },
    );
    saved?;
    // EXP-FR-REFS: the author looked at the pool, so each refusal gets a try.
    manager.aside.forget_refusals(&project_key);
    crate::compute::commands::announce(&app);
    offer_all(&app);
    state_of(&app, &project)
}

/// EXP-FR-MOVE.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn move_graduation_run<R: Runtime>(
    app: AppHandle<R>,
    run_id: String,
    executor: Option<String>,
) -> Result<GraduationRun, String> {
    let run = move_run(&app, &run_id, executor.as_deref())?;
    crate::compute::commands::announce(&app);
    if run.state != GraduationRunState::Interrupted {
        events::announce_run(&app, &run);
        return Ok(run);
    }
    continue_graduation_run(app, run_id, Default::default()).map_err(|refusal| refusal.to_string())
}

fn move_run<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    executor: Option<&str>,
) -> Result<GraduationRun, String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    let mut run = runs::load_run(app, run_id)?;
    let looping = state.as_ref().is_some_and(|state| state.is_looping(run_id));
    let movable = matches!(
        run.state,
        GraduationRunState::Interrupted
            | GraduationRunState::Blocked
            | GraduationRunState::AwaitingAuthor
    ) && !run.is_pr_summary();
    if !movable || looping {
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()));
    }
    let _held = hold();
    let fleet = Fleet::read(app).ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    let queue_key = run.queue_key();
    let sentence = |message: Option<String>| message.unwrap_or_default();
    if !fleet.pool.holds(executor) {
        return Err(format!("{ERR_EXECUTOR_NOT_ELIGIBLE}: This executor is not in the pool."));
    }
    match fleet.state(executor, Some(&queue_key)) {
        (ExecutorState::Ready, _) => {}
        (ExecutorState::Full, _) => {
            return Err(format!("{ERR_EXECUTOR_FULL}: This executor has no room for one more run."))
        }
        (_, cause) => {
            let message = cause.map(|(_, message)| message);
            return Err(format!("{ERR_EXECUTOR_NOT_ELIGIBLE}: {}", sentence(message)));
        }
    }
    let placement = Placement {
        project_key: fleet.project_key.clone(),
        queue_key,
        provider_id: executor.map(str::to_string),
        stopped: None,
    };
    fleet.manager.ledger.place(placement).map_err(|error| error.wire())?;
    shown().insert(run.id.clone(), fleet.shown(executor));
    log_executor(app, "executor chosen by the author", &run.id, executor, "ok");
    super::overlay(&mut run);
    runs::save_run(app, &mut run)?;
    Ok(run)
}
