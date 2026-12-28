//! The plan file of a project (`DSR-delivery-source.md` DSR-FR-KKTH): one Flow
//! document on the branch `synthesis`. Every module that reads or writes the plan
//! names it by [`PLAN_FLOW_ID`], and [`root_of`] gives the root that holds it.

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use super::settings::DeliverySourceChoice;
use super::source::{self, ERR_FLOW_INVALID, ERR_NOT_A_FLOW};
use super::DeliveryError;
use crate::fs::RootFs;
use crate::logging::{Domain, BUFFER};
use crate::project::{OpenProject as _, ProjectState};
use crate::project_scope::events::EmitToProject as _;
use crate::project_scope::ProjectStores as _;

/// DSR-FR-KKTH: the id and the path of the plan file. It is a part of the moved
/// set (SBS-FR-NDTZ).
pub const PLAN_FLOW_ID: &str = ".synthesis/plan.flow";

/// The name of the plan file in `.synthesis/`.
pub const PLAN_FILE_NAME: &str = "plan.flow";

/// DSR-FR-AKUD: a [`PlanMoved`] waits for the window.
pub const DELIVERY_PLAN_MOVED: &str = "delivery-plan-moved";

/// DSR-FR-AKUD.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PlanMoved {
    /// The project-relative path of the old file.
    pub from: String,
}

/// PST-FR-BTJK: the root in which the file `id` of a project is: the synthesis
/// root for the plan file, and the root of the project for each other one.
pub fn root_of(root: &RootFs, id: &str) -> RootFs {
    match id {
        PLAN_FLOW_ID => root.synthesis_root(),
        _ => root.clone(),
    }
}

/// Whether the project has a plan file.
pub fn exists(root: &RootFs) -> bool {
    let root = root.synthesis_root();
    root.file_info(root.join(PLAN_FLOW_ID)).is_ok_and(|i| i.kind == crate::fs::EntryKind::File)
}

/// The text of the plan file, or `None` where the project has none.
pub fn read(root: &RootFs) -> Option<String> {
    let root = root.synthesis_root();
    root.read_text(root.join(PLAN_FLOW_ID)).ok()
}

/// DSR-FR-NFFP: an empty plan, where the project has none.
pub fn ensure(root: &RootFs) -> Result<(), String> {
    match exists(root) {
        true => Ok(()),
        false => put(root, ""),
    }
}

/// Write the text of the plan file. The caller validated it.
pub fn put(root: &RootFs, body: &str) -> Result<(), String> {
    let root = root.synthesis_root();
    let body = crate::project_settings::line_endings_for(&root).normalize(body);
    root.write_text_atomic(root.join(PLAN_FLOW_ID), &body).map_err(|e| e.to_string())
}

/// PST-FR-JIVM: write the plan for a backend operation, and tell each surface
/// that shows it. The write is the validated one of PST-FR-28.
pub fn save<R: Runtime>(app: &AppHandle<R>, body: &str) -> Result<(), String> {
    let saved = crate::artifacts::save_artifact_contents_blocking(app, PLAN_FLOW_ID, body)?;
    announce_text(app, &saved.checksum);
    Ok(())
}

/// PST-FR-JIVM: the plan file has another text now.
pub fn announce_text<R: Runtime>(app: &AppHandle<R>, checksum: &str) {
    let payload = crate::artifacts::ArtifactChangedPayload {
        artifact_id: PLAN_FLOW_ID.to_string(),
        checksum: checksum.to_string(),
    };
    let _ = app.emit_project(crate::watcher::ARTIFACT_CHANGED_EXTERNALLY, payload);
}

/// DSR-FR-ORCL, DSR-FR-WTTJ: the text of the Flow file `from` of the project, as
/// a plan. An empty Flow is the empty plan.
pub fn text_of(root: &RootFs, from: &str) -> Result<String, DeliveryError> {
    let refused = || DeliveryError::new(ERR_NOT_A_FLOW, "The file is not a Flow of the project.");
    if from == PLAN_FLOW_ID || !source::is_flow_file(root, from) {
        return Err(refused());
    }
    let path = crate::fs::resolve_under(root.path(), from).map_err(|_| refused())?;
    let body = root.read_text(path).map_err(|_| refused())?;
    let report = crate::flow_validation::validate(&body);
    match report.valid {
        true => Ok(body),
        false => Err(DeliveryError::new(ERR_FLOW_INVALID, "The Flow is not a valid plan.")
            .with_report(report)),
    }
}

/// DSR-FR-WTTJ: the store of the project settled. Settings that name another Flow
/// file come from a version that kept the plan in the project: copy that file.
/// The old file stays as it is, because the application commits nothing on a
/// branch of the author.
pub fn on_store_settled<R: Runtime>(app: &AppHandle<R>, project: &ProjectState) {
    let Ok(root) = project.require_root() else { return };
    let Ok(mut settings) = source::load_settings(&root) else { return };
    let DeliverySourceChoice::File { old_file: Some(from), .. } = settings.source.clone() else {
        return;
    };
    let log = |outcome: &str, code: &str| {
        let fields = crate::log_fields! { "outcome" => outcome, "code" => code };
        crate::logging::log_info(app, &BUFFER, &[Domain::Backend], "delivery plan adopted", fields);
    };
    if !exists(&root) {
        let copied =
            text_of(&root, &from).and_then(|body| put(&root, &body).map_err(source::write_failed));
        if let Err(e) = copied {
            return log("refused", &e.code);
        }
        copy_layout(app, project, &from);
    }
    settings.source = DeliverySourceChoice::plan();
    if let Err(e) = source::store_settings(&root, &settings) {
        return log("settings_not_stored", &e.code);
    }
    log("adopted", "");
    source::announce(app);
    if let Some(watch) = app.try_project_store::<super::plan_watch::PlanWatcher>() {
        watch.set_notice(PlanMoved { from });
    }
    let _ = app.emit_project(DELIVERY_PLAN_MOVED, ());
}

/// The layout of the old file belongs to the plan file now (DMS-FR-DMWD). A
/// layout that cannot be copied costs positions and no work.
pub fn copy_layout<R: Runtime>(app: &AppHandle<R>, project: &ProjectState, from: &str) {
    use super::machine_state::layout::{load_layout, save_layout};
    let Ok(store) = super::machine_store(project) else { return };
    let scope = |id: &str| format!("flow:{id}");
    let buffer = super::github::buffer_of(app);
    if let Ok(layout) = load_layout(app, buffer, &store, &scope(from)) {
        if !layout.items.is_empty() {
            let _ = save_layout(&store, &scope(PLAN_FLOW_ID), &layout);
        }
    }
}

/// The open project, for a caller that has the application alone.
pub fn open_project<R: Runtime>(
    app: &AppHandle<R>,
) -> Option<crate::project_scope::Scoped<'_, ProjectState>> {
    app.open_project_state()
}
