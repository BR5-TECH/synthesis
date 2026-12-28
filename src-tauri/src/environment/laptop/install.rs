//! The service on a host with SSH: install it, bring it to the build of this
//! laptop, and join it (RNC-FR-INST, RNC-FR-UPDT, RNC-FR-OLDL).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use super::reach::{Failure, Machine, Opened, Reader, Transport};
use crate::compute::shell::{capture, Input};
use crate::environment::build::{build_time, fit, Fit, BUILD_ID};
use crate::environment::link::{greet, Greeted};
use crate::environment::protocol::{ComesBack, Host, Laptop};

/// A folder with the packages, for a development build and for a test.
pub const PACKAGES_VARIABLE: &str = "SYNTHESIS_HOST_PACKAGES";

pub const ERR_LAPTOP_TOO_OLD: &str = "laptop_too_old";
pub const ERR_UPDATE_WAITS: &str = "service_update_waits";
pub const ERR_SERVICE_TOO_OLD: &str = "service_too_old";
const ERR_HOST_NOT_SUPPORTED: &str = "host_not_supported";
const ERR_PACKAGE_MISSING: &str = "service_package_missing";
const ERR_INSTALL: &str = "service_install_failed";
const ERR_START: &str = "service_start_failed";

const DOWNLOAD_LIMIT: Duration = Duration::from_secs(15 * 60);

/// A step that the author sees (RNU-FR-STEP).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// CLH-FR-RSKV: the VM of a cloud host starts.
    StartMachine,
    Connect,
    /// CPV-FR-CLDC: the author approves the connection in the browser.
    Approve,
    Install,
    Update,
    Start,
}

/// What an attempt needs besides the machine.
pub struct Wish<'a> {
    pub laptop: &'a Laptop,
    pub comes_back: ComesBack,
    /// RNC-FR-UPDT: end the turns that run, and do not wait for them.
    pub update_now: bool,
    /// The last connection found the service of this build there.
    pub known: bool,
    pub step: &'a (dyn Fn(Step) + Send + Sync),
}

pub fn too_old(host: &Host) -> Failure {
    Failure::new(
        ERR_LAPTOP_TOO_OLD,
        format!(
            "The service on {} is newer than this application. Update Synthesis on this computer.",
            host.name
        ),
        true,
    )
}

/// `turns` holds the projects in which an agent works.
fn update_waits(turns: &[serde_json::Value]) -> Failure {
    let name = |project: &serde_json::Value| {
        let path = project.as_str().unwrap_or_default();
        path.rsplit('/').next().unwrap_or_default().to_string()
    };
    let names: Vec<String> = turns.iter().map(name).collect();
    Failure::new(
        ERR_UPDATE_WAITS,
        format!(
            "The service needs an update, and a run or a terminal works in {}. The update starts when that ends. An update now ends the terminal and stops the turn of the run, which then continues by itself.",
            names.join(", ")
        ),
        false,
    )
}

/// The name of the package for a host, from the words of `uname`.
fn target(system: &str, machine: &str) -> Option<&'static str> {
    match (system, machine) {
        ("Linux", "x86_64" | "amd64") => Some("linux-x86_64"),
        ("Linux", "aarch64" | "arm64") => Some("linux-aarch64"),
        ("Darwin", "arm64") => Some("macos-aarch64"),
        ("Darwin", "x86_64") => Some("macos-x86_64"),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Installed {
    build: String,
    build_time: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Found {
    system: String,
    machine: String,
    ours: bool,
    /// The build that the host used last.
    current: Option<Installed>,
}

/// Lines of `name value`. A login shell can print other lines before them.
fn read_probe(text: &str) -> Found {
    let mut found = Found::default();
    for line in text.lines() {
        let Some((name, value)) = line.split_once(' ') else { continue };
        match name {
            "synthesis-system" => found.system = value.trim().to_string(),
            "synthesis-machine" => found.machine = value.trim().to_string(),
            "synthesis-ours" => found.ours = true,
            "synthesis-current" => found.current = serde_json::from_str(value).ok(),
            _ => {}
        }
    }
    found
}

fn probe_script() -> String {
    format!(
        r#"bin="$HOME/.synthesis-host/bin"
echo "synthesis-system $(uname -s)"
echo "synthesis-machine $(uname -m)"
[ -x "$bin/{BUILD_ID}/synthesis-host" ] && echo "synthesis-ours yes"
[ -x "$bin/current/synthesis-host" ] && echo "synthesis-current $("$bin/current/synthesis-host" version)"
exit 0"#
    )
}

/// The package comes on the standard input. The program must say the build of
/// this laptop before it takes its place.
fn install_script() -> String {
    format!(
        r#"set -e
umask 077
bin="$HOME/.synthesis-host/bin"
mkdir -p "$bin"
part="$bin/.part-$$"
trap 'rm -rf "$part"' EXIT
mkdir "$part"
tar xzf - -C "$part"
chmod 700 "$part/synthesis-host"
said="$("$part/synthesis-host" version 2>&1)" || {{ echo "synthesis-does-not-run"; echo "$said" >&2; exit 4; }}
case "$said" in
  *'"{BUILD_ID}"'*) ;;
  *) echo "synthesis-other-build"; exit 3 ;;
esac
before="$(readlink "$bin/current" 2>/dev/null || true)"
for old in "$bin"/*; do
  name="${{old##*/}}"
  [ "$name" = current ] || [ "$name" = "$before" ] || rm -rf "$old"
