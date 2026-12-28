//! A clone with the `git` program of the computer (RNV-FR-CLON, PMV-FR-HZLH,
//! PST-FR-XTVE). It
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
        .map_err(|_| "Git is not installed on this computer.".to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let last = said.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or_default();
    let last = token.map_or(last.to_string(), |token| last.replace(token, "•••"));
    let last = without_credentials(&last);
    Err(format!("Git did not clone the repository. {last}"))
}

/// A text of Git with no user and no password in its URLs.
fn without_credentials(text: &str) -> String {
    static USER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)([a-z][a-z0-9+.-]*://)[^/\s']*@").expect("the pattern is fixed")
    });
    USER.replace_all(text, "$1").into_owned()
}

/// Clone `url` into the new folder `name` of `parent`, with the GitHub token of
/// this computer that fits the URL. A failure leaves no folder.
pub async fn clone_into<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    url: &str,
    parent: &Path,
    name: &str,
) -> Result<std::path::PathBuf, String> {
    use tauri::Manager as _;
    if !parent.is_absolute() || !crate::fs::probe_is_dir(parent) {
        return Err("Select a folder that is there.".into());
    }
    let target = parent.join(name);
    // Only a folder that is made here can be removed after a failure.
    match crate::fs::make_folder(&target) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(format!("{} is there already. Open it.", target.display()));
        }
        Err(error) => return Err(format!("The folder was not made. {error}")),
    }
    let token = (|| {
        let store = app.try_state::<crate::global_settings::GlobalSettingsStore>()?;
        let tokens = app.try_state::<crate::github_tokens::GithubTokens>()?;
        crate::github_tokens::resolve_remote_token(&store, &tokens, "", url).ok().flatten()
    })();
    let started = std::time::Instant::now();
    let cloned = clone(url, &target, token.as_deref(), false).await;
    if cloned.is_err() {
        crate::project::create::remove_new_folder(&target);
    }
    // The URL can hold a password, so no record names it.
    crate::logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        "a repository clone ended",
        crate::log_fields! {
            "ok" => cloned.is_ok(),
            "withToken" => token.is_some(),
            "durationMs" => started.elapsed().as_millis() as u64,
        },
    );
    cloned.map(|()| target)
}

/// PMV-FR-AXCP: get the files of Git LFS from the remote. Gives whether they are
/// there.
pub async fn pull_lfs(repository: &Path, token: Option<&str>) -> bool {
    let mut git = command(token);
    git.current_dir(repository).args(["lfs", "pull"]);
    let done = tokio::time::timeout(LIMIT, git.output()).await;
    matches!(done, Ok(Ok(output)) if output.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_of_git_loses_the_credentials_of_its_urls() {
        for (said, shown) in [
            (
                "unable to access 'https://me:s3cret@h.test/a.git/': 403",
                "unable to access 'https://h.test/a.git/': 403",
            ),
            ("https://token@h.test/a", "https://h.test/a"),
            ("ssh://me:s3cret@h.test/a", "ssh://h.test/a"),
            ("https://me:p@ss@h.test/a", "https://h.test/a"),
            ("git@h.test: Permission denied", "git@h.test: Permission denied"),
        ] {
            assert_eq!(without_credentials(said), shown);
        }
    }
}
