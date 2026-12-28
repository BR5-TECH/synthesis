//! The commands of the History viewer and their log records (HIS-FR-01,
//! HIS-FR-GWUE, HIS-FR-SDUX).

use std::time::Instant;

use super::*;
use crate::git::write_guard::{commands::require_active_branch_write, off_main};
use crate::log_fields;
use crate::logging::{self, Domain, Fields, LogSink, BUFFER};
use crate::project::ProjectState;
use crate::project_scope::events::EmitToProject;

/// The code of a refusal, with no path and no text of a file after it.
fn code_of(reason: &str) -> String {
    reason.lines().next().unwrap_or_default().split(':').next().unwrap_or_default().to_string()
}

fn report<S: LogSink + Clone + Send + 'static, T>(
    sink: &S,
    operation: &'static str,
    started: Instant,
    outcome: &Result<T, String>,
    fields: impl FnOnce(&T) -> Fields,
) {
    let elapsed = serde_json::json!(started.elapsed().as_millis() as u64);
    match outcome {
        Ok(value) => {
            let mut fields = fields(value);
            fields.insert("operation".to_string(), operation.into());
            fields.insert("durationMs".to_string(), elapsed);
            logging::log_debug(sink, &BUFFER, &[Domain::Backend], "entity history read", fields);
        }
        Err(reason) => logging::log_warn(
            sink,
            &BUFFER,
            &[Domain::Backend],
            "entity history refused",
            log_fields! { "operation" => operation, "reason" => code_of(reason), "durationMs" => elapsed },
        ),
    }
}

/// `"list versions for entity (commit message, hash, timestamp, author)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_versions_for_entity(
    entity_id: String,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<EntityVersions, String> {
    let started = Instant::now();
    let outcome = list_versions_in(&project.require_root()?, &entity_id);
    report(&app, "list_versions_for_entity", started, &outcome, |list| {
        log_fields! { "versions" => list.versions.len(), "truncated" => list.truncated }
    });
    outcome
}

/// `"load version detail (…)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_version_detail(
    entity_id: String,
    version_hash: String,
    compare_to: Option<String>,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<VersionDetail, String> {
    let started = Instant::now();
    let compare_to = CompareTo::from_text(compare_to.as_deref());
    let outcome = load_detail(&project.require_root()?, &entity_id, &version_hash, &compare_to);
    report(&app, "load_version_detail", started, &outcome, |detail| {
        log_fields! {
            "version" => detail.version.short_hash.clone(),
            "isFlow" => detail.kind == DetailKind::Flow,
            "isBinary" => detail.revisions.is_binary,
        }
    });
    outcome
}

/// `"restore version (…)"`.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn restore_version<R: tauri::Runtime>(
    entity_id: String,
    version_hash: String,
    app: tauri::AppHandle<R>,
) -> Result<RestoredVersion, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    off_main::run_write(app, "restore_version", move |app| {
        let started = Instant::now();
        let outcome = restore_checked(&app, &entity_id, &version_hash);
        match &outcome {
            Ok(made) => logging::log_info(
                &app,
                &BUFFER,
                &[Domain::Backend],
                "entity version restored",
                log_fields! {
                    "version" => version_hash.chars().take(7).collect::<String>(),
                    "commit" => made.commit_id.clone(),
                    "durationMs" => started.elapsed().as_millis() as u64,
                },
            ),
            Err(_) => report(&app, "restore_version", started, &outcome, |_| Fields::new()),
        }
        outcome
    })
    .await
}

fn restore_checked<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    entity_id: &str,
    version_hash: &str,
) -> Result<RestoredVersion, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = off_main::project_root(app)?;
    // The author is asked about the main branch only for a restore that can run.
    restore::plan(&root, entity_id, version_hash)?;
    require_active_branch_write(app, &root, "restore_version")?;
    let made = {
        let _sequence = off_main::in_sequence();
        restore_in(&root, entity_id, version_hash)?
    };
    let payload = crate::changes::ChangesUpdatedPayload { change_count: 1 };
    if let Err(e) = app.emit_project(crate::changes::CHANGES_UPDATED, payload) {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "restore made but the changes-updated event was not delivered",
            log_fields! { "error" => e.to_string() },
        );
    }
    Ok(made)
}
