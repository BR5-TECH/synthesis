//! The commands of the service itself (`RNV-remote-environments.md` and
//! `RNC-remote-connection.md`, "Contract surface"). No desktop build has them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::hub::{answer, failure, Hub, Outcome};
use super::record::{Direct, Ended};
use super::vault::Mode;
use crate::environment::copy::{self, Bundle, Left};
use crate::environment::pairing::{Code, VALID_MS};

fn text(args: &Value, name: &str) -> String {
    args.get(name).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn refused(message: String) -> Value {
    failure("environment_failed", &message)
}

pub async fn run(hub: &Arc<Hub>, laptop: &str, cmd: &str, args: Value) -> Outcome {
    match cmd {
        "environment_status" => status(hub, laptop),
        "list_environment_folder" => {
            let path = text(&args, "path");
            let files = args.get("files") == Some(&Value::Bool(true));
            let listed =
                tauri::async_runtime::spawn_blocking(move || list_folder(&path, files)).await;
            answer(&listed.map_err(|_| refused("The folder was not read.".to_string()))??)
        }
        "clone_environment_repository" => {
            let (url, folder) = (text(&args, "url"), text(&args, "folder"));
            answer(&super::clone::clone(hub, &url, &folder).await?)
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
            super::end_soon(hub);
            answer(&Value::Null)
        }
        "set_environment_secret_mode" => {
            let mode: Mode = serde_json::from_value(args.get("mode").cloned().unwrap_or_default())
                .map_err(|_| refused("Choose where the key of the secrets is.".to_string()))?;
            hub.secrets.set_mode(mode).map_err(refused)?;
            let home = hub.home.clone();
            let follow = move || super::autostart::follow(&home, mode);
            if let Ok(now) = tauri::async_runtime::spawn_blocking(follow).await {
                hub.set_autostart(now);
            }
            hub.log("the place of the key of the secrets changed", laptop, "ok");
            hub.share_key();
            status(hub, laptop)
        }
        "reset_environment_secrets" => {
            hub.secrets.reset().map_err(refused)?;
            crate::secret_vault::global().forget_cache();
            hub.log("the secrets of the environment were reset", laptop, "ok");
            hub.share_key();
            hub.start_work().await;
            status(hub, laptop)
        }
        "import_environment_settings" => {
            let bundle = args.get("bundle").cloned().unwrap_or_default();
            answer(&import(hub, bundle).await?)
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
            let secret = super::lock(&hub.book).open((hub.now_ms)());
            let code = Code {
                addresses: super::listen::addresses(&direct.address),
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
            status(hub, laptop)
        }
        // RNC-FR-FILE: a command writes its file here, and the laptop takes it.
        "make_environment_export" => answer(&hub.home.make_export().map_err(refused)?),
        "take_environment_export" => {
            hub.home.take_export(&text(&args, "path")).map(|bytes| (true, bytes)).map_err(refused)
        }
        _ => Err(refused("The service has no such command.".to_string())),
    }
}

fn status(hub: &Hub, laptop: &str) -> Outcome {
    let config = hub.config();
    answer(&json!({
        "host": hub.host(),
        "secretMode": hub.secret_mode(),
        "locked": hub.secrets.is_locked(),
        "direct": config.direct,
        "paired": config.is_paired(laptop),
        "addresses": super::listen::addresses(&config.direct.address),
        "openProjects": hub.projects().open,
        "work": super::work::in_progress(hub),
        "autostart": hub.autostart(),
        "endsWithLogin": super::autostart::ends_with_login(),
    }))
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
    let vendors = bundle.vendors();
    copy::unpack(&store, &crate::secret_vault::global(), bundle).map_err(refused)?;
    hub.log("settings of a laptop were copied", "", "ok");
    let mut left = Vec::new();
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
    for event in ["agents-changed", "compute-changed", "github-tokens-changed", "voice-ai-changed"]
    {
        let _ = tauri::Emitter::emit(app, event, ());
    }
    Ok(left)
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
    }
    status(hub, laptop)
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
