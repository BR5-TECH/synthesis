//! The commands of the agent notes and the follow-ups of a run
//! (`RNF-run-notes-and-follow-ups.md` RNF-FR-SNBO, RNF-FR-QDWK, RNF-FR-DWOT,
//! RNF-FR-OBWT, RNF-FR-GWOJ, RNF-FR-ALUP, RNF-FR-BTXR).

use super::run_notes::{self, Accepted};
use super::*;

/// RNF-FR-SNBO: acknowledge one note of a run agent. Accepted in every run
/// state (RNF-FR-BTXR).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn acknowledge_agent_note<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    note_id: String,
) -> Result<GraduationRun, String> {
    run_notes::acknowledge_note_impl(&app, &run_id, &note_id)
}

/// RNF-FR-QDWK: make one task from a note of a run agent. Accepted in every
/// run state (RNF-FR-BTXR).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn create_note_task<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    note_id: String,
) -> Result<GraduationRun, String> {
    run_notes::create_note_task_impl(
        &app,
        &run_id,
        &note_id,
        |note| {
            let name = run_notes::note_task_name(&note.text);
            // RNF-FR-YTJE: the task follows the run of the note.
            create_entry_task(&app, &run_id, name, &note.text, Some(&run_id))
        },
        |made| discard_entry_task(&app, &made.task_id),
    )
}

/// RNF-FR-DWOT, DIB-FR-EEKX: the body of `decide_follow_up`.
pub(crate) fn decide_follow_up_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    follow_up_id: &str,
    decision: FollowUpDecision,
) -> Result<GraduationRun, String> {
    run_notes::decide_follow_up_impl(
        app,
        run_id,
        follow_up_id,
        decision,
        |follow_up| create_entry_task(app, run_id, &follow_up.title, &follow_up.description, None),
        |accepted| discard_entry_task(app, &accepted.task_id),
    )
}

/// RNF-FR-OBWT, RNF-FR-YTJE, RNF-FR-GWOJ, RNF-FR-VCXB: the task of one entry
/// of the run `run_id`, and its task where the run has a feature.
fn create_entry_task<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    name: &str,
    prompt: &str,
    follows_run_id: Option<&str>,
) -> Result<Accepted, String> {
    let task_id = write_entry_task(app, name, prompt, follows_run_id)?;
    let effects = &crate::factory::orchestrator::effects::LiveEffects;
    let task_feature_id = record_task(app, effects, run_id, &task_id);
    Ok(Accepted { task_id, task_feature_id })
}

/// RNF-FR-OBWT / RNF-FR-ALUP: one task in the root of the tasks folder. A
/// task that cannot take its prompt is taken back, and the command is refused.
fn write_entry_task<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    name: &str,
    prompt: &str,
    follows_run_id: Option<&str>,
) -> Result<String, String> {
    let root = crate::git::write_guard::off_main::synthesis_root(app)?;
    let created = crate::tasks::create_task_following(&root, Some(name), None, follows_run_id)?;
    let id = created.task.id.clone();
    if let Err(error) = crate::tasks::save_task_file_impl(&root, &id, &created.file, prompt) {
        if let Ok(store) = crate::git::write_guard::off_main::project_store(app) {
            let _ = crate::tasks::delete_task_impl(&root, &store, &id);
        }
        return Err(error);
    }
    crate::tasks::git_storage::ensure_private_ignored(&root);
    crate::tasks::announce(app, crate::tasks::TaskChange::to(&id, vec![created.file]));
    crate::synthesis_store::state::share_task(app, &id);
    Ok(id)
}

/// RNF-FR-ALUP: the task of an entry that could not record it is
/// taken back, so a retry makes no second task. A task that cannot be taken
/// back is logged.
fn discard_entry_task<R: tauri::Runtime>(app: &tauri::AppHandle<R>, task_id: &str) {
    let removed = crate::git::write_guard::off_main::synthesis_root(app).and_then(|root| {
        let store = crate::git::write_guard::off_main::project_store(app)?;
        crate::tasks::delete_task_impl(&root, &store, task_id)
    });
    if removed.is_err() {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation could not take back the task of a run entry",
            log_fields! { "task_id" => task_id },
        );
    }
}

/// RNF-FR-GWOJ / RNF-FR-ALUP: where the run belongs to a Factory item under a
/// feature, the task is also an unpublished task of that feature.
/// A record that fails keeps the task, and logs one `WARN` record.
pub(crate) fn record_task<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    effects: &dyn crate::factory::orchestrator::effects::FactoryEffects<R>,
    run_id: &str,
    task_id: &str,
) -> Option<String> {
    // A run that the Factory state does not name is no Factory run, and the
    // plan is not read for it.
    let in_factory = crate::factory::orchestrator::store::home(app)
        .and_then(|home| crate::factory::orchestrator::store::load(&home))
        .is_ok_and(|store| store.item_of_run(run_id).is_some());
    if !in_factory {
        return None;
    }
    let snapshot = match crate::factory::orchestrator::snapshot::Snapshot::take(app, effects) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            // RNF-FR-ALUP: the task stays, and the reason the task
            // was not looked up is logged.
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "graduation task of a run entry is no task",
                log_fields! {
                    "run_id" => run_id,
                    "task_id" => task_id,
                    "cause" => "factory_state_unreadable",
                    "error" => format!("{error:?}"),
                },
            );
            return None;
        }
    };
    let item_id = snapshot.store.item_of_run(run_id)?.to_string();
    let parent = snapshot.plan.item(&item_id)?.parent_id.clone()?;
    let is_feature = snapshot
        .plan
        .item(&parent)
        .is_some_and(|item| item.kind == crate::flow_validation::model::Kind::Feature);
    if !is_feature {
        return None;
    }
    match crate::factory::orchestrator::ops_publish::record_unpublished_task(
        app, &BUFFER, effects, &parent, task_id,
    ) {
        Ok(()) => Some(parent),
        Err(error) => {
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "graduation task of a run entry is no task",
                log_fields! {
                    "run_id" => run_id,
                    "task_id" => task_id,
                    "error" => format!("{error:?}"),
                },
            );
            None
        }
    }
}
