//! What a launch, a probe, and a held VM resolve from the application, so that
//! all of them read the same settings, the same integrations, and the same
//! project image. Only an agent with a local place reads it (IMA-FR-MDUA).

use std::sync::Arc;

use tauri::Manager as _;

use super::{AgentExecutionError, DirectoryProblem, LaunchContext};
use crate::project::OpenProject as _;

/// The parts, held while a [`LaunchContext`] borrows them.
pub(super) struct LaunchParts<'a> {
    store: tauri::State<'a, crate::global_settings::GlobalSettingsStore>,
    integrations: tauri::State<'a, crate::agentic::AgenticIntegrations>,
    fs: Arc<crate::fs::FsAccess>,
    docker_in_docker: super::DockerInDockerLaunch,
    /// EAC-FR-BRBW: read from the project's own root, as the images are.
    build_folders: Vec<String>,
    images: super::ProjectVendorImages,
    devcontainer: Option<Result<super::DevcontainerLaunch, String>>,
}

impl<'a> LaunchParts<'a> {
    /// Each absence maps onto the pre-launch error GXD-FR-XEUX already
    /// classifies it as, rather than onto a second vocabulary meaning the
    /// same thing.
    pub(super) fn resolve<R: tauri::Runtime>(
        app: &'a tauri::AppHandle<R>,
    ) -> Result<Self, AgentExecutionError> {
        let store =
            app.try_state::<crate::global_settings::GlobalSettingsStore>().ok_or_else(|| {
                AgentExecutionError::IntegrationUnresolved("no_settings_store".to_string())
            })?;
        let integrations =
            app.try_state::<crate::agentic::AgenticIntegrations>().ok_or_else(|| {
                AgentExecutionError::IntegrationUnresolved("no_integrations".to_string())
            })?;
        let fs = crate::fs::ide_instance(app).ok_or(
            AgentExecutionError::ExecutionDirectoryInvalid(DirectoryProblem::Inaccessible),
        )?;
        // EAC-FR-38: the image every launch of this run is created from is
        // the one the open project commits for the vendor it resolves to,
        // read from the project's own committed store (PSS-FR-30) rather
        // than from anything this module holds. The **project's** root, not
        // the run's execution directory: the configuration is a property of
        // the project and travels with it, where the execution directory is
        // a copy this run made.
        let project_root = app
            .open_project_state()
            .and_then(|state| state.require_root().ok())
            .ok_or_else(|| {
                AgentExecutionError::VendorImageUnresolved(
                    crate::project_settings::images::ERR_VENDOR_IMAGE_UNCONFIGURED.to_string(),
                )
            })?;
        // EAC-FR-DKRS: read from the project-local store at every launch, so
        // Continue uses the settings and the socket that stand now. The
        // application reads them; the model has no route to them.
        // EAC-FR-GOAR / DVC-FR-YZLH: a dev container project takes neither its
        // vendor images nor its Docker-in-Docker settings.
        let devcontainer = super::project_devcontainer_launch(&project_root, &store);
        let build_folders = crate::project_settings::read_build_folders(&project_root);
        let (mut docker_in_docker, images) = super::project_launch_inputs(project_root);
        if devcontainer.is_some() {
            docker_in_docker = Default::default();
        }
        Ok(LaunchParts {
            store,
            integrations,
            fs,
            docker_in_docker,
            build_folders,
            images,
            devcontainer,
        })
    }

    pub(super) fn context<'b>(&'b self, project_key: &'b str) -> LaunchContext<'b> {
        LaunchContext {
            store: &self.store,
            integrations: &self.integrations,
            project_key,
            fs: &self.fs,
            images: &self.images,
            docker_in_docker: self.docker_in_docker.clone(),
            build_folders: &self.build_folders,
            devcontainer: self.devcontainer.clone(),
        }
    }
}
