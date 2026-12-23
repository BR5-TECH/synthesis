//! The execution target of a project (REX-FR-TRGT, REX-FR-STOR, PSS-FR-XTGT).
//!
//! Project-local: where one developer runs implementation turns is not a fact
//! of the project, so the value lives in `.synthesis/local.toml`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};

use super::{load_local, update_local};
use crate::agentic::{AgenticIntegrations, AgenticInvocation, CodexAuthMode};
use crate::compute::registry::{ProviderRecord, ProviderView};
use crate::compute::{
    ComputeError, ERR_CODEX_LOGIN, ERR_DEVCONTAINER, ERR_PROVIDER_MISSING, ERR_STORE,
};
use crate::global_settings::GlobalSettingsStore;
use crate::logging::{self, Domain, BUFFER};
use crate::project::ProjectState;
use crate::tools::agent_exec::remote::prepare::BuildSpec;

const EXECUTION_TARGET_KEY: &str = "execution_target";

/// REX-FR-TRGT: where the implementation turns of the project run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    #[default]
    Local,
    RemoteSsh,
    RemoteVm,
}

impl TargetKind {
    /// Whether the provider of a remote target creates machines. `None` for a
    /// local target.
    pub fn needs_provisioning(self) -> Option<bool> {
        match self {
            TargetKind::Local => None,
            TargetKind::RemoteSsh => Some(false),
            TargetKind::RemoteVm => Some(true),
        }
    }
}

/// REX-FR-ZRCG, REX-FR-SHIP, REX-FR-BULD: how the vendor image reaches the
/// machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageDelivery {
    /// Build where the project has a Dockerfile, and ship where it has none.
    #[default]
    Auto,
    Ship,
    Build,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ExecutionTarget {
    pub kind: TargetKind,
    pub provider_id: Option<String>,
    pub image_delivery: ImageDelivery,
}

/// What the Project settings section renders.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionTargetState {
    pub target: ExecutionTarget,
    /// The project uses a dev container, so it has no remote target.
    pub devcontainer: bool,
    /// The project runs Codex in login folder mode, which cannot run remotely.
    pub codex_login_folder: bool,
    /// The providers the author can choose.
    pub providers: Vec<ProviderView>,
}

/// The stored target. A damaged section reads as `local`, so no damage sends
/// source code to another machine.
pub fn load_execution_target_from(root: &crate::fs::RootFs) -> ExecutionTarget {
    load_local(root)
        .get(EXECUTION_TARGET_KEY)
        .cloned()
        .and_then(|value| value.try_into::<ExecutionTarget>().ok())
        .unwrap_or_default()
}

pub fn write_execution_target_to(
    root: &crate::fs::RootFs,
    target: &ExecutionTarget,
) -> Result<(), String> {
    let value = toml::Value::try_from(target)
        .map_err(|error| format!("failed to encode the execution target: {error}"))?;
    update_local(root, |config| {
        config.insert(EXECUTION_TARGET_KEY.to_string(), value);
        Ok(())
    })
}

/// REX-FR-BULD: the Dockerfile and context of each vendor image that a machine
/// can build from a clone of the project. A context outside the project is not
/// in the clone.
pub fn remote_builds(root: &crate::fs::RootFs) -> BTreeMap<String, BuildSpec> {
    let Ok(table) = super::load_public(root) else {
        return BTreeMap::new();
    };
    let inside = |path: &str| {
        let path = std::path::Path::new(path);
        path.components().all(|part| {
            matches!(part, std::path::Component::Normal(_) | std::path::Component::CurDir)
        })
    };
    super::images::read_entries(&table)
        .into_iter()
        .filter_map(|(vendor, entry)| {
            let dockerfile = entry.dockerfile?;
            let context = entry.build_context.unwrap_or_else(|| ".".to_string());
            (inside(&dockerfile) && inside(&context))
                .then_some((vendor, BuildSpec { dockerfile, context }))
        })
        .collect()
}

/// REX-FR-REFU: whether the project may store `target`.
pub fn check_target(
    target: &ExecutionTarget,
    providers: &[ProviderRecord],
    devcontainer: bool,
    codex_login_folder: bool,
) -> Result<(), ComputeError> {
    let Some(provisions) = target.kind.needs_provisioning() else {
        return Ok(());
    };
    if devcontainer {
        return Err(ComputeError::new(
            ERR_DEVCONTAINER,
            "A dev container project cannot run remotely.",
        ));
    }
    if codex_login_folder {
        return Err(ComputeError::new(
            ERR_CODEX_LOGIN,
            "Codex in login folder mode cannot run remotely. Change it to an access token in Global settings, in the Agentic AI section.",
        ));
    }
    let chosen = providers.iter().find(|p| Some(&p.id) == target.provider_id.as_ref());
    if chosen.map(|p| p.kind.provisions()) != Some(provisions) {
        return Err(ComputeError::new(
            ERR_PROVIDER_MISSING,
            "Choose a provider of this target. Add one in Global settings, in the Compute section.",
        ));
    }
    Ok(())
}

