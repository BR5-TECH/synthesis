//! The image preflight of a run start (GSU-FR-GLVQ).
//!
//! Split out of `commands.rs` for size alone.

use super::*;
use crate::project::OpenProject as _;

/// GSU-FR-GLVQ: the turn kinds whose vendors a run start checks. A run's
/// `work` and `review` turns can each resolve to their own vendor
/// (AIC-FR-ZTTQ); the merge turns resolve as these two.
const PREFLIGHT_TURN_KINDS: [&str; 2] = ["work", "review"];

/// GSU-FR-GLVQ: the machine must be able to execute an agent before a run
/// exists. It probes nothing: configuration and verification state alone.
/// Every distinct vendor that the run's `work` and `review` turns resolve to
/// must pass.
pub(crate) fn image_preflight<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<(), String> {
    let root = app
        .open_project_state()
        .and_then(|state| state.require_root().ok())
        .ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    let store = app
        .try_state::<crate::global_settings::GlobalSettingsStore>()
        .ok_or_else(|| ERR_VENDOR_EXECUTION_UNSUPPORTED.to_string())?;
    let integrations = app
        .try_state::<crate::agentic::AgenticIntegrations>()
        .ok_or_else(|| ERR_VENDOR_EXECUTION_UNSUPPORTED.to_string())?;
    let project_key = queue::project_key(app);
    // GSU-FR-GLVQ: which vendors the turns would resolve to, read from
    // configuration rather than by launching anything.
    let mut vendors: Vec<String> = Vec::new();
    for kind in PREFLIGHT_TURN_KINDS {
        // GSU-FR-LWDT: a stage that names a protocol backend needs no vendor
        // image; it gets the checks of its backend.
        if let Some(backend_id) =
            super::stage_backends::stage_backend_of(&store, &project_key, kind)
        {
            super::stage_backends::check_stage_backend(app, &store, &root, kind, &backend_id)?;
            continue;
        }
        let invocation = crate::agentic::resolve_agentic_invocation(
            &store,
            &integrations,
            &project_key,
            Some(kind),
        )
        .map_err(|_| ERR_VENDOR_EXECUTION_UNSUPPORTED.to_string())?;
        // A protocol invocation comes from a stage override, which the branch
        // above handles.
        let vendor = match invocation {
            crate::agentic::AgenticInvocation::Cli { vendor, .. } => vendor,
            crate::agentic::AgenticInvocation::Protocol { .. } => continue,
        };
        if !vendors.contains(&vendor) {
            vendors.push(vendor);
        }
    }
    let mut needs_docker = false;
    for vendor in &vendors {
        // GSU-FR-GLVQ / DVC-FR-HINW: a dev container has checks of its own.
        if let Some(checked) = crate::devcontainer::preflight::check(&root, &store, vendor) {
            checked?;
            continue;
        }
        // PSS-FR-30: the image the open project commits for that vendor. Read
        // without probing a daemon or a registry.
        crate::project_settings::resolve_project_vendor_image(&root, vendor).map_err(|_| {
            crate::logging::log_warn(
                app,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend],
                "graduation start refused: no image for a stage vendor",
                crate::log_fields! { "vendor" => vendor.as_str() },
            );
            ERR_VENDOR_IMAGE_UNCONFIGURED.to_string()
        })?;
        needs_docker = true;
    }
    if !needs_docker {
        return Ok(());
    }
    // REX-FR-ZRCG: a remote machine that builds its image needs no Docker here.
    // A remote machine has no local Docker socket.
    let target = crate::project_settings::execution_target::load_execution_target_from(&root);
    let remote = target.kind != crate::project_settings::execution_target::TargetKind::Local;
    if remote && builds_there(&root, target.image_delivery, &vendors) {
        return Ok(());
    }
    // GSS-FR-40: the machine's Docker backend must say verified.
    crate::docker::resolve_docker_backend(&store)
        .map_err(|_| ERR_DOCKER_BACKEND_UNVERIFIED.to_string())?;
    // GSU-FR-RQDS: the socket is checked only where the effective isolation
    // is None.
    if !remote {
        super::socket_preflight::docker_socket_preflight(app, &root, &store)?;
    }
    Ok(())
}

/// Whether the machine builds the image of each vendor.
fn builds_there(
    root: &crate::fs::RootFs,
    delivery: crate::project_settings::execution_target::ImageDelivery,
    vendors: &[String],
) -> bool {
    use crate::project_settings::execution_target::{remote_builds, ImageDelivery};
    match delivery {
        ImageDelivery::Ship => false,
        ImageDelivery::Build => true,
        ImageDelivery::Auto => {
            let builds = remote_builds(root);
            vendors.iter().all(|vendor| builds.contains_key(vendor))
        }
    }
}
