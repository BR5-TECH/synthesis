//! The commands of the agent notes and the follow-ups of a run
//! (`RNF-run-notes-and-follow-ups.md` RNF-FR-SNBO, RNF-FR-DWOT, RNF-FR-OBWT,
//! RNF-FR-GWOJ, RNF-FR-ALUP, RNF-FR-BTXR).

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

/// RNF-FR-DWOT: accept or dismiss one follow-up of a run agent. Accepted in
/// every run state (RNF-FR-BTXR).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn decide_follow_up<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    follow_up_id: String,
    decision: FollowUpDecision,
) -> Result<GraduationRun, String> {
    let creator = app.clone();
    let run_for_feature = run_id.clone();
    let remover = app.clone();
    run_notes::decide_follow_up_impl(
        &app,
        &run_id,
        &follow_up_id,
        decision,
        move |follow_up| {
            let draft_id = create_follow_up_draft(&creator, follow_up)?;
            let feature = record_change_request(
                &creator,
                &crate::factory::orchestrator::effects::LiveEffects,
                &run_for_feature,
                &draft_id,
            );
            Ok(Accepted { draft_id, change_request_feature_id: feature })
        },
        move |accepted| discard_follow_up_draft(&remover, &accepted.draft_id),
    )
}

/// RNF-FR-OBWT / RNF-FR-ALUP: one draft in the root of the drafts folder, with
/// the title as its name and the description as its prompt. A draft that
/// cannot take its prompt is taken back, and the accept is refused.
fn create_follow_up_draft<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    follow_up: &FollowUp,
) -> Result<String, String> {
    let root = crate::git::write_guard::off_main::project_root(app)?;
    // DRS-FR-TMZX: the main branch write check of a draft write.
    crate::git::write_guard::commands::require_active_branch_write(app, &root, "decide_follow_up")?;
    let created = crate::drafts::create_draft_impl(&root, Some(&follow_up.title), None)?;
    let id = created.draft.id.clone();
    if let Err(error) =
        crate::drafts::save_draft_file_impl(&root, &id, &created.file, &follow_up.description)
    {
        if let Ok(store) = crate::git::write_guard::off_main::project_store(app) {
            let _ = crate::drafts::delete_draft_impl(&root, &store, &id);
        }
        return Err(error);
    }
    crate::drafts::git_storage::ensure_private_ignored(&root);
    crate::drafts::announce(app, crate::drafts::DraftChange::to(&id, vec![created.file]));
    Ok(id)
}

/// RNF-FR-ALUP: the draft of an accept whose state could not be recorded is
/// taken back, so a retry makes no second draft. A draft that cannot be taken
/// back is logged.
fn discard_follow_up_draft<R: tauri::Runtime>(app: &tauri::AppHandle<R>, draft_id: &str) {
    let removed = crate::git::write_guard::off_main::project_root(app).and_then(|root| {
        let store = crate::git::write_guard::off_main::project_store(app)?;
        crate::drafts::delete_draft_impl(&root, &store, draft_id)
    });
    if removed.is_err() {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation could not take back the draft of a follow-up",
            log_fields! { "draft_id" => draft_id },
        );
    }
}

/// RNF-FR-GWOJ / RNF-FR-ALUP: where the run belongs to a Factory item under a
/// feature, the draft is also an unpublished change request of that feature.
/// A record that fails keeps the draft, and logs one `WARN` record.
pub(crate) fn record_change_request<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    effects: &dyn crate::factory::orchestrator::effects::FactoryEffects<R>,
    run_id: &str,
    draft_id: &str,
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
            // RNF-FR-ALUP: the draft stays, and the reason the change request
            // was not looked up is logged.
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "graduation follow-up draft is no change request",
                log_fields! {
                    "run_id" => run_id,
                    "draft_id" => draft_id,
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
    match crate::factory::orchestrator::ops_publish::record_unpublished_change_request(
        app, &BUFFER, effects, &parent, draft_id,
    ) {
        Ok(()) => Some(parent),
        Err(error) => {
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "graduation follow-up draft is no change request",
                log_fields! {
                    "run_id" => run_id,
                    "draft_id" => draft_id,
                    "error" => format!("{error:?}"),
                },
            );
            None
        }
    }
}
