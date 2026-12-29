//! The commands of the agent notes and the follow-ups of a run
//! (`RNF-run-notes-and-follow-ups.md` RNF-FR-SNBO, RNF-FR-QDWK, RNF-FR-DWOT,
//! RNF-FR-OBWT, RNF-FR-GWOJ, RNF-FR-ALUP, RNF-FR-BTXR).

use super::run_notes::{self, Accepted};
use super::*;
use crate::factory::orchestrator::effects::{FactoryEffects, LiveEffects};
use crate::factory::orchestrator::ops_go_tasks;
use crate::factory::orchestrator::ops_publish::record_unpublished_task_after;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::FactoryError;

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
            create_entry_task(&app, &LiveEffects, &run_id, name, &note.text, Some(&run_id))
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
    revision: Option<u32>,
) -> Result<GraduationRun, String> {
    decide_follow_up_with(app, &LiveEffects, run_id, follow_up_id, decision, revision)
}

/// The same, with the seam of the Factory.
pub(crate) fn decide_follow_up_with<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    run_id: &str,
    follow_up_id: &str,
    decision: FollowUpDecision,
    revision: Option<u32>,
) -> Result<GraduationRun, String> {
    let settle = |accept: bool| {
        run_notes::decide_follow_up_impl(
            app,
            run_id,
            follow_up_id,
            accept,
            revision,
            |f| create_entry_task(app, effects, run_id, &f.title, &f.description, None),
            |accepted| discard_entry_task(app, &accepted.task_id),
        )
    };
    let approve = match decision {
        FollowUpDecision::Accept => return settle(true),
        FollowUpDecision::Dismiss => return settle(false),
        FollowUpDecision::Plan => false,
        FollowUpDecision::Go => true,
    };
    let done = place_follow_up(app, effects, run_id, follow_up_id, approve, settle);
    let outcome = done.as_ref().err().map(String::as_str).unwrap_or("done");
    let operation = if approve { "go_follow_up" } else { "plan_follow_up" };
    run_notes::log_command(app, operation, run_id, follow_up_id, outcome);
    done
}

/// RNF-FR-UYGH, RNF-FR-CZLT: accept the follow-up where it waits, and then add its
/// task to the plan, with the approval where `approve` says so. An error after the
/// accept is a sentence that says what is done, and the same call goes on.
fn place_follow_up<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    run_id: &str,
    follow_up_id: &str,
    approve: bool,
    settle: impl FnOnce(bool) -> Result<GraduationRun, String>,
) -> Result<GraduationRun, String> {
    let decided = || run_notes::ERR_FOLLOW_UP_DECIDED.to_string();
    let _claim =
        run_notes::Claim::take(run_id, &format!("{follow_up_id}:plan")).ok_or_else(decided)?;
    let run = runs::load_run(app, run_id).map_err(|_| run_notes::ERR_RUN_NOT_FOUND.to_string())?;
    let entry_of = |run: &GraduationRun| {
        let found = run.follow_ups.iter().find(|f| f.id == follow_up_id).cloned();
        found.ok_or_else(|| run_notes::ERR_UNKNOWN_FOLLOW_UP.to_string())
    };
    let entry = entry_of(&run)?;
    if entry.state == FollowUpState::Dismissed {
        return Err(decided());
    }
    // Before any write.
    let origin = origin_of_run(app, effects, run_id).map_err(|e| e.message)?;
    let origin = origin.ok_or_else(|| run_notes::ERR_NO_FEATURE.to_string())?;
    let run = if entry.state == FollowUpState::Proposed { settle(true)? } else { run };
    let entry = entry_of(&run)?;
    let task_id = entry.task_id.clone().ok_or_else(decided)?;
    if entry.state == FollowUpState::Accepted {
        let snapshot = Snapshot::take(app, effects).map_err(|e| e.message)?;
        if ops_go_tasks::is_placed(&snapshot, &task_id, approve) {
            return Err(decided());
        }
    }
    let feature_id = match entry.task_feature_id {
        Some(feature_id) => feature_id,
        None => {
            // RNF-FR-ALUP: the record of the accept failed, so it is made now.
            record_after(app, effects, &origin, &task_id).map_err(|e| not_in_plan(&e.message))?;
            run_notes::keep_follow_up_feature(app, run_id, follow_up_id, &origin.feature_id)?;
            origin.feature_id.clone()
        }
    };
    let answer = ops_go_tasks::go_feature_tasks_impl(
        app,
        &BUFFER,
        effects,
        &feature_id,
        std::slice::from_ref(&task_id),
        approve,
    )
    .map_err(|e| not_in_plan(&e.message))?;
    if let Some(error) = answer.error {
        return Err(match answer.tasks.iter().any(|t| t.item_id.is_some()) {
            true => {
                format!("The follow-up is in the plan, but it cannot start yet. {}", error.message)
            }
            false => not_in_plan(&error.message),
        });
    }
    runs::load_run(app, run_id)
}

