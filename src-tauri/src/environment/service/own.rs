//! The commands of the service itself (`RNV-remote-environments.md` and
//! `RNC-remote-connection.md`, "Contract surface"). No desktop build has them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::hub::{answer, failure, Hub, Outcome};
use super::record::{Direct, Ended};
use super::vault::Mode;
use crate::environment::pairing::{Code, VALID_MS};

const OWN: &[&str] = &[
    "environment_status",
    "list_environment_folder",
    "clone_environment_repository",
    "stop_environment_project",
    "stop_environment",
    "set_environment_secret_mode",
    "reset_environment_secrets",
    "list_ended_while_away",
    "create_pairing_code",
    "list_paired_laptops",
    "remove_paired_laptop",
    "set_direct_connections",
];

pub fn is_own(cmd: &str) -> bool {
    OWN.contains(&cmd)
}

fn text(args: &Value, name: &str) -> String {
    args.get(name).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn refused(message: String) -> Value {
    failure("environment_failed", &message)
}

pub async fn run(hub: &Arc<Hub>, laptop: &str, cmd: &str, args: Value) -> Outcome {
    match cmd {
        "environment_status" => status(hub),
        "list_environment_folder" => {
            let path = text(&args, "path");
            let listed = tauri::async_runtime::spawn_blocking(move || list_folder(&path)).await;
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
                for project in hub.projects().open {
                    hub.stop_project(&project).await?;
                }
            }
            super::end_soon(hub);
            answer(&Value::Null)
        }
        "set_environment_secret_mode" => {
            let mode: Mode = serde_json::from_value(args.get("mode").cloned().unwrap_or_default())
                .map_err(|_| refused("Choose where the key of the secrets is.".to_string()))?;
            hub.secrets.set_mode(mode).map_err(refused)?;
            hub.log("the place of the key of the secrets changed", laptop, "ok");
            hub.share_key();
            status(hub)
        }
        "reset_environment_secrets" => {
            hub.secrets.reset().map_err(refused)?;
            crate::secret_vault::global().forget_cache();
            hub.log("the secrets of the environment were reset", laptop, "ok");
            hub.share_key();
            hub.start_work().await;
            status(hub)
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
            hub.end_direct(Some(&id));
            hub.log("a paired laptop was removed", &id, "ok");
            answer(&hub.config().laptops)
        }
        "set_direct_connections" => {
            let direct: Direct =
                serde_json::from_value(args.get("direct").cloned().unwrap_or_default())
                    .map_err(|_| refused("Give an address and a port.".to_string()))?;
            set_direct(hub, direct).await
        }
        _ => Err(refused("The service has no such command.".to_string())),
    }
}

fn status(hub: &Hub) -> Outcome {
    let config = hub.config();
    answer(&json!({
        "host": hub.host(),
        "secretMode": hub.secret_mode(),
        "locked": hub.secrets.is_locked(),
        "direct": config.direct,
        "addresses": super::listen::addresses(&config.direct.address),
        "openProjects": hub.projects().open,
        "work": super::work::in_progress(hub),
    }))
}

/// RNC-FR-DOFF: the new setup is stored only where the service can listen on it.
async fn set_direct(hub: &Arc<Hub>, direct: Direct) -> Outcome {
    let before = hub.config().direct;
    if direct.enabled && (!before.enabled || before != direct) {
        super::listen::try_address(&direct, &before)
            .await
            .map_err(|message| failure("direct_address_not_usable", &message))?;
    }
    if before != direct {
        hub.change_config(|config| config.direct = direct.clone()).map_err(refused)?;
        hub.end_direct(None);
        hub.direct_changed.notify_one();
        hub.log("direct connections changed", "", if direct.enabled { "on" } else { "off" });
    }
    status(hub)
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
fn list_folder(path: &str) -> Result<Value, Value> {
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
    }))
}
