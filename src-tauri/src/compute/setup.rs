//! The setup of a machine: which tools a turn needs, how a VM gets them, and
//! the setup of a new VM before its first turn (CPV-FR-JHUQ, REX-FR-TOOL,
//! REX-FR-INST).

use std::time::Duration;

use super::shell::{capture, quote, Input, OutputSink, RemoteShell};
use super::{ComputeError, ERR_CANCELLED, ERR_SETUP};
use crate::tools::agent_exec::remote::{with_elapsed, Tail};

/// REX-FR-TOOL: prints the name of each tool that the machine lacks.
pub(crate) const CHECK_TOOLS: &str = r#"for t in tmux git docker tar timeout pkill base64 sha256sum; do command -v "$t" >/dev/null 2>&1 || echo "$t"; done
if command -v docker >/dev/null 2>&1 && ! docker info >/dev/null 2>&1; then echo docker-access; fi"#;

/// REX-FR-INST: the one install procedure of a provisioned VM. It holds no
/// secret. A first boot can still run its own package work, so it waits.
pub(crate) const INSTALL_TOOLS: &str = r#"set -e
export DEBIAN_FRONTEND=noninteractive
if command -v cloud-init >/dev/null 2>&1; then cloud-init status --wait >/dev/null 2>&1 || true; fi
has() { command -v "$1" >/dev/null 2>&1; }
apt() {
  n=1
  until apt-get -o DPkg::Lock::Timeout=600 "$@"; do
    [ "$n" -lt 3 ] || return 1
    n=$((n + 1))
    sleep "${RETRY_PAUSE:-10}"
  done
}
need=""
has tmux || need="$need tmux"
has git || need="$need git"
has tar || need="$need tar"
has pkill || need="$need procps"
{ has timeout && has base64 && has sha256sum; } || need="$need coreutils"
[ -s "${CA_FILE:-/etc/ssl/certs/ca-certificates.crt}" ] || need="$need ca-certificates"
plugins=""
if ! has docker; then
  need="$need docker.io"
  plugins="docker-buildx"
elif ! docker buildx version >/dev/null 2>&1; then
  plugins="docker-buildx-plugin docker-buildx"
fi
if [ -n "$need$plugins" ]; then
  has apt-get || { echo "The image has no apt-get. Choose an Ubuntu or Debian image." >&2; exit 1; }
  apt update -q
  for p in $plugins; do
    if apt-cache show "$p" >/dev/null 2>&1; then need="$need $p"; break; fi
  done
  [ -z "$need" ] || apt install -y -q $need
fi
docker info >/dev/null 2>&1 || systemctl start docker"#;

/// What each new VM must have. The first line that fails says why. Not each
/// distribution has a package of `buildx`, and a build then uses the classic
/// builder (REX-FR-BULD).
macro_rules! verify {
    ($first:literal) => {
        concat!(
            "fail() { echo \"$1\" >&2; exit 1; }\n",
            $first,
            r#"[ -f /var/lib/synthesis/born ] || fail "The start-up configuration of the VM did not finish."
for t in tmux git docker tar timeout pkill base64 sha256sum; do
  command -v "$t" >/dev/null 2>&1 || fail "The VM lacks $t after the installation."
done
n=0
until docker info >/dev/null 2>&1; do
  n=$((n + 1))
  [ "$n" -lt 30 ] || fail "Docker does not run on the VM."
  sleep 1
done
free=$(df -Pk / | tail -n 1 | tr -s ' ' | cut -d' ' -f4)
[ "$free" -ge 10485760 ] || fail "The VM has less than 10 GB of free disk. Choose a larger server type."
"#
        )
    };
}

/// CPV-FR-JHUQ: what the VM of a run must have.
pub(crate) const VERIFY: &str = verify!(
    r#"systemctl is-active --quiet synthesis-watchdog.timer || fail "The watchdog of the VM does not run."
"#
);