fn not_in_plan(cause: &str) -> String {
    format!("The follow-up is accepted, but its task is not in the plan yet. {cause}")
}

/// RNF-FR-OBWT, RNF-FR-YTJE, RNF-FR-GWOJ, RNF-FR-VCXB: the task of one entry
/// of the run `run_id`, and its task where the run has a feature.
fn create_entry_task<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    run_id: &str,
    name: &str,
    prompt: &str,
    follows_run_id: Option<&str>,
) -> Result<Accepted, String> {
    let task_id = write_entry_task(app, name, prompt, follows_run_id)?;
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

/// The Factory item of a run whose plan places it under a feature (RNF-FR-GWOJ).
struct Origin {
    feature_id: String,
    item_id: String,
    /// The item is `merged` or `dropped`, so nothing waits for it.
    finished: bool,
}

/// RNF-FR-GWOJ. `None` for a run of no such item.
fn origin_of_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    run_id: &str,
) -> Result<Option<Origin>, FactoryError> {
    // A run that the Factory state does not name is no Factory run, and the
    // plan is not read for it.
    let in_factory = crate::factory::orchestrator::store::home(app)
        .and_then(|home| crate::factory::orchestrator::store::load(&home))
        .is_ok_and(|store| store.item_of_run(run_id).is_some());
    if !in_factory {
        return Ok(None);
    }
    let snapshot = Snapshot::take(app, effects)?;
    let origin = || {
        let item_id = snapshot.store.item_of_run(run_id)?.to_string();
        let feature_id = snapshot.plan.item(&item_id)?.parent_id.clone()?;
        let feature = snapshot.plan.item(&feature_id)?;
        let finished = snapshot.view.item(&item_id).is_some_and(|i| i.status.is_finished());
        (feature.kind == crate::flow_validation::model::Kind::Feature).then_some(Origin {
            feature_id,
            item_id,
            finished,
        })
    };
    Ok(origin())
}

/// RNF-FR-MBVE: record the task with its order: it waits for the item of the run.
fn record_after<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    origin: &Origin,
    task_id: &str,
) -> Result<(), FactoryError> {
    let after = if origin.finished { Vec::new() } else { vec![origin.item_id.clone()] };
    record_unpublished_task_after(app, &BUFFER, effects, &origin.feature_id, task_id, after)
}

/// RNF-FR-GWOJ / RNF-FR-ALUP: where the run belongs to a Factory item under a
/// feature, the task is also an unpublished task of that feature.
/// A record that fails keeps the task, and logs one `WARN` record.
pub(crate) fn record_task<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    run_id: &str,
    task_id: &str,
) -> Option<String> {
    let recorded = origin_of_run(app, effects, run_id).and_then(|origin| {
        let Some(origin) = origin else { return Ok(None) };
        record_after(app, effects, &origin, task_id).map(|()| Some(origin.feature_id))
    });
    recorded.unwrap_or_else(|error| {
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
    })
}
