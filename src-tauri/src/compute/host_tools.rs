//! The tools of a host that the author has (REX-FR-QMXA). The application
//! installs them only on an act of the author, as `root` or with `sudo`. Where
//! `sudo` asks for a password, the author enters it for that one act (REX-FR-HWBP).

use std::time::Duration;

use serde::Serialize;

use super::setup::INSTALL_TOOLS;
use super::shell::{capture, quote, Input, OutputSink, RemoteShell};
use super::{ComputeError, ERR_SUDO_PASSWORD, ERR_SUDO_PERMISSION, ERR_TOOL_MISSING};
use crate::agentic::SecretString;
use crate::tools::agent_exec::remote::Tail;

const LIMIT: Duration = Duration::from_secs(15 * 60);

/// What the connection test says of missing tools.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostInstall {
    /// The application can install them with no more help.
    pub possible: bool,
    /// The application can install them with the password of the user.
    pub needs_password: bool,
    /// What the author can run on the host.
    pub command: String,
}

/// The rights and the package program of the host.
const PROBE: &str = r#"for m in apt-get dnf; do command -v $m >/dev/null 2>&1 && { echo "$m"; break; }; done
if [ "$(id -u)" = 0 ] || sudo -n true >/dev/null 2>&1; then echo rights
elif command -v sudo >/dev/null 2>&1; then echo asks; fi
exit 0"#;

/// `sudo` reads one line of the standard input as the password. It uses no earlier
/// one that it remembers, so the line never reaches the program that it starts.
const WITH_PASSWORD: &str = "LC_ALL=C sudo -k -S -p ''";

/// Run a script as the administrator. `$1` in it is the user of the connection.
fn as_root(script: &str, asks: bool) -> String {
    let words = format!(r#"sh -c {} sh "$(id -un)""#, quote(script));
    let sudo = if asks { WITH_PASSWORD } else { "sudo -n" };
    format!(r#"if [ "$(id -u)" = 0 ]; then {words}; else {sudo} {words}; fi"#)
}

/// REX-FR-HWBP: the password goes on the standard input, and in no argument.
fn line_of(password: &SecretString) -> Input {
    Input::Bytes(format!("{}\n", password.expose()).into_bytes())
}

/// REX-FR-YCNV: one try with the password, before anything changes. `sudo` asks for
/// a refused one again and finds the end of its input, so most hosts count two
/// failed logins.
async fn check_password(
    shell: &dyn RemoteShell,
    password: &SecretString,
) -> Result<(), ComputeError> {
    let refused = || {
        ComputeError::new(
            ERR_SUDO_PASSWORD,
            "The host did not accept the password. Nothing was changed. Enter it again.",
        )
    };
    // A second line would be a second try.
    if password.expose().contains(['\n', '\r', '\0']) {
        return Err(refused());
    }
    let tried = capture(shell, &format!("{WITH_PASSWORD} true"), line_of(password)).await?;
    if tried.status == 0 {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&tried.stderr).to_lowercase();
    // The words of `sudo` and of `sudo-rs`, which newer hosts have.
    let words = ["password", "authentication", "try again", "pam error"];
    Err(match words.iter().any(|word| said.contains(word)) {
        true => refused(),
        false => ComputeError::new(
            ERR_SUDO_PERMISSION,
            "Your user is not permitted to use `sudo` on this host. Ask its administrator to run the command that is shown here.",
        ),
    })
}

/// REX-FR-QMXA: the packages, then Docker, then the group of the user. The group
/// comes also where Docker did not start, because the author can start it.
fn install_script(asks: bool) -> String {
    let script = format!(
        r#"( {INSTALL_TOOLS}
command -v systemctl >/dev/null 2>&1 && systemctl enable --now docker >/dev/null 2>&1 || true )
s=$?
if [ "$1" != root ] && getent group docker >/dev/null 2>&1; then usermod -aG docker "$1" || s=$?; fi
exit $s"#
    );
    as_root(&script, asks)
}

/// The package of each tool that [`super::setup::CHECK_TOOLS`] can miss.
fn package(tool: &str, manager: &str) -> Option<&'static str> {
    Some(match (tool, manager) {
        ("docker", "apt-get") => "docker.io",
        ("docker", _) => "docker",
        ("pkill", "apt-get") => "procps",
        ("pkill", _) => "procps-ng",
        ("timeout" | "base64" | "sha256sum", _) => "coreutils",
        ("tmux", _) => "tmux",
        ("git", _) => "git",
        ("tar", _) => "tar",
        // Docker is there, and the user cannot use it.
        _ => return None,
    })
}

