//! The clone of a repository on the host (RNV-FR-CLON).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::Manager;

use super::hub::{failure, Hub};

const LIMIT: Duration = Duration::from_secs(30 * 60);

/// Answers from a variable, so the token is in no argument and in no file.
const HELPER: &str =
    "!f() { echo username=x-access-token; echo \"password=$SYNTHESIS_GIT_TOKEN\"; }; f";

/// The name of the folder that a URL gives.
pub fn name_of(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let last = url.rsplit(['/', ':']).next()?;
    let name = last.strip_suffix(".git").unwrap_or(last);
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    let good = !name.is_empty() && !name.starts_with(['.', '-']) && name.chars().all(plain);
    good.then(|| name.to_string())
}

fn refused(message: &str) -> Value {
    failure("clone_failed", message)
}

/// Clone `url` into a new folder below `folder`, and give its path.
pub async fn clone(hub: &Hub, url: &str, folder: &str) -> Result<Value, Value> {
    let name = name_of(url).ok_or_else(|| refused("Enter the URL of a Git repository."))?;
    let folder = PathBuf::from(folder);
    if !folder.is_absolute() || !crate::fs::probe_is_dir(&folder) {
        return Err(refused("Choose a folder of the host."));
    }
    let target = folder.join(&name);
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

#[cfg(test)]
mod tests {
    use super::*;

    // RNV-FR-CLON: the folder has the name of the repository, and no URL can
    // name a place outside the chosen folder or an option of git.
    #[test]
    fn a_url_names_one_folder() {
        for (url, name) in [
            ("https://github.com/acme/widgets.git", Some("widgets")),
            ("git@github.com:acme/widgets", Some("widgets")),
            ("https://github.com/acme/widgets/", Some("widgets")),
            ("https://github.com/acme/..", None),
            ("https://github.com/acme/-x", None),
            ("https://github.com/acme/a b", None),
            ("", None),
        ] {
            assert_eq!(name_of(url).as_deref(), name, "{url}");
        }
    }
}
