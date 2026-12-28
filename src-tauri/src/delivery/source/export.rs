//! `export_delivery_to_file()` (`DSR-delivery-source.md` DSR-FR-OIAS to
//! DSR-FR-JWYO): copy the delivery plan of the GitHub Project to the plan file.
//!
//! The export changes nothing on GitHub and keeps the overlay of the GitHub
//! plan.

use std::time::Instant;

use crate::runtime::AppHandle;
use serde::Serialize;
use tauri::Runtime;

use crate::delivery::github;
use crate::delivery::machine_state::{load_layout, save_layout};
use crate::delivery::plan_file::{self, PLAN_FLOW_ID};
use crate::delivery::settings::DeliverySourceChoice;
use crate::delivery::DeliveryError;
use crate::logging::LogLevel;

use super::{
    log, project_root, refuse, resolve_local, Resolved, ERR_FLOW_INVALID, ERR_NOT_GITHUB_SOURCE,
};

/// The new file could not be written (PST-FR-10).
pub const ERR_WRITE_FAILED: &str = "write_failed";

/// DSR contract surface: what an export returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryExportResult {
    pub flow_id: String,
    pub path: String,
}

/// DSR-FR-OIAS to DSR-FR-JWYO: the export, on the calling thread.
pub fn export_impl<R: Runtime>(app: &AppHandle<R>) -> Result<DeliveryExportResult, DeliveryError> {
    let started = Instant::now();
    let op = "export_delivery_to_file";
    log(app, LogLevel::Info, true, "delivery export started", crate::log_fields! {});
    let fail = |e| refuse(app, op, started, e);
    let root = project_root(app).map_err(fail)?;
    let (mut settings, resolved) = resolve_local(&root).map_err(fail)?;
    let Resolved::Github { project_node_id } = resolved else {
        return Err(fail(DeliveryError::new(
            ERR_NOT_GITHUB_SOURCE,
            "The delivery source of the project is not a GitHub Project.",
        )));
    };
    let target = github::target_of_selected(app).map_err(fail)?;
    let plan = github::load_target(app, &target, true).map_err(fail)?;
    if let Some(error) = plan.error {
        return Err(fail(error));
    }
    // DSR-FR-RZUH: a version 3 document with the Project's title as its name,
    // and each item, edge, and reference of the plan, its milestone items in
    // milestone order (FLO-FR-MCFR). A Flow document has no field for a
    // tracker reference.
    let mut document = plan.document.clone();
    super::milestones::order_milestone_items(&mut document.items);
    let body = serde_json::to_string_pretty(&document).map_err(|_| {
        fail(DeliveryError::new(ERR_WRITE_FAILED, "The plan could not be written."))
    })?;
    let report = crate::flow_validation::validate(&body);
    if !report.valid {
        return Err(fail(
            DeliveryError::new(ERR_FLOW_INVALID, "The plan is not a valid Flow.")
                .with_report(report),
        ));
    }
    // DSR-FR-RZUH, DSR-FR-JWYO: the layout goes first: it is a record of the
    // machine store that a retry writes again. The plan file goes next. The
    // settings go last; when they cannot be written, the plan file has its
    // earlier text again, and the source stays GitHub.
    let store = github::machine_store(app).map_err(fail)?;
    let layout =
        load_layout(app, github::buffer_of(app), &store, &format!("github:{project_node_id}"))
            .map_err(fail)?;
    if !layout.items.is_empty() {
        save_layout(&store, &format!("flow:{PLAN_FLOW_ID}"), &layout).map_err(fail)?;
    }
    let before = plan_file::read(&root);
    plan_file::save(app, &format!("{body}\n"))
        .map_err(|reason| fail(super::write_failed(reason)))?;
    // DSR-FR-JWYO: GitHub and the overlay of the GitHub plan stay as they are.
    settings.source = DeliverySourceChoice::plan();
    if let Err(error) = super::store_settings(&root, &settings) {
        restore(app, &root, before);
        return Err(fail(error));
    }
    log(
        app,
        LogLevel::Info,
        true,
        "delivery exported",
        crate::log_fields! {
            "items" => plan.document.items.len(),
            "edges" => plan.document.edges.len(),
            "layout_entries" => layout.items.len(),
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    super::announce(app);
    Ok(DeliveryExportResult { flow_id: PLAN_FLOW_ID.into(), path: PLAN_FLOW_ID.into() })
}

/// DSR-FR-JWYO: the plan file has the text again that it had before an export that
/// failed, or is gone where the project had none.
pub(super) fn restore<R: Runtime>(
    app: &AppHandle<R>,
    root: &crate::fs::RootFs,
    before: Option<String>,
) {
    let root = root.synthesis_root();
    let restored = match before {
        Some(body) => plan_file::put(&root, &body),
        None => root.delete_under(root.path(), PLAN_FLOW_ID, false).map_err(|e| e.to_string()),
    };
    let level = if restored.is_ok() { LogLevel::Warn } else { LogLevel::Error };
    log(
        app,
        level,
        true,
        "plan file restored after a failed export",
        crate::log_fields! { "restored" => restored.is_ok() },
    );
}

/// DSR contract surface: `"export delivery to file"`.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn export_delivery_to_file(
    app: AppHandle,
) -> Result<DeliveryExportResult, DeliveryError> {
    super::off_thread(move || export_impl(&app)).await
}
