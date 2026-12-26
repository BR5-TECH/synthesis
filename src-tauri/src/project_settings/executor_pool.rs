//! The executor pool of a project (`EXP-executor-pool.md` EXP-FR-POOL,
//! EXP-FR-STOR, PSS-FR-XTGT).
//!
//! Project-local: where one developer runs implementation turns is not a fact
//! of the project, so the value lives in `.synthesis/local.toml`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};

use super::{load_local, update_local};
use crate::agentic::{AgenticIntegrations, AgenticInvocation, CodexAuthMode};
use crate::compute::registry::ProviderRecord;
use crate::compute::{
    ComputeError, ERR_CODEX_LOGIN, ERR_DEVCONTAINER, ERR_POOL_INVALID, ERR_PROVIDER_MISSING,
};
use crate::global_settings::GlobalSettingsStore;
use crate::tools::agent_exec::remote::prepare::BuildSpec;

const POOL_KEY: &str = "executor_pool";
/// EXP-FR-ONET: the section of a project that chose one target.
const EARLIER_KEY: &str = "execution_target";

/// REX-FR-TRGT: the kind of the executor of a turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    #[default]
    Local,
    RemoteSsh,
    RemoteVm,
}

impl TargetKind {
    pub fn of(provider: Option<&ProviderRecord>) -> Self {
        match provider.map(|provider| provider.kind.provisions()) {
            None => TargetKind::Local,
            Some(false) => TargetKind::RemoteSsh,
            Some(true) => TargetKind::RemoteVm,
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

/// One executor of the pool.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PoolMember {
    /// `None` is `this_machine`: the machine that holds the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    /// EXP-FR-CAPA: for `this_machine` alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_runs: Option<u32>,
}

impl PoolMember {
    pub fn provider(id: &str) -> Self {
        Self { provider_id: Some(id.to_string()), max_runs: None }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutorPool {
    #[serde(default)]
    pub image_delivery: ImageDelivery,
    pub executors: Vec<PoolMember>,
}

impl Default for ExecutorPool {
    fn default() -> Self {
        Self { executors: vec![PoolMember::default()], image_delivery: ImageDelivery::Auto }
    }
}

impl ExecutorPool {
    pub fn has_provider(&self) -> bool {
        self.executors.iter().any(|member| member.provider_id.is_some())
    }

    pub fn holds(&self, executor: Option<&str>) -> bool {
        self.executors.iter().any(|member| member.provider_id.as_deref() == executor)
    }
}

/// The section of an earlier build.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EarlierTarget {
    kind: TargetKind,
    #[serde(default)]
    provider_id: Option<String>,
}

/// EXP-FR-STOR, EXP-FR-ONET: the stored pool. A damaged pool reads as this
/// machine alone, so no damage sends source code to another machine.
pub fn load_executor_pool_from(root: &crate::fs::RootFs) -> ExecutorPool {
    let local = load_local(root);
    let delivery = |section: &toml::Value| {
        let value = section.get("imageDelivery").cloned();
        value.and_then(|value| value.try_into().ok()).unwrap_or_default()
    };
    if let Some(section) = local.get(POOL_KEY) {
        let executors = section
            .get("executors")
            .cloned()
            .and_then(|value| value.try_into::<Vec<PoolMember>>().ok())
            .filter(|members| check_shape(members).is_ok())
            .unwrap_or_else(|| ExecutorPool::default().executors);
        return ExecutorPool { executors, image_delivery: delivery(section) };
    }
    let Some(section) = local.get(EARLIER_KEY) else {
        return ExecutorPool::default();
    };
    let member = match section.clone().try_into::<EarlierTarget>() {
        Ok(EarlierTarget { kind, provider_id: Some(id) }) if kind != TargetKind::Local => {
            PoolMember::provider(&id)
        }
        _ => PoolMember::default(),
    };
    ExecutorPool { executors: vec![member], image_delivery: delivery(section) }
}

pub fn write_executor_pool_to(root: &crate::fs::RootFs, pool: &ExecutorPool) -> Result<(), String> {
    let value = toml::Value::try_from(pool)
        .map_err(|error| format!("failed to encode the executor pool: {error}"))?;
    update_local(root, |config| {
        config.insert(POOL_KEY.to_string(), value);
        config.remove(EARLIER_KEY);
        Ok(())
    })
}

/// PMV-FR-TRHG: leave only the executors whose provider this computer knows, and
/// this machine where none is left. Gives how many went away.
pub(crate) fn keep_known(root: &crate::fs::RootFs, known: &[String]) -> Result<usize, String> {
    let mut pool = load_executor_pool_from(root);
    let before = pool.executors.len();
    pool.executors.retain(|member| member.provider_id.as_ref().is_none_or(|id| known.contains(id)));
    let gone = before - pool.executors.len();
    if gone > 0 {
        if pool.executors.is_empty() {
            pool.executors.push(PoolMember::default());
        }
        write_executor_pool_to(root, &pool)?;
    }
    Ok(gone)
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

/// EXP-FR-POOL: one or more executors, and each one at most one time.
fn check_shape(members: &[PoolMember]) -> Result<(), ComputeError> {
    let repeated = members
        .iter()
        .enumerate()
        .any(|(at, member)| members[..at].iter().any(|m| m.provider_id == member.provider_id));
    if members.is_empty() || repeated {
        return Err(ComputeError::new(
            ERR_POOL_INVALID,
            "A project needs one or more executors, and each one is in the list one time.",
        ));
    }
    Ok(())
}

/// REX-FR-REFU: why this project uses no provider, where it cannot.
pub fn provider_refusal(devcontainer: bool, codex_login_folder: bool) -> Option<ComputeError> {
    if devcontainer {
        return Some(ComputeError::new(
            ERR_DEVCONTAINER,
            "A dev container project cannot run on another machine.",
        ));
    }
    codex_login_folder.then(|| {
        ComputeError::new(
            ERR_CODEX_LOGIN,
            "Codex in login folder mode cannot run on another machine. Change it to an access token in Global settings, in the Agentic AI section.",
        )
    })
}

/// EXP-FR-SAVE, REX-FR-REFU: whether the project may store `pool`.
pub fn check_pool(
    pool: &ExecutorPool,
    providers: &[ProviderRecord],
    devcontainer: bool,
    codex_login_folder: bool,
) -> Result<(), ComputeError> {
    check_shape(&pool.executors)?;
    if !pool.has_provider() {
        return Ok(());
    }
    if let Some(refusal) = provider_refusal(devcontainer, codex_login_folder) {
        return Err(refusal);
    }
    let known = |id: &String| providers.iter().any(|provider| &provider.id == id);
    if !pool.executors.iter().filter_map(|member| member.provider_id.as_ref()).all(known) {
        return Err(ComputeError::new(
            ERR_PROVIDER_MISSING,
            "This executor is not in Global settings. Add it there, in the Compute section.",
        ));
    }
    Ok(())
}

/// Whether a work or review turn of the project resolves Codex in login folder
/// mode.
pub fn codex_login_folder<R: Runtime>(app: &AppHandle<R>, project_key: &str) -> bool {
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

/// Whether the agents of the project run in a dev container.
pub fn uses_devcontainer(root: &crate::fs::RootFs) -> bool {
    super::agent_environment::load_agent_environment_from(root).source
        == super::agent_environment::AgentEnvironmentSource::Devcontainer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::registry::ProviderKind;

    fn provider(id: &str, kind: ProviderKind) -> ProviderRecord {
        ProviderRecord { id: id.to_string(), kind, ..Default::default() }
    }

    fn pool(ids: &[Option<&str>]) -> ExecutorPool {
        let member = |id: &Option<&str>| PoolMember {
            provider_id: id.map(str::to_string),
            ..Default::default()
        };
        ExecutorPool { executors: ids.iter().map(member).collect(), ..Default::default() }
    }

    // EXP-FR-POOL, EXP-FR-SAVE, REX-FR-REFU: what a project may store.
    #[test]
    fn a_pool_is_stored_only_where_it_can_run() {
        let providers = [provider("box", ProviderKind::Ssh), provider("hz", ProviderKind::Hetzner)];
        for (ids, devcontainer, login_folder, refused) in [
            (&[None][..], true, true, None),
            (&[None, Some("box"), Some("hz")], false, false, None),
            (&[Some("hz")], false, false, None),
            (&[], false, false, Some(ERR_POOL_INVALID)),
            (&[Some("box"), None, Some("box")], false, false, Some(ERR_POOL_INVALID)),
            (&[None, None], false, false, Some(ERR_POOL_INVALID)),
            (&[None, Some("box")], true, false, Some(ERR_DEVCONTAINER)),
            (&[Some("hz")], false, true, Some(ERR_CODEX_LOGIN)),
            (&[None, Some("gone")], false, false, Some(ERR_PROVIDER_MISSING)),
        ] {
            let checked = check_pool(&pool(ids), &providers, devcontainer, login_folder);
            assert_eq!(checked.err().map(|e| e.code), refused, "{ids:?}");
        }
    }

    // EXP-FR-STOR, EXP-FR-ONET, PSS-FR-XTGT, REX-FR-STOR: the pool stays in the
    // local file, damage reads as this machine, and an earlier single target
    // reads as a pool of one.
    #[test]
    fn the_stored_pool_never_sends_code_away_because_of_damage() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::fs::RootFs::for_root(dir.path());
        assert_eq!(load_executor_pool_from(&root), ExecutorPool::default());
        let local = dir.path().join(".synthesis/local.toml");
        std::fs::create_dir_all(local.parent().unwrap()).unwrap();
        let ship = |ids| ExecutorPool { image_delivery: ImageDelivery::Ship, ..pool(ids) };
        for (text, expected) in [
            (
                "[execution_target]\nkind = \"remote_vm\"\nproviderId = \"hz\"\nimageDelivery = \"ship\"\n",
                ship(&[Some("hz")]),
            ),
            ("[execution_target]\nkind = \"local\"\nproviderId = \"hz\"\n", pool(&[None])),
            ("[execution_target]\nkind = \"elsewhere\"\nproviderId = \"hz\"\n", pool(&[None])),
            ("[executor_pool]\nexecutors = 3\nimageDelivery = \"ship\"\n", ship(&[None])),
            ("[[executor_pool.executors]]\nproviderId = 7\n", pool(&[None])),
            (
                "[executor_pool]\nimageDelivery = \"fly\"\n[[executor_pool.executors]]\nproviderId = \"box\"\n",
                pool(&[Some("box")]),
            ),
        ] {
            std::fs::write(&local, text).unwrap();
            assert_eq!(load_executor_pool_from(&root), expected, "{text}");
        }

        std::fs::write(&local, "[execution_target]\nkind = \"local\"\n").unwrap();
        let mut stored = pool(&[Some("box"), None]);
        stored.executors[1].max_runs = Some(2);
        write_executor_pool_to(&root, &stored).unwrap();
        assert_eq!(load_executor_pool_from(&root), stored);
        assert!(!std::fs::read_to_string(&local).unwrap().contains(EARLIER_KEY));
    }

    // REX-FR-BULD: only a build that the clone holds is offered.
    #[test]
    fn a_machine_builds_only_what_the_clone_holds() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::fs::RootFs::for_root(dir.path());
        std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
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
