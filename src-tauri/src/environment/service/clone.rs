//! The clone of a repository on the host (RNV-FR-CLON).

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use tauri::Manager;

use super::hub::{failure, Hub};
use crate::environment::repository::{is_same, name_of};

fn refused(message: &str) -> Value {
    failure("clone_failed", message)
}

/// RNV-FR-XGPE: the clone of `url` in the home folder, which is made where it is
/// not there yet.
pub async fn at_home(hub: &Hub, url: &str) -> Result<Value, Value> {
    let name = name_of(url).ok_or_else(|| refused("Enter the URL of a Git repository."))?;
    let home = dirs::home_dir().ok_or_else(|| refused("The user has no home folder."))?;
    match place(&home, &name, url) {
        Place::There(path) => Ok(json!({ "path": path })),
        Place::Free(name) => clone_as(hub, url, &home.to_string_lossy(), &name).await,
    }
}

#[derive(Debug, PartialEq)]
enum Place {
    There(PathBuf),
    Free(String),
}

fn place(home: &Path, name: &str, url: &str) -> Place {
    let names = std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name}-{n}")));
    for name in names {
        let path = home.join(&name);
        if !crate::fs::probe_exists(&path) {
            return Place::Free(name);
        }
        let origin = git2::Repository::open(&path).ok().and_then(|repository| {
            let origin = repository.find_remote("origin").ok()?;
            origin.url().ok().map(str::to_string)
        });
        if origin.is_some_and(|origin| is_same(&origin, url)) {
            return Place::There(path);
        }
    }
    Place::Free(name.to_string())
}

/// Clone `url` into a new folder below `folder`, and give its path.
pub async fn clone(hub: &Hub, url: &str, folder: &str) -> Result<Value, Value> {
    let name = name_of(url).ok_or_else(|| refused("Enter the URL of a Git repository."))?;
    clone_as(hub, url, folder, &name).await
}

async fn clone_as(hub: &Hub, url: &str, folder: &str, name: &str) -> Result<Value, Value> {
    let folder = PathBuf::from(folder);
    if !folder.is_absolute() || !crate::fs::probe_is_dir(&folder) {
        return Err(refused("Choose a folder of the host."));
    }
    let target = folder.join(name);
    if crate::fs::probe_exists(&target) {
        return Err(refused(&format!("{} is there already. Open it.", target.display())));
    }
    let token = hub.app().and_then(|app| {
        let store = app.try_state::<crate::global_settings::GlobalSettingsStore>()?;
        let tokens = app.try_state::<crate::github_tokens::GithubTokens>()?;
        crate::github_tokens::resolve_remote_token(&store, &tokens, "", url).ok().flatten()
    });
    let cloned = crate::git::clone::clone(url, &target, token.as_deref(), false).await;
    cloned.map_err(|message| refused(&message))?;
    hub.log("a repository was cloned", "", "ok");
    Ok(json!({ "path": target }))
}
