//! The clone of a repository on the host (RNV-FR-CLON).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::Manager;

use super::hub::{failure, Hub};
use crate::environment::host::repository::{is_same, name_of};

const LIMIT: Duration = Duration::from_secs(30 * 60);

/// Answers from a variable, so the token is in no argument and in no file.
const HELPER: &str =
    "!f() { echo username=x-access-token; echo \"password=$SYNTHESIS_GIT_TOKEN\"; }; f";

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
    run(url, &target, token.as_deref()).await?;
    hub.log("a repository was cloned", "", "ok");
    Ok(json!({ "path": target }))
}

async fn run(url: &str, target: &Path, token: Option<&str>) -> Result<(), Value> {
    let mut git = tokio::process::Command::new("git");
    if let Some(token) = token {
        git.args(["-c", "credential.helper=", "-c"]);
        git.arg(format!("credential.helper={HELPER}"));
        git.env("SYNTHESIS_GIT_TOKEN", token);
    }
    git.args(["clone", "--quiet", "--"]).arg(url).arg(target);
    // A question would wait for nobody.
    git.env("GIT_TERMINAL_PROMPT", "0");
    git.env("GIT_ALLOW_PROTOCOL", "https:http:ssh:git:file");
    git.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    git.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
    let output = tokio::time::timeout(LIMIT, git.output())
        .await
        .map_err(|_| refused("The clone did not finish in 30 minutes."))?
        .map_err(|_| refused("Git is not installed on the host."))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let last = said.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or_default();
    let last = token.map_or(last.to_string(), |token| last.replace(token, "•••"));
    Err(refused(&format!("Git did not clone the repository. {last}")))
}