done
rm -rf "$bin/{BUILD_ID}"
mv "$part" "$bin/{BUILD_ID}"
ln -sfn "{BUILD_ID}" "$bin/current""#
    )
}

fn join_script() -> String {
    format!(r#"exec "$HOME/.synthesis-host/bin/{BUILD_ID}/synthesis-host" connect"#)
}

/// Wait until the service that was told to end is gone.
const GONE_SCRIPT: &str = r#"pid="$(cat "$HOME/.synthesis-host/service.pid" 2>/dev/null)" || exit 0
tries=0
while kill -0 "$pid" 2>/dev/null; do
  tries=$((tries + 1))
  [ "$tries" -gt 600 ] && exit 1
  sleep 0.1
done"#;

fn package_name(target: &str) -> String {
    format!("synthesis-host-{target}.tar.gz")
}

/// Where a package of this build can be on this computer.
fn local_folders(app: &crate::runtime::AppHandle) -> Vec<PathBuf> {
    use tauri::Manager;
    let mut folders: Vec<PathBuf> =
        std::env::var_os(PACKAGES_VARIABLE).map(PathBuf::from).into_iter().collect();
    // An application that is built from its sources finds the package that
    // `task build:host` makes there (RNB-FR-TASK).
    folders.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/dist"));
    folders.extend(app.path().resource_dir().map(|folder| folder.join("host")));
    folders
}

/// What the author does where no release has the package.
fn make(target: &str) -> String {
    let way = match target.split_once('-') {
        Some(("linux", arch)) => format!("run `task build:host:linux ARCH={arch}`"),
        _ => "run `task build:host` on such a Mac and copy its `host/dist` here".to_string(),
    };
    format!(
        "Where you build Synthesis from its sources, {way} in the source folder. Then try again."
    )
}

/// RNC-FR-INST: the package, from this computer or from the release of this
/// version.
fn package(app: &crate::runtime::AppHandle, target: &str) -> Result<PathBuf, Failure> {
    let name = package_name(target);
    let here = local_folders(app).into_iter().map(|folder| folder.join(&name));
    if let Some(found) = here.into_iter().find(|path| crate::fs::probe_is_file(path)) {
        return Ok(found);
    }
    let missing = |why: &str| {
        Failure::new(
            ERR_PACKAGE_MISSING,
            format!(
                "The service program for this host ({target}) was not found. {why} {}",
                make(target)
            ),
            true,
        )
    };
    let access = crate::fs::service_packages(BUILD_ID)
        .map_err(|_| missing("The folder of the application cannot be written."))?;
    let kept = access.path().join(&name);
    if access.exists(&kept) {
        return Ok(kept);
    }
    let base = format!(
        "https://github.com/BR5-TECH/synthesis/releases/download/v{}",
        app.package_info().version
    );
    let read = |file: &str| {
        crate::http::Request::get(&format!("{base}/{file}"), DOWNLOAD_LIMIT)
            .send()
            .map_err(|_| missing("No release of this version has it. A computer that built Synthesis from source makes it with `task build:host:linux`."))
    };
    let sum = read(&format!("{name}.sha256"))?;
    let expected = sum.text().ok().and_then(|text| text.split_whitespace().next()).unwrap_or("");
    let bytes = read(&name)?.body;
    // The host runs this program, so a file that is not whole must not reach it.
    if expected.len() != 64 || !crate::fs::sha256_bytes(&bytes).eq_ignore_ascii_case(expected) {
        return Err(missing("The downloaded file does not agree with its checksum."));
    }
    access
        .write_bytes_atomic(&kept, &bytes)
        .map_err(|_| missing("The folder of the application cannot be written."))?;
    Ok(kept)
}

async fn install(
    app: &crate::runtime::AppHandle,
    machine: &dyn Machine,
    found: &Found,
) -> Result<(), Failure> {
    let Some(target) = target(&found.system, &found.machine) else {
        return Err(Failure::new(
            ERR_HOST_NOT_SUPPORTED,
            format!(
                "A host needs Linux or macOS on x86_64 or arm64. This one says \"{} {}\".",
                found.system, found.machine
            ),
            true,
        ));
    };
    let handle = app.clone();
    let path =
        tauri::async_runtime::spawn_blocking(move || package(&handle, target)).await.map_err(
            |_| Failure::new(ERR_PACKAGE_MISSING, "The service program was not read.", true),
        )??;
    let file = crate::fs::open_stream(&path).await.map_err(|_| {
        Failure::new(ERR_PACKAGE_MISSING, "The service program could not be read.", true)
    })?;
    let done = capture(machine, &install_script(), Input::Reader(Box::pin(file))).await?;
    if done.status == 0 {
        return Ok(());
    }
    let why = if done.text().contains("synthesis-other-build") {
        format!("The package is of another build than this application. {}", make(target))
    } else if done.text().contains("synthesis-does-not-run") {
        format!("The program does not run on this host: {}", last_line(&done.stderr))
    } else {
        last_line(&done.stderr)
    };
    Err(Failure::new(ERR_INSTALL, format!("The service was not installed. {why}"), true))
}

fn last_line(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let line = text.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default();
    line.trim().chars().take(300).collect()
}

pub(super) async fn join(
    machine: &dyn Machine,
    laptop: &Laptop,
    comes_back: ComesBack,
) -> Result<Greeted<Reader>, Failure> {
    let (reader, writer) = machine.join(&join_script()).await?;
    let error = match greet(reader, writer, laptop, None, comes_back).await {
        Ok(greeted) => return Ok(greeted),
        Err(error) => error,
    };
    if error.code != crate::environment::link::ERR_UNREACHABLE {
        return Err(error.into());
    }
    // The program says on its error stream why it did not start the service.
    let script = join_script();
    let told = capture(machine, &format!("{script} </dev/null"), Input::None).await?;
    match last_line(&told.stderr).as_str() {
        "" => Err(error.into()),
        why => Err(Failure::new(ERR_START, why, false)),
    }
}

/// End a service of an older build, so that the one of this laptop starts. Its
/// projects stay open for the next one.
async fn end_older<R: tokio::io::AsyncRead + Unpin>(
    machine: &dyn Machine,
    older: &mut Greeted<R>,
    now: bool,
) -> Result<(), Failure> {
    let refused = |_| Failure::new(ERR_START, "The older service did not end.", false);
    if !now {
        let status = older.ask("environment_status", json!({})).await.map_err(refused)?;
        let turns = status["turns"].as_array().cloned().unwrap_or_default();
        if !turns.is_empty() {
            return Err(update_waits(&turns));
        }
    }
    older.ask("stop_environment", json!({ "keepProjects": true })).await.map_err(refused)?;
    older.outbox.close();
    gone(machine).await
}

/// Wait for the end of a service that was asked to end.
pub(super) async fn gone(machine: &dyn Machine) -> Result<(), Failure> {
    match capture(machine, GONE_SCRIPT, Input::None).await?.status {
        0 => Ok(()),
        _ => Err(Failure::new(ERR_START, "The older service did not end.", false)),
    }
}

fn over_ssh(greeted: Greeted<Reader>, machine: Arc<dyn Machine>) -> Opened {
    let address = machine.address();
    Opened { greeted, transport: Transport::Ssh, address, machine: Some(machine) }
}

/// Reach the service of this build on a host, and install it where it is not.
pub async fn open(
    app: &crate::runtime::AppHandle,
    machine: Arc<dyn Machine>,
    wish: &Wish<'_>,
) -> Result<Opened, Failure> {
    if wish.known {
        // It is there still, almost always, and each question costs a round trip.
        (wish.step)(Step::Start);
        if let Ok(greeted) = join(machine.as_ref(), wish.laptop, wish.comes_back.clone()).await {
            if greeted.host.build == BUILD_ID {
                return Ok(over_ssh(greeted, machine));
            }
        }
    }
    let probed = capture(machine.as_ref(), &probe_script(), Input::None).await?;
    let found = read_probe(&probed.text());
    if let Some(current) = &found.current {
        let ours = (BUILD_ID, build_time());
        if fit(ours, (&current.build, current.build_time)) == Fit::LaptopTooOld {
            return Err(too_old(&Host { name: "the host".to_string(), ..Default::default() }));
        }
    }
    if !found.ours {
        (wish.step)(Step::Install);
        install(app, machine.as_ref(), &found).await?;
    }
    (wish.step)(Step::Start);
    let mut greeted = join(machine.as_ref(), wish.laptop, wish.comes_back.clone()).await?;
    let ours = (BUILD_ID, build_time());
    match fit(ours, (&greeted.host.build, greeted.host.build_time)) {
        Fit::Same => {}
        Fit::LaptopTooOld => return Err(too_old(&greeted.host)),
        Fit::Replace => {
            (wish.step)(Step::Update);
            end_older(machine.as_ref(), &mut greeted, wish.update_now).await?;
            greeted = join(machine.as_ref(), wish.laptop, wish.comes_back.clone()).await?;
            if greeted.host.build != BUILD_ID {
                return Err(Failure::new(ERR_START, "The older service did not end.", false));
            }
        }
    }
    Ok(over_ssh(greeted, machine))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::shell::{OutputSink, RemoteShell, ShellFuture, Tunnel};
    use crate::compute::ComputeError;
    use crate::environment::laptop::reach::Writer;
    use crate::environment::link::tests::connection;
    use crate::environment::tls::Identity;

    /// A host whose scripts succeed.
    struct Quiet;

    impl RemoteShell for Quiet {
        fn run<'a>(
            &'a self,
            _script: &'a str,
            _input: Input,
            _sink: &'a mut dyn OutputSink,
        ) -> ShellFuture<'a, Result<u32, ComputeError>> {
            Box::pin(async { Ok(0) })
        }
        fn reverse_tunnel<'a>(
            &'a self,
            _local_port: u16,
            _preferred: Option<u16>,
        ) -> ShellFuture<'a, Result<Tunnel, ComputeError>> {
            unreachable!()
        }
    }

    impl Machine for Quiet {
        fn join<'a>(
            &'a self,
            _script: &'a str,
        ) -> ShellFuture<'a, Result<(Reader, Writer), ComputeError>> {
            unreachable!()
        }
    }

    // RNC-FR-UPDT: work on the host holds up an update, unless the author wants it
    // now. The projects stay open for the next service.
    #[tokio::test]
    async fn an_update_waits_for_the_work_of_the_host() {
        for (work, now, asked, outcome) in [
            (json!(["/p"]), false, vec!["environment_status"], Some(ERR_UPDATE_WAITS)),
            (json!([]), false, vec!["environment_status", "stop_environment"], None),
            (json!(["/p"]), true, vec!["stop_environment"], None),
        ] {
            let identity = Identity::generate().unwrap();
            let host = Host { environment: identity.id(), ..Default::default() };
            let (greeted, mut service) = connection(&identity, host).await;
            let status = json!({ "turns": work });
            let plays = tokio::spawn(async move {
                let mut heard = Vec::new();
                while let Some((id, cmd)) = service.asked().await {
                    service.answer(&id, status.clone());
                    heard.push(cmd);
                }
                heard
            });
            let mut greeted = greeted.unwrap();
            let ended = end_older(&Quiet, &mut greeted, now).await;
            assert_eq!(ended.err().map(|failure| failure.code).as_deref(), outcome);
            // A connection that nobody uses closes, also after a refusal.
            drop(greeted);
            assert_eq!(plays.await.unwrap(), asked, "{work} {now}");
        }
    }

    // RNC-FR-INST: the answer of the host reads past the lines that its login
    // shell prints, and only a supported host gets a package.
    #[test]
    fn the_probe_tells_what_the_host_is() {
        let found = read_probe(
            "Welcome to box!\nsynthesis-system Linux\nsynthesis-machine aarch64\nsynthesis-current {\"build\":\"b\",\"buildTime\":7}\n",
        );
        let current = Installed { build: "b".to_string(), build_time: 7 };
        assert_eq!((found.ours, found.current), (false, Some(current)));
        for (system, machine, expected) in [
            ("Linux", "x86_64", Some("linux-x86_64")),
            ("Linux", "aarch64", Some("linux-aarch64")),
            ("Darwin", "arm64", Some("macos-aarch64")),
            ("Linux", "armv7l", None),
            ("FreeBSD", "amd64", None),
        ] {
            assert_eq!(target(system, machine), expected, "{system} {machine}");
        }
    }
}
