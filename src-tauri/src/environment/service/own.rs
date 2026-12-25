//! The commands of the service itself (`RNV-remote-environments.md` and
//! `RNC-remote-connection.md`, "Contract surface"). No desktop build has them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::hub::{answer, failure, Hub, Outcome};
use super::place;
use super::record::{Direct, Ended};
use super::vault::Mode;
use crate::environment::copy::{self, Bundle, Left};
use crate::environment::pairing::{Code, VALID_MS};
use crate::tailscale;

fn text(args: &Value, name: &str) -> String {
    args.get(name).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn refused(message: String) -> Value {
    failure("environment_failed", &message)
}

pub async fn run(hub: &Arc<Hub>, laptop: &str, cmd: &str, args: Value) -> Outcome {
    match cmd {
        "environment_status" => status(hub, laptop).await,
        "list_environment_folder" => {
            let path = text(&args, "path");
            let files = args.get("files") == Some(&Value::Bool(true));
            let listed =
                tauri::async_runtime::spawn_blocking(move || list_folder(&path, files)).await;
            answer(&listed.map_err(|_| refused("The folder was not read.".to_string()))??)
        }
        "clone_environment_repository" => {
            let (url, folder) = (text(&args, "url"), text(&args, "folder"));
            // RNV-FR-XGPE.
            answer(&match folder.is_empty() {
                true => super::clone::at_home(hub, &url).await?,
                false => super::clone::clone(hub, &url, &folder).await?,
            })
        }
        "create_environment_folder" => {
            let (folder, name) = (text(&args, "folder"), text(&args, "name"));
            answer(&json!({ "path": make_folder(&folder, &name)? }))
        }
        "stop_environment_project" => {
            hub.stop_project(&text(&args, "project")).await?;
            answer(&Value::Null)
        }
        "stop_environment" => {
            // RNC-FR-UPDT: before an update the projects stay in the list, so the
            // next service opens them and goes on with their runs.
            if args.get("keepProjects") != Some(&Value::Bool(true)) {
                // One project that does not close holds up no other one.
                for project in hub.projects().open {
                    if hub.stop_project(&project).await.is_err() {
                        hub.log("a project did not close before the end", laptop, "not_closed");
                    }
                }
            }
            // RNV-FR-SLJD: the work of the host comes first.
            if args.get("whenIdle") == Some(&Value::Bool(true)) {
                hub.end_when_idle();
                return answer(&Value::Null);
            }
            super::end_soon(hub);
            answer(&Value::Null)
        }
        "set_environment_secret_mode" => {
            let mode: Mode = serde_json::from_value(args.get("mode").cloned().unwrap_or_default())
                .map_err(|_| refused("Choose where the key of the secrets is.".to_string()))?;
            hub.secrets.set_mode(mode).map_err(refused)?;
            follow_autostart(hub).await;
            hub.log("the place of the key of the secrets changed", laptop, "ok");
            hub.share_key();
            status(hub, laptop).await
        }
        "reset_environment_secrets" => {
            hub.secrets.reset().map_err(refused)?;
            crate::secret_vault::global().forget_cache();
            hub.log("the secrets of the environment were reset", laptop, "ok");
            hub.share_key();
            hub.start_work().await;
            status(hub, laptop).await
        }
        "import_environment_settings" => {
            let bundle = args.get("bundle").cloned().unwrap_or_default();
            answer(&import(hub, bundle).await?)
        }
        // RNV-FR-KTYA: after an installation on the host.
        "check_environment" => answer(&check(hub, None).await),
        "check_environment_work" => {
            let copies = args.get("copies").cloned().unwrap_or_default();
            let copies = serde_json::from_value(copies).unwrap_or_default();
            answer(&super::work::left_here(hub, copies).await)
        }
        "list_ended_while_away" => {
            let project = text(&args, "project");
            let rows = hub.change_projects(|p| p.take_unseen(&project, laptop));
            answer(&with_titles(hub, rows))
        }
        "create_pairing_code" => {
            let direct = hub.config().direct;
            if !direct.enabled {
                return Err(failure(
                    "direct_connections_off",
                    "Turn direct connections on before you pair a laptop.",
                ));
            }
            // A code with no address pairs nobody.
            place::to_set_up(&direct.address, tailscale::read_again)
                .await
                .map_err(|message| failure("direct_address_not_usable", &message))?;
            let secret = super::lock(&hub.book).open((hub.now_ms)());
            let code = Code {
                addresses: place::addresses(&direct.address, &tailscale::now().await),
                port: direct.port,
                environment: hub.identity.id(),
                secret,
            };
            hub.log("a pairing code was made", laptop, "ok");
            answer(&json!({ "code": code.to_text(), "validMs": VALID_MS }))
        }
        "list_paired_laptops" => answer(&hub.config().laptops),
        "remove_paired_laptop" => {
            let id = text(&args, "laptop");
            hub.change_config(|config| config.laptops.retain(|known| known.id != id))
                .map_err(refused)?;
            hub.end_direct(Some(&id), laptop);
            hub.log("a paired laptop was removed", &id, "ok");
            answer(&hub.config().laptops)
        }
        "set_direct_connections" => {
            let direct: Direct =
                serde_json::from_value(args.get("direct").cloned().unwrap_or_default())
                    .map_err(|_| refused("Give an address and a port.".to_string()))?;
            set_direct(hub, laptop, direct).await
        }
        // RNC-FR-PSSH: a laptop reached this command with the rights of the user
        // or with a key that is paired already.
        "pair_connected_laptop" => {
            let (id, name, now) = (laptop.to_string(), hub.name_of(laptop), (hub.now_ms)());
            hub.change_config(|config| config.note_laptop(&id, &name, now)).map_err(refused)?;
            hub.log("a laptop was paired through its connection", laptop, "ok");
            status(hub, laptop).await
        }
        // RNC-FR-FILE: a command writes its file here, and the laptop takes it.
        "make_environment_export" => answer(&hub.home.make_export().map_err(refused)?),
        "take_environment_export" => {
            hub.home.take_export(&text(&args, "path")).map(|bytes| (true, bytes)).map_err(refused)
        }
        _ => Err(refused("The service has no such command.".to_string())),
    }
}

async fn status(hub: &Hub, laptop: &str) -> Outcome {
    let config = hub.config();
    let tailnet = tailscale::now().await;
    if let Some(app) = hub.app() {
        tailscale::note(app, &tailnet);
    }
    let docker = hub.call_own("load_docker_backend", json!({})).await.unwrap_or_default();
    answer(&json!({
        "dockerWorks": docker["state"] == json!("verified"),
        "host": hub.host(),
        "secretMode": hub.secret_mode(),
        "locked": hub.secrets.is_locked(),
        "direct": config.direct,
        "paired": config.is_paired(laptop),
        "addresses": place::addresses(&config.direct.address, &tailnet),
        "tailscale": tailnet.state,
        "openProjects": hub.projects().open,
        "work": super::work::in_progress(hub),
        "turns": super::work::in_a_turn(hub),
        "autostart": hub.autostart(),
        "endsWithLogin": super::autostart::ends_with_login(),
    }))
}

/// RNV-FR-COPY: Docker is a fact of the host, so the host finds its own. A backend
/// that the author verified stays as it is.
pub async fn find_docker(hub: &Arc<Hub>) -> Result<(), String> {
    let known = hub.call_own("load_docker_backend", json!({})).await.unwrap_or_default();
    if known["state"] == json!("verified") {
        return Ok(());
    }
    let found = hub.call_own("detect_docker_cli_binary", json!({})).await.unwrap_or_default();
    let config = match found["path"].as_str() {
        Some(path) => json!({ "mode": "docker_cli", "endpoint": "automatic", "cliPath": path }),
        None => return Err("not_found".to_string()),
    };
    let checked = hub.call_own("verify_docker_backend", json!({ "config": config })).await;
    checked.map(|_| ()).map_err(|error| {
        let code = error.as_str().unwrap_or_default().split(':').next().unwrap_or_default();
        hub.log("Docker does not work on this host yet", "", code);
        code.to_string()
    })
}

/// RNV-FR-COPY: take the settings of a laptop, and then look for each CLI agent
/// on this host. The answer names those that do not work here.
async fn import(hub: &Arc<Hub>, bundle: Value) -> Result<Vec<Left>, Value> {
    use tauri::Manager;
    // The text of the error can hold a part of the bundle.
    let bundle: Bundle = serde_json::from_value(bundle)
        .map_err(|_| refused("The settings of the laptop cannot be read.".to_string()))?;
    let app = hub.app().ok_or_else(|| refused("The service is not ready.".to_string()))?;
    let store = app.state::<crate::global_settings::GlobalSettingsStore>();
    // A new token changes nothing of the program that the host has.
    let vendors = if bundle.secrets_only { Vec::new() } else { bundle.vendors() };
    copy::unpack(&store, &crate::secret_vault::global(), bundle).map_err(refused)?;
    hub.log("settings of a laptop were copied", "", "ok");
    let left = check(hub, Some(vendors)).await;
    for event in ["agents-changed", "compute-changed", "github-tokens-changed", "voice-ai-changed"]
    {
        let _ = tauri::Emitter::emit(app, event, ());
    }
    Ok(left)
}

/// Look for Docker, and for each agent of `vendors`. With `None`, look for each
/// agent that is not verified here. The answer names what does not work.
async fn check(hub: &Arc<Hub>, vendors: Option<Vec<String>>) -> Vec<Left> {
    use tauri::Manager;
    let Some(app) = hub.app() else { return Vec::new() };
    let store = app.state::<crate::global_settings::GlobalSettingsStore>();
    let vendors = vendors.unwrap_or_else(|| copy::not_verified(&store));
    let mut left = Vec::new();
    if let Err(code) = find_docker(hub).await {
        left.push(Left { name: "Docker".to_string(), reason: format!("docker_{code}") });
    }
    for (vendor, mut config) in copy::checks(&store, &vendors) {
        let found = hub.call_own("detect_agentic_cli_binary", json!({ "vendor": vendor })).await;
        config["path"] = found.map(|mut found| found["path"].take()).unwrap_or_default();
        let checked = hub
            .call_own("verify_agentic_integration", json!({ "vendor": vendor, "config": config }))
            .await;
        if let Err(error) = checked {
            let code = error.as_str().unwrap_or_default().split(':').next().unwrap_or_default();
            hub.log("a copied agent does not work on this host", "", code);
            left.push(Left { name: vendor, reason: code.to_string() });
        }
    }
    left
}

/// RNV-FR-HLOG: bring the start with the computer in line with the settings.
pub async fn follow_autostart(hub: &Arc<Hub>) {
    let (home, wanted) = (hub.home.clone(), hub.wants_autostart());
    let follow = move || super::autostart::follow(&home, wanted);
    if let Ok(now) = tauri::async_runtime::spawn_blocking(follow).await {
        hub.set_autostart(now);
    }
}

const LISTEN_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

/// RNC-FR-DOFF: the new setup is stored only where the service can listen on it.
async fn set_direct(hub: &Arc<Hub>, laptop: &str, direct: Direct) -> Outcome {
    let before = hub.config().direct;
    if direct.enabled && (!before.enabled || before != direct) {
        super::listen::try_address(&direct, &before)
            .await
            .map_err(|message| failure("direct_address_not_usable", &message))?;
    }
    if before != direct {
        hub.change_config(|config| config.direct = direct.clone()).map_err(refused)?;
        hub.end_direct(None, laptop);
        hub.listens.send_replace(false);
        hub.direct_changed.notify_one();
        // The next thing is a laptop that connects, so the port is open first.
        if direct.enabled {
            let mut listens = hub.listens.subscribe();
            let open = listens.wait_for(|listens| *listens);
            let _ = tokio::time::timeout(LISTEN_LIMIT, open).await;
        }
        hub.log("direct connections changed", "", if direct.enabled { "on" } else { "off" });
        follow_autostart(hub).await;
    }
    status(hub, laptop).await
}

fn with_titles(hub: &Hub, mut rows: Vec<Ended>) -> Vec<Ended> {
    let Some(app) = hub.app() else { return rows };
    for row in &mut rows {
        let run = crate::project_scope::context::run_in(&row.project, || {
            crate::graduation::load_run(app, &row.run_id)
        });
        // The author can have removed the run on another laptop.
        row.title = run.map(|run| run.listing_name().to_string()).unwrap_or_default();
    }
    rows.retain(|row| !row.title.is_empty());
    rows
}

/// RNV-FR-FLDR: a new folder for a new project.
fn make_folder(folder: &str, name: &str) -> Result<String, Value> {
    let name = name.trim();
    let plain = !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', '\0']);
    let folder = Path::new(folder);
    if !plain || !folder.is_absolute() || !crate::fs::probe_is_dir(folder) {
        return Err(refused("Enter a name for the folder.".to_string()));
    }
    // A project is the repository around its folder, so it would not be the new one.
    if folder.ancestors().any(|above| crate::fs::probe_exists(&above.join(".git"))) {
        return Err(refused("Choose a folder outside a Git repository.".to_string()));
    }
    let path = folder.join(name);
    if crate::fs::probe_exists(&path) {
        return Err(refused(format!(
            "{} is there already. Open it, or use another name.",
            path.display()
        )));
    }
    crate::fs::make_folder(&path)
        .map_err(|error| refused(format!("The folder was not made. {error}")))?;
    Ok(path.to_string_lossy().into_owned())
}

/// RNV-FR-FLDR: the folders in one folder of the host. An empty path is the home
/// folder.
fn list_folder(path: &str, files: bool) -> Result<Value, Value> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let wanted = match path.trim() {
        "" | "~" => home.clone(),
        rest => match rest.strip_prefix("~/") {
            Some(below) => home.join(below),
            None => PathBuf::from(rest),
        },
    };
    let folder = crate::fs::list_user_folder(&wanted)
        .map_err(|_| failure("folder_not_readable", "This folder cannot be read."))?;
    let is_repository = |folder: &Path| crate::fs::probe_exists(&folder.join(".git"));
    let folders: Vec<Value> = folder
        .folders
        .iter()
        .map(|name| json!({ "name": name, "repository": is_repository(&folder.path.join(name)) }))
        .collect();
    Ok(json!({
        "path": folder.path,
        "parent": folder.path.parent(),
        "home": home,
        "repository": is_repository(&folder.path),
        "folders": folders,
        "files": if files { folder.files } else { Vec::new() },
    }))
}
