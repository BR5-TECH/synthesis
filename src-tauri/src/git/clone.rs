//! A clone with the `git` program of the computer (RNV-FR-CLON, PMV-FR-HZLH). It
//! uses the Git and SSH setup of the user, and asks nobody anything.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(30 * 60);

/// Answers from a variable, so the token is in no argument and in no file.
const HELPER: &str =
    "!f() { echo username=x-access-token; echo \"password=$SYNTHESIS_GIT_TOKEN\"; }; f";

fn command(token: Option<&str>) -> tokio::process::Command {
    let mut git = tokio::process::Command::new("git");
    if let Some(token) = token {
        git.args(["-c", "credential.helper=", "-c"]);
        git.arg(format!("credential.helper={HELPER}"));
        git.env("SYNTHESIS_GIT_TOKEN", token);
    }
    // A question would wait for nobody.
    git.env("GIT_TERMINAL_PROMPT", "0");
    git.env("GIT_ALLOW_PROTOCOL", "https:http:ssh:git:file");
    git.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    git.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
    git
}

/// Clone `url` into the new folder `target`. With `no_checkout`, the caller checks
/// the files out.
pub async fn clone(
    url: &str,
    target: &Path,
    token: Option<&str>,
    no_checkout: bool,
) -> Result<(), String> {
    let mut git = command(token);
    git.args(["clone", "--quiet"]);
    if no_checkout {
        git.arg("--no-checkout");
    }
    git.arg("--").arg(url).arg(target);
    let output = tokio::time::timeout(LIMIT, git.output())
        .await
        .map_err(|_| "The clone did not finish in 30 minutes.".to_string())?
        .map_err(|_| "Git is not installed on the host.".to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let last = said.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or_default();
    let last = token.map_or(last.to_string(), |token| last.replace(token, "•••"));
    Err(format!("Git did not clone the repository. {last}"))
}

/// PMV-FR-AXCP: get the files of Git LFS from the remote. Gives whether they are
/// there.
pub async fn pull_lfs(repository: &Path, token: Option<&str>) -> bool {
    let mut git = command(token);
    git.current_dir(repository).args(["lfs", "pull"]);
    let done = tokio::time::timeout(LIMIT, git.output()).await;
    matches!(done, Ok(Ok(output)) if output.status.success())
}
