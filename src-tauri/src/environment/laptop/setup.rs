//! What a laptop does for the first use of a host: the tools of the host, and the
//! projects of this computer that the host can clone (`RNV-remote-environments.md`
//! RNV-FR-KTYA, RNV-FR-CIUW).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use git2::Repository;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{Manager, State};

use super::install::{gone, join};
use super::keep::{this_laptop, State as LinkState};
use super::reach::{Failure, Machine};
use super::record::Way;
use super::Environments;
use crate::agentic::SecretString;
use crate::compute::host_tools::{self, Rights};
use crate::compute::setup::missing_tools;
use crate::compute::setup_commands::entered;
use crate::environment::copy::Left;
use crate::environment::protocol::ComesBack;
use crate::global_settings::GlobalSettingsStore;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Docker,
    Linger,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallState {
    Installed,
    /// RNV-FR-SLJD: the service starts again after the work on the host.
    Waits,
    /// RNV-FR-JTQK: `sudo` asks for the password of the user.
    NeedsPassword,
    ByHand,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    state: InstallState,
    #[serde(skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    left: Vec<Left>,
}

impl Installed {
    fn done(state: InstallState, left: Vec<Left>) -> Self {
        Self { state, command: None, left }
    }

    fn by_hand(command: String) -> Self {
        Self { state: InstallState::ByHand, command: Some(command), left: Vec::new() }
    }

    /// The author can also run the command.
    fn needs_password(command: String) -> Self {
        Self { state: InstallState::NeedsPassword, ..Self::by_hand(command) }
    }
}

const LINGER: &str = r#"sudo loginctl enable-linger "$USER""#;
const DOCKER: &str = r#"sudo apt-get update && sudo apt-get install -y docker.io && sudo usermod -aG docker "$USER""#;
/// How long the connection needs to see that the service ended.
const END_LIMIT: Duration = Duration::from_secs(30);

#[tauri::command]
pub async fn install_environment_tools(
    environment: String,
    what: What,
    password: Option<String>,
    all: State<'_, Arc<Environments>>,
) -> Result<Installed, String> {
    let all = all.inner().clone();
    let password = entered(password);
    let installed = install(&all, &environment, what, password.as_ref()).await;
    let code = installed.as_ref().err().map_or("ok", |failure| failure.code.as_str());
    all.log("tools were installed on a host", &environment, None, code);
    installed.map_err(|failure| failure.message)
}

async fn install(
    all: &Arc<Environments>,
    id: &str,
    what: What,
    password: Option<&SecretString>,
) -> Result<Installed, Failure> {
    let record = all.record(id)?;
    let command = if what == What::Docker { DOCKER } else { LINGER };
    let Some(host) = &record.ssh_host else { return Ok(Installed::by_hand(command.to_string())) };
    let app = all.app();
    let running = all.environment(id);
    // The author waits for this act, and approves it where the host asks.
    let asks = |address: Option<&str>| running.show_approval(all, address);
    let machine = all.machines().open(&app, host, &asks).await?;
    match what {
        What::Linger => {
            let password = match (host_tools::rights(&*machine).await?, password) {
                (Rights::Has, _) => None,
                (Rights::Asks, Some(password)) => Some(password),
                (Rights::Asks, None) => return Ok(Installed::needs_password(LINGER.to_string())),
                (Rights::Never, _) => return Ok(Installed::by_hand(LINGER.to_string())),
            };
            host_tools::allow_linger(&*machine, password).await?;
            return Ok(Installed::done(InstallState::Installed, Vec::new()));
        }
        What::Docker => {
            let mut missing = missing_tools(&*machine).await?;
            missing.retain(|tool| tool.starts_with("docker"));
            // Docker can work for a new connection and not for the service, which
            // has its earlier groups.
            if !missing.is_empty() {
                let plan = host_tools::plan(&*machine, &missing).await?;
                let password = match password {
                    _ if plan.possible => None,
                    Some(password) if plan.needs_password => Some(password),
                    None if plan.needs_password => {
                        return Ok(Installed::needs_password(plan.command))
                    }
                    _ => return Ok(Installed::by_hand(plan.command)),
                };
                host_tools::install(&*machine, password).await?;
                super::commands::corrected(all, host);
            }
        }
    }
    drop(machine);
    let ask = |cmd: &'static str, args: Value| {
        let running = running.clone();
        async move {
            let failed = |message: String| Failure::new("environment_failed", message, false);
            running.ask(cmd, args).await.map_err(failed)
        }
    };
    let status = ask("environment_status", json!({})).await?;
    let works = status["turns"].as_array().is_some_and(|turns| !turns.is_empty());
    match restart_of(works, record.way) {
        Restart::Now => {}
        Restart::Refused => {
            return Err(Failure::new(
                "service_update_waits",
                "Docker is installed. A run or a terminal works on the host, so the service still has its earlier rights. Try again when that ends.",
                false,
            ))
        }
        Restart::AfterTheWork => {
            ask("stop_environment", json!({ "keepProjects": true, "whenIdle": true })).await?;
            return Ok(Installed::done(InstallState::Waits, Vec::new()));
        }
    }
    // A new connection has the new group, and so does a service that it starts.
    let machine = all.machines().open(&app, host, &asks).await?;
    ask("stop_environment", json!({ "keepProjects": true })).await?;
    start_again(all, id, machine).await?;
    let left = ask("check_environment", json!({})).await?;
    Ok(Installed::done(InstallState::Installed, serde_json::from_value(left).unwrap_or_default()))
}