/// The command for an author who installs the tools.
fn command(missing: &[String], manager: Option<&str>) -> String {
    let Some(manager) = manager else {
        let tools: Vec<&str> =
            missing.iter().map(|t| if t == "docker-access" { "docker" } else { t }).collect();
        return format!("# Install with the package program of the host: {}", tools.join(" "));
    };
    let mut packages: Vec<&str> = missing.iter().filter_map(|t| package(t, manager)).collect();
    packages.dedup();
    let mut steps = Vec::new();
    if !packages.is_empty() {
        if manager == "apt-get" {
            steps.push("sudo apt-get update".to_string());
        }
        steps.push(format!("sudo {manager} install -y {}", packages.join(" ")));
    }
    if missing.iter().any(|tool| tool.starts_with("docker")) {
        steps.push("sudo systemctl enable --now docker".to_string());
        steps.push(r#"sudo usermod -aG docker "$USER""#.to_string());
    }
    steps.join(" && ")
}

/// How the missing tools can come to the host.
pub async fn plan(
    shell: &dyn RemoteShell,
    missing: &[String],
) -> Result<HostInstall, ComputeError> {
    let probed = capture(shell, PROBE, Input::None).await?;
    let text = probed.text().to_string();
    let manager = text.lines().find(|line| matches!(*line, "apt-get" | "dnf"));
    let has = |word: &str| manager == Some("apt-get") && text.lines().any(|line| line == word);
    Ok(HostInstall {
        possible: has("rights"),
        needs_password: has("asks"),
        command: command(missing, manager),
    })
}

/// Install the tools. A group counts only in a new connection.
pub async fn install(
    shell: &dyn RemoteShell,
    password: Option<&SecretString>,
) -> Result<(), ComputeError> {
    run(shell, &install_script(password.is_some()), password, "The installation").await
}

/// RNV-FR-KTYA: let the services of the user run with no login.
pub async fn allow_linger(
    shell: &dyn RemoteShell,
    password: Option<&SecretString>,
) -> Result<(), ComputeError> {
    let script = as_root(r#"loginctl enable-linger "$1""#, password.is_some());
    run(shell, &script, password, "The change").await
}

/// What the application can do with the rights that it finds.
#[derive(Debug)]
pub enum Act<'a> {
    Go(Option<&'a SecretString>),
    /// RNV-FR-JTQK: the author must enter the password first.
    NeedsPassword,
    ByHand,
}

/// REX-FR-HWBP: a password goes only to a host that asks for it.
pub fn act_with(rights: Rights, password: Option<&SecretString>) -> Act<'_> {
    match (rights, password) {
        (Rights::Has, _) => Act::Go(None),
        (Rights::Asks, Some(password)) => Act::Go(Some(password)),
        (Rights::Asks, None) => Act::NeedsPassword,
        (Rights::Never, _) => Act::ByHand,
    }
}

impl HostInstall {
    pub fn rights(&self) -> Rights {
        match (self.possible, self.needs_password) {
            (true, _) => Rights::Has,
            (false, true) => Rights::Asks,
            (false, false) => Rights::Never,
        }
    }
}

/// How the application gets the rights of an administrator on a host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rights {
    Has,
    /// With the password of the user.
    Asks,
    Never,
}

pub async fn rights(shell: &dyn RemoteShell) -> Result<Rights, ComputeError> {
    let probed = capture(shell, PROBE, Input::None).await?;
    let text = probed.text();
    let has = |word: &str| text.lines().any(|line| line == word);
    Ok(match (has("rights"), has("asks")) {
        (true, _) => Rights::Has,
        (false, true) => Rights::Asks,
        (false, false) => Rights::Never,
    })
}

async fn run(
    shell: &dyn RemoteShell,
    script: &str,
    password: Option<&SecretString>,
    what: &str,
) -> Result<(), ComputeError> {
    if let Some(password) = password {
        check_password(shell, password).await?;
    }
    let mut tail = Tail::default();
    let input = password.map_or(Input::None, line_of);
    let work = shell.run(script, input, &mut tail as &mut dyn OutputSink);
    let ended = tokio::time::timeout(LIMIT, work).await;
    let failed = |why: &str| {
        let message = format!("{what} on the host {why}.{}", tail.cause(&[]));
        ComputeError::new(ERR_TOOL_MISSING, message)
    };
    match ended {
        Ok(Ok(0)) => Ok(()),
        Ok(Ok(status)) => Err(failed(&format!("failed (exit {status})"))),
        Ok(Err(error)) => Err(error),
        Err(_) => Err(failed("did not finish in time")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // REX-FR-QMXA: what an author runs by hand names the packages of the host.
    #[test]
    fn the_command_installs_only_what_is_missing() {
        for (missing, manager, expected) in [
            (
                &["tmux", "docker"][..],
                Some("apt-get"),
                r#"sudo apt-get update && sudo apt-get install -y tmux docker.io && sudo systemctl enable --now docker && sudo usermod -aG docker "$USER""#,
            ),
            (
                &["pkill", "timeout", "base64"],
                Some("dnf"),
                "sudo dnf install -y procps-ng coreutils",
            ),
            (
                &["docker-access"],
                Some("apt-get"),
                r#"sudo systemctl enable --now docker && sudo usermod -aG docker "$USER""#,
            ),
            (
                &["tmux", "docker"],
                None,
                "# Install with the package program of the host: tmux docker",
            ),
        ] {
            let missing: Vec<String> = missing.iter().map(|tool| tool.to_string()).collect();
            assert_eq!(command(&missing, manager), expected);
        }
    }
}