/// CLH-FR-KUXD: what a cloud host must have. The service needs this glibc.
pub(crate) const VERIFY_HOST: &str = verify!(
    r#"glibc=$(getconf GNU_LIBC_VERSION 2>/dev/null | tr -dc '0-9.')
[ "$(printf '%s\n' 2.35 "$glibc" | sort -V | head -n 1)" = 2.35 ] || fail "The image of the VM is too old for the service. It needs Ubuntu 22.04 or Debian 12."
"#
);

const INSTALL_LIMIT: Duration = Duration::from_secs(15 * 60);
const VERIFY_LIMIT: Duration = Duration::from_secs(2 * 60);

/// The tools the machine lacks, one name each.
pub(crate) async fn missing_tools(shell: &dyn RemoteShell) -> Result<Vec<String>, ComputeError> {
    let answer = capture(shell, CHECK_TOOLS, Input::None).await?;
    Ok(answer.text().lines().map(str::to_string).collect())
}

/// CPV-FR-JHUQ: install the tools of a new VM and verify the VM. The caller
/// destroys a VM whose setup fails or is cancelled, so nothing is undone here.
pub(crate) async fn complete(
    shell: &dyn RemoteShell,
    cancelled: &(dyn Fn() -> bool + Sync),
    report: &(dyn Fn(&str) + Sync),
) -> Result<(), ComputeError> {
    install(shell, cancelled, report, INSTALL_TOOLS).await?;
    verify(shell, cancelled, report, VERIFY).await
}

/// Run the installation of a new VM.
pub(crate) async fn install(
    shell: &dyn RemoteShell,
    cancelled: &(dyn Fn() -> bool + Sync),
    report: &(dyn Fn(&str) + Sync),
    script: &str,
) -> Result<(), ComputeError> {
    let label = "Installing the tools of the VM";
    report(label);
    let install = run(shell, cancelled, "install", script, INSTALL_LIMIT);
    with_elapsed(install, label, report).await
}

/// Run one of the checks of a new VM.
pub(crate) async fn verify(
    shell: &dyn RemoteShell,
    cancelled: &(dyn Fn() -> bool + Sync),
    report: &(dyn Fn(&str) + Sync),
    script: &str,
) -> Result<(), ComputeError> {
    report("Checking the VM");
    run(shell, cancelled, "check", script, VERIFY_LIMIT).await
}

async fn run(
    shell: &dyn RemoteShell,
    cancelled: &(dyn Fn() -> bool + Sync),
    name: &str,
    script: &str,
    limit: Duration,
) -> Result<(), ComputeError> {
    let failed = |reason: &str, tail: &Tail| {
        let message = format!("The {name} step of the VM {reason}.{}", tail.cause(&[]));
        ComputeError::new(ERR_SETUP, message)
    };
    let mut tail = Tail::default();
    let ended = {
        let work = shell.run(script, Input::None, &mut tail as &mut dyn OutputSink);
        tokio::pin!(work);
        let deadline = tokio::time::sleep(limit);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                status = &mut work => break Some(status?),
                () = &mut deadline => break None,
                () = tokio::time::sleep(Duration::from_millis(100)) => {
                    if cancelled() {
                        return Err(ComputeError::new(ERR_CANCELLED, "The turn was cancelled."));
                    }
                }
            }
        }
    };
    match ended {
        Some(0) => Ok(()),
        Some(status) => Err(failed(&format!("failed (exit {status})"), &tail)),
        None => Err(failed("did not finish in time", &tail)),
    }
}

/// CPV-FR-HBEA, CPV-FR-WTWS, CPV-FR-VSVE: write the heartbeat, and the end of
/// the rescue time where there is one, and print the name of each turn session.
pub(crate) fn heartbeat(rescue_until_ms: Option<u64>) -> String {
    use super::cloud_init::{ENDS_FILE, HEARTBEAT_FILE, SESSION_PREFIX};
    let ends =
        rescue_until_ms.map_or(String::new(), |ms| format!("echo {} >{ENDS_FILE} && ", ms / 1000));
    format!(
        "{ends}touch {HEARTBEAT_FILE} || exit 1\ntmux ls -F '#{{session_name}}' 2>/dev/null | grep {} || true",
        quote(&format!("^{SESSION_PREFIX}")),
    )
}
