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
    /// The old file is there and has another text than the plan, because the plan
    /// came from another computer.
    pub differs: bool,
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

/// DSR-FR-WTTJ: the plan of an older version that the settings name, where the project
/// has no plan file, so that [`on_store_settled`] copies it.
pub fn waits(root: &RootFs) -> Option<String> {
    match source::load_settings(root).ok()?.source {
        DeliverySourceChoice::File { old_file, .. } if !exists(root) => old_file,
        _ => None,
    }
}

/// DSR-FR-WTTJ, DSR-FR-AKUD: the plan file is there now in place of the Flow file
/// `from`. What this computer keeps about the old file goes to the plan, and the
/// author gets a notice where the plan is the source.
pub fn took_over<R: Runtime>(app: &AppHandle<R>, project: &ProjectState, from: String) {
    let Ok(root) = project.require_root() else { return };
    let Some(plan) = read(&root) else { return };
    take_machine_state(app, project, &from);
    // CMS-FR-24: what was said about the old file is about the plan.
    if let Ok(store) = project.require_store() {
        crate::comments::follow_rename(&store, &root.synthesis_root(), &from, PLAN_FLOW_ID);
    }
    if !source::load_settings(&root).is_ok_and(|s| s.source == DeliverySourceChoice::plan()) {
        return;
    }
    let endings = crate::project_settings::line_endings_for(&root);
    let old = crate::fs::resolve_under(root.path(), &from)
        .ok()
        .and_then(|path| root.read_text(path).ok());
    let differs = old.is_some_and(|old| endings.normalize(&old) != plan);
    if let Some(watch) = app.try_project_store::<super::plan_watch::PlanWatcher>() {
        watch.set_notice(PlanMoved { from, differs });
    }
    let _ = app.emit_project(DELIVERY_PLAN_MOVED, ());
}

/// DSR-FR-WTTJ: the store of the project settled. Settings that name another Flow
/// file come from a version that kept the plan in the project: copy that file, or
/// take `remote`, the plan that another computer made of it. The old file stays as it
/// is, because the application commits nothing on a branch of the author. The answer
/// says whether the storage changed.
pub fn on_store_settled<R: Runtime>(
    app: &AppHandle<R>,
    project: &ProjectState,
    remote: Option<String>,
) -> bool {
    let Ok(root) = project.require_root() else { return false };
    let Ok(mut settings) = source::load_settings(&root) else { return false };
    let DeliverySourceChoice::File { old_file: Some(from), .. } = settings.source.clone() else {
        return false;
    };
    let log = |outcome: &str, code: &str| {
        let fields = crate::log_fields! { "outcome" => outcome, "code" => code };
        crate::logging::log_info(app, &BUFFER, &[Domain::Backend], "delivery plan adopted", fields);
    };
    let copies = !exists(&root);
    if copies {
        let remote = remote.filter(|body| crate::flow_validation::validate(body).valid);
        let copied = remote
            .map_or_else(|| text_of(&root, &from), Ok)
            .and_then(|body| put(&root, &body).map_err(source::write_failed));
        if let Err(e) = copied {
            log("refused", &e.code);
            return false;
        }
    }
    settings.source = DeliverySourceChoice::plan();
    if let Err(e) = source::store_settings(&root, &settings) {
        log("settings_not_stored", &e.code);
        return true;
    }
    log("adopted", "");
    source::announce(app);
    // A plan that was there already did not move.
    if copies {
        took_over(app, project, from);
    }
    true
}

/// The machine state of the Flow file `from` belongs to the plan file now: its
/// layout, and the journal of a publish that stopped, so that a retry makes no issue
/// a second time (DMS-FR-RVJQ). A journal of an earlier plan goes.
pub fn take_machine_state<R: Runtime>(app: &AppHandle<R>, project: &ProjectState, from: &str) {
    use super::machine_state::{
        read_publish_journal, remove_publish_journal, write_publish_journal, PublishJournal,
    };
    copy_layout(app, project, from);
    let Ok(store) = super::machine_store(project) else { return };
    let journal = read_publish_journal(app, super::github::buffer_of(app), &store, from);
    let moved = match journal {
        Ok(journal) if journal != PublishJournal::default() => {
            write_publish_journal(&store, PLAN_FLOW_ID, &journal)
        }
        _ => remove_publish_journal(&store, PLAN_FLOW_ID),
    };
    if let Err(e) = moved {
        let fields = crate::log_fields! { "code" => e.code };
        let domains = &[Domain::Backend];
        crate::logging::log_warn(app, &BUFFER, domains, "publish journal was not moved", fields);
    }
}

/// The layout of the old file belongs to the plan file now (DMS-FR-DMWD). A
/// layout that cannot be copied costs positions and no work.
fn copy_layout<R: Runtime>(app: &AppHandle<R>, project: &ProjectState, from: &str) {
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