#[derive(Debug, PartialEq)]
enum Restart {
    Now,
    AfterTheWork,
    /// Only SSH starts a service that ended, and nobody would.
    Refused,
}

/// RNV-FR-SLJD: when the service can start again.
fn restart_of(works: bool, way: Way) -> Restart {
    match (works, way) {
        (false, _) => Restart::Now,
        (true, Way::DirectOnly) => Restart::Refused,
        (true, _) => Restart::AfterTheWork,
    }
}

async fn start_again(
    all: &Arc<Environments>,
    id: &str,
    machine: Arc<dyn Machine>,
) -> Result<(), Failure> {
    gone(&*machine).await?;
    let (_, laptop) = this_laptop()?;
    join(&*machine, &laptop, ComesBack::default()).await?.outbox.close();
    let running = all.environment(id);
    let ended = async {
        while running.status().state == LinkState::Connected {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let _ = tokio::time::timeout(END_LIMIT, ended).await;
    running.want(all);
    running.ready().await
}

/// RNV-FR-CIUW: a project of this computer that a host can clone.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToClone {
    name: String,
    path: String,
    url: String,
    /// The commits that are on no remote.
    unpushed: usize,
    uncommitted: bool,
}

fn to_clone(name: &str, path: &str) -> Option<ToClone> {
    let repository = Repository::open(Path::new(path)).ok()?;
    let url = {
        let origin = repository.find_remote("origin").ok()?;
        origin.url().ok()?.to_string()
    };
    // The user of an SSH address is no credential.
    let url = match url.starts_with("http") {
        true => crate::github_publication::remotes::strip_credentials(&url),
        false => url,
    };
    let unpushed = || {
        let mut walk = repository.revwalk().ok()?;
        walk.push_head().ok()?;
        walk.hide_glob("refs/remotes/*").ok()?;
        Some(walk.count())
    };
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).exclude_submodules(true);
    let uncommitted =
        repository.statuses(Some(&mut options)).is_ok_and(|statuses| !statuses.is_empty());
    Some(ToClone {
        name: name.to_string(),
        path: path.to_string(),
        url,
        unpushed: unpushed().unwrap_or_default(),
        uncommitted,
    })
}

#[tauri::command]
pub async fn list_projects_to_clone(
    all: State<'_, Arc<Environments>>,
) -> Result<Vec<ToClone>, String> {
    let app = all.app();
    let recents = app.state::<GlobalSettingsStore>().list_recent_projects()?;
    let here = recents.into_iter().filter(|r| !r.missing && !r.path.contains("://"));
    let reads = here.map(|recent| {
        tauri::async_runtime::spawn_blocking(move || to_clone(&recent.name, &recent.path))
    });
    let found = futures_util::future::join_all(reads.collect::<Vec<_>>()).await;
    Ok(found.into_iter().filter_map(|read| read.ok().flatten()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNV-FR-SLJD: an installation ends no work of the host.
    #[test]
    fn a_service_with_work_does_not_start_again_at_once() {
        for (works, way, expected) in [
            (false, Way::Automatic, Restart::Now),
            (false, Way::DirectOnly, Restart::Now),
            (true, Way::Automatic, Restart::AfterTheWork),
            (true, Way::SshOnly, Restart::AfterTheWork),
            (true, Way::DirectOnly, Restart::Refused),
        ] {
            assert_eq!(restart_of(works, way), expected, "{works} {way:?}");
        }
    }

    // RNV-FR-CIUW: what a clone on the host would not have.
    #[test]
    fn a_project_to_clone_says_what_stays_here() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().to_str().unwrap();
        let read = || to_clone("widgets", path);
        assert_eq!(read(), None, "no repository");
        let repository = Repository::init(path).unwrap();
        assert_eq!(read(), None, "no remote");
        repository.remote("origin", "https://me:secret@example.com/acme/widgets.git").unwrap();
        let author = git2::Signature::now("A", "a@example.com").unwrap();
        let commit = |parents: &[&git2::Commit]| {
            let tree = repository.find_tree(repository.index().unwrap().write_tree().unwrap());
            let made = repository
                .commit(Some("HEAD"), &author, &author, "x", &tree.unwrap(), parents)
                .unwrap();
            repository.find_commit(made).unwrap()
        };
        let first = commit(&[]);
        repository.reference("refs/remotes/origin/main", first.id(), true, "").unwrap();
        let clean = read().unwrap();
        assert_eq!(clean.url, "https://example.com/acme/widgets.git");
        assert_eq!((clean.unpushed, clean.uncommitted), (0, false));
        commit(&[&first]);
        std::fs::write(folder.path().join("new"), "x").unwrap();
        let ahead = read().unwrap();
        assert_eq!((ahead.unpushed, ahead.uncommitted), (1, true));
    }
}