/// Whether a work or review turn of the project resolves Codex in login folder
/// mode.
fn codex_login_folder<R: Runtime>(app: &AppHandle<R>, project_key: &str) -> bool {
    let (Some(store), Some(ai)) =
        (app.try_state::<GlobalSettingsStore>(), app.try_state::<AgenticIntegrations>())
    else {
        return false;
    };
    let Ok((records, _)) = crate::agentic::load_registry(&store) else {
        return false;
    };
    let login_folder = records
        .iter()
        .any(|r| r.vendor == "codex" && r.codex_auth_mode == CodexAuthMode::LoginFolder);
    login_folder
        && ["work", "review"].iter().any(|turn| {
            matches!(
                crate::agentic::resolve_agentic_invocation_with(
                    &store,
                    &ai,
                    project_key,
                    Some(turn),
                    None,
                ),
                Ok(AgenticInvocation::Cli { vendor, .. }) if vendor == "codex"
            )
        })
}

fn stored(message: String) -> String {
    ComputeError::new(ERR_STORE, message).wire()
}

fn state_of<R: Runtime>(
    app: &AppHandle<R>,
    root: &crate::fs::RootFs,
    project_key: &str,
) -> Result<ExecutionTargetState, String> {
    let providers = app
        .try_state::<GlobalSettingsStore>()
        .map(|store| store.load_compute_providers())
        .transpose()
        .map_err(stored)?
        .unwrap_or_default();
    let environment = super::agent_environment::load_agent_environment_from(root);
    Ok(ExecutionTargetState {
        target: load_execution_target_from(root),
        devcontainer: environment.source
            == super::agent_environment::AgentEnvironmentSource::Devcontainer,
        codex_login_folder: codex_login_folder(app, project_key),
        providers: providers.into_iter().map(ProviderView::from).collect(),
    })
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_execution_target<R: Runtime>(
    app: AppHandle<R>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<ExecutionTargetState, String> {
    let root = project.require_root()?;
    state_of(&app, &root, &project.slot_key())
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_execution_target<R: Runtime>(
    target: ExecutionTarget,
    app: AppHandle<R>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<ExecutionTargetState, String> {
    let root = project.require_root()?;
    let project_key = project.slot_key();
    let mut state = state_of(&app, &root, &project_key)?;
    let kind = format!("{:?}", target.kind);
    let records: Vec<ProviderRecord> = state.providers.iter().map(|p| p.record.clone()).collect();
    let saved = check_target(&target, &records, state.devcontainer, state.codex_login_folder)
        .map_err(|error| error.wire())
        .and_then(|()| write_execution_target_to(&root, &target).map_err(stored));
    logging::log_info(
        &app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "execution target save",
        crate::log_fields! { "target" => kind, "saved" => saved.is_ok() },
    );
    saved?;
    state.target = target;
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::registry::ProviderKind;

    fn provider(id: &str, kind: ProviderKind) -> ProviderRecord {
        ProviderRecord { id: id.to_string(), kind, ..Default::default() }
    }

    // REX-FR-REFU, REX-FR-TRGT: what a project may store.
    #[test]
    fn a_target_is_stored_only_where_it_can_run() {
        use TargetKind::{Local, RemoteSsh, RemoteVm};
        let providers = [provider("box", ProviderKind::Ssh), provider("hz", ProviderKind::Hetzner)];
        for (kind, id, devcontainer, login_folder, refused) in [
            (Local, None, true, true, None),
            (RemoteSsh, Some("box"), false, false, None),
            (RemoteVm, Some("hz"), false, false, None),
            (RemoteSsh, Some("box"), true, false, Some(ERR_DEVCONTAINER)),
            (RemoteVm, Some("hz"), false, true, Some(ERR_CODEX_LOGIN)),
            (RemoteSsh, Some("hz"), false, false, Some(ERR_PROVIDER_MISSING)),
            (RemoteVm, None, false, false, Some(ERR_PROVIDER_MISSING)),
        ] {
            let target =
                ExecutionTarget { kind, provider_id: id.map(str::to_string), ..Default::default() };
            let checked = check_target(&target, &providers, devcontainer, login_folder);
            assert_eq!(checked.err().map(|e| e.code), refused, "{kind:?} {id:?}");
        }
    }

    // REX-FR-STOR, REX-FR-BULD, PSS-FR-XTGT: the target stays in the local
    // file, damage reads as local, and only a build that the clone holds is
    // offered.
    #[test]
    fn the_target_is_local_to_this_machine_and_damage_reads_as_local() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::fs::RootFs::for_root(dir.path());
        assert_eq!(load_execution_target_from(&root), ExecutionTarget::default());
        assert_eq!(ExecutionTarget::default().image_delivery, ImageDelivery::Auto);
        let target = ExecutionTarget {
            kind: TargetKind::RemoteVm,
            provider_id: Some("hz".to_string()),
            image_delivery: ImageDelivery::Build,
        };
        write_execution_target_to(&root, &target).unwrap();
        assert_eq!(load_execution_target_from(&root), target);
        let local = dir.path().join(".synthesis/local.toml");
        assert!(std::fs::read_to_string(&local).unwrap().contains("remote_vm"));
        std::fs::write(&local, "[execution_target]\nkind = \"elsewhere\"\n").unwrap();
        assert_eq!(load_execution_target_from(&root), ExecutionTarget::default());

        std::fs::write(
            dir.path().join(".synthesis/project.toml"),
            "[dockerImages.claude_code]\ndockerfile = \"docker/Dockerfile\"\n\
             [dockerImages.codex]\ndockerfile = \"Dockerfile\"\nbuildContext = \"../other\"\n",
        )
        .unwrap();
        let builds = remote_builds(&root);
        assert_eq!(builds.keys().collect::<Vec<_>>(), ["claude_code"]);
        assert_eq!(builds["claude_code"].context, ".");
    }
}
