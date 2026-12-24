//! What a CLI needs before a run exists (GSU-FR-GLVQ, GSU-FR-RQDS,
//! GSU-FR-LMPW): the image that the project commits for it, and the Docker of
//! this machine. It probes nothing: configuration and verification state alone.

use tauri::{AppHandle, Manager as _, Runtime};

use crate::implementation_agents::{refusal, StartStep};
use crate::isolation::ResolvedIsolation;
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};
use crate::project::OpenProject as _;
use crate::project_settings::execution_target::{
    load_execution_target_from, remote_builds, ImageDelivery, TargetKind,
};

/// IMA-FR-WQCP, GSU-FR-GLVQ: whether `vendor` can start in the open project.
pub(super) fn check<R: Runtime>(
    app: &AppHandle<R>,
    vendor: &str,
    step: StartStep,
) -> Result<(), String> {
    let (Some(root), Some(store)) = (
        app.open_project_state().and_then(|state| state.require_root().ok()),
        app.try_state::<crate::global_settings::GlobalSettingsStore>(),
    ) else {
        return Err(refusal::VENDOR_EXECUTION_UNSUPPORTED.to_string());
    };
    // GSU-FR-GLVQ / DVC-FR-HINW: a dev container has checks of its own.
    if let Some(checked) = crate::devcontainer::preflight::check(&root, &store, vendor) {
        return checked;
    }
    match step {
        // PSS-FR-30: the image the open project commits for the vendor. Read
        // without probing a daemon or a registry.
        StartStep::Configuration => {
            crate::project_settings::resolve_project_vendor_image(&root, vendor).map_err(|_| {
                logging::log_warn(
                    app,
                    &BUFFER,
                    &[Domain::Backend],
                    "run start refused: no image for a stage vendor",
                    log_fields! { "vendor" => vendor },
                );
                refusal::VENDOR_IMAGE_UNCONFIGURED.to_string()
            })?;
            Ok(())
        }
        StartStep::Machine => {
            // REX-FR-ZRCG: a remote machine that builds its image needs no
            // Docker here. A remote machine has no local Docker socket.
            let target = load_execution_target_from(&root);
            let remote = target.kind != TargetKind::Local;
            let builds_there = match target.image_delivery {
                ImageDelivery::Ship => false,
                ImageDelivery::Build => true,
                ImageDelivery::Auto => remote_builds(&root).contains_key(vendor),
            };
            if remote && builds_there {
                return Ok(());
            }
            // GSS-FR-40: the machine's Docker backend must say verified.
            crate::docker::resolve_docker_backend(&store)
                .map_err(|_| refusal::DOCKER_BACKEND_UNVERIFIED.to_string())?;
            // GSU-FR-RQDS: the socket is checked only where the effective
            // isolation is None.
            if remote {
                return Ok(());
            }
            docker_socket_check(app, &root, &store)
        }
    }
}

/// GSU-FR-RQDS: where the project enables Docker-in-Docker and the effective
/// isolation is None (EAC-FR-SNMS), the socket path must name a Unix socket.
/// One metadata read; no connection is opened and no daemon is asked. Where
/// the feature is off, or the effective isolation is Microsandbox, no path is
/// read. The image is never inspected for a Docker daemon.
fn docker_socket_check<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &crate::fs::RootFs,
    store: &crate::global_settings::GlobalSettingsStore,
) -> Result<(), String> {
    let settings = crate::project_settings::read_docker_in_docker_settings(root);
    if !settings.enabled {
        return Ok(());
    }
    // A record that cannot be read is not Microsandbox here: the launch
    // reports that error, and the socket is still checked.
    let resolved = crate::isolation::resolve_isolation(store).unwrap_or(ResolvedIsolation::None);
    let effective = crate::isolation::effective_isolation(
        resolved,
        settings.enabled,
        settings.under_microsandbox,
    );
    if matches!(effective, ResolvedIsolation::Microsandbox(_)) {
        return Ok(());
    }
    let path = settings.effective_socket_path;
    // The mount syntax separates its fields with commas, so a path that holds
    // one cannot be mounted. The launch refuses it, and so does the start.
    let probed = if path.contains(',') {
        Err(crate::fs::SocketProbeError::Missing)
    } else {
        crate::fs::probe_unix_socket(std::path::Path::new(&path))
    };
    match probed {
        Ok(_) => Ok(()),
        Err(problem) => {
            // The path is the author's own setting, never a credential.
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "run start check found no usable Docker socket",
                log_fields! { "path" => path.clone(), "problem" => format!("{problem:?}") },
            );
            Err(format!("{}: {path}", refusal::DOCKER_SOCKET_UNAVAILABLE))
        }
    }
}
