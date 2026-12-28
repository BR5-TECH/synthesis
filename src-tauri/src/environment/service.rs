//! The service of a remote environment (`RNV-remote-environments.md`): the
//! program `synthesis-host`.

mod activity;
mod clone;
mod hub;
mod journal;
mod listen;
mod moves;
mod own;
mod ports;
mod session;
mod work;

use std::io::{IsTerminal as _, Write as _};
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::json;
use tauri::ipc::InvokeResponseBody;

pub use self::hub::Hub;
pub use self::session::{serve, Peer};
pub use super::host::home::{Home, HOME_VARIABLE};
use super::host::{autostart, home, place, record, vault};
use crate::runtime::{AppHandle, AppRuntime};

/// The exit codes of the program, for the laptop that starts it.
const FAILED: i32 = 1;
const USAGE: i32 = 64;
/// RNV-FR-ONLY: another service has this folder.
const RUNS_ALREADY: i32 = 75;

const LOCK: &str = "service.lock";
const PROGRAM: &str = "synthesis-host";
const START_LIMIT: Duration = Duration::from_secs(30);

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The backend with no window, connected to a hub.
pub fn backend(hub: &Arc<Hub>) -> tauri::App<AppRuntime> {
    // ASV-FR-HOSV: before any module asks for a secret.
    crate::secret_vault::install_global(Box::new(hub.secrets.clone()));
    crate::embeddings::pin_model_cache_environment();
    let channels = Arc::downgrade(hub);
    let app = crate::assembly::with_state(tauri::Builder::<AppRuntime>::new())
        .manage(crate::graduation::remote_run::ContinuesByItself::default())
        .channel_interceptor(move |view, channel, _index, body: &InvokeResponseBody| {
            if let Some(hub) = channels.upgrade() {
                hub.channel(view.label(), channel.0, body);
            }
            true
        })
        .invoke_handler(crate::commands())
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .expect("the backend of the service");
    crate::notifications::install(app.handle());
    crate::assembly::start_services(app.handle());
    hub.attach_backend(app.handle());
    let keeps = Arc::downgrade(hub);
    let told = Box::new(move |live| {
        let Some(hub) = keeps.upgrade() else { return };
        // A disk with no room is no reason to refuse a turn.
        if hub.containers.keep(live).is_err() {
            hub.log("the names of the agent containers were not kept", "", "not_written");
        }
    });
    crate::tools::agent_exec::live_containers::production().tell_names(told);
    app
}

/// End the service after the answer to the laptop is out.
fn end_soon(hub: &Arc<Hub>) {
    let Some(app) = hub.app().cloned() else { return };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        end(&app);
    });
}

/// The same steps as a quit of the application, one time.
fn end(app: &AppHandle) {
    static ENDING: std::sync::Once = std::sync::Once::new();
    ENDING.call_once(|| {
        crate::menu::end_work(app, crate::compute::quit::Busy::Keep);
        crate::mcp::on_exit(app);
        crate::agent_servers::on_exit(app);
        app.exit(0);
    });
}

fn serve_forever(home: Home) -> i32 {
    let lock_file = match crate::fs::lock_file(&home.path().join(LOCK)) {
        Ok(Some(held)) => held,
        Ok(None) => return RUNS_ALREADY,
        Err(error) => return say(&format!("The service cannot use its folder: {error}")),
    };
    crate::fs::use_service_home(home.path().to_path_buf());
    home.sweep_exports();
    // For a person who looks after the host.
    let _ = home.write("service.pid", &format!("{}\n", std::process::id()));
    let hub = match Hub::open(home) {
        Ok(hub) => hub,
        Err(error) => return say(&format!("The service cannot start: {error}")),
    };
    let servers = match crate::agent_servers::from_arguments() {
        Ok(options) => options,
        Err(reason) => return say(&reason),
    };
    let app = backend(&hub);
    // APS-FR-LIDD: this program opens the project of a session itself.
    let opener = hub.clone();
    let open: crate::agent_servers::OpenProject = Box::new(move |path| opener.open_for_acp(path));
    if let Err(reason) = crate::agent_servers::launch(app.handle(), servers, Some(open)) {
        return say(&reason);
    }
    journal::keep(app.handle(), &hub.home);
    // The unit names the program that runs now.
    if hub.wants_autostart() {
        hub.set_autostart(autostart::follow(&hub.home, true));
    }
    tauri::async_runtime::spawn({
        let hub = hub.clone();
        async move {
            let listener = match listen::bind(&hub) {
                Ok(listener) => listener,
                Err(error) => {
                    say(&format!("The service cannot listen: {error}"));
                    if let Some(app) = hub.app() {
                        crate::agent_servers::on_exit(app);
                    }
                    std::process::exit(FAILED);
                }
            };
            tauri::async_runtime::spawn(listen::serve_network(hub.clone()));
            tauri::async_runtime::spawn(work::watch(hub.clone()));
            tauri::async_runtime::spawn({
                let hub = hub.clone();
                async move {
                    let _ = own::find_docker(&hub).await;
                    hub.start_work().await
                }
            });
            tauri::async_runtime::spawn(end_on_signal(hub.clone()));
            listen::serve_user(hub, listener).await;
        }
    });
    app.run(|_, _| {});
    drop(lock_file);
    0
}

async fn end_on_signal(hub: Arc<Hub>) {
    use tokio::signal::unix::{signal, SignalKind};
    let (Ok(mut term), Ok(mut int)) =
        (signal(SignalKind::terminate()), signal(SignalKind::interrupt()))
    else {
        return;
    };
    tokio::select! {
        _ = term.recv() => {}
        _ = int.recv() => {}
    }
    if let Some(app) = hub.app().cloned() {
        let _ = tauri::async_runtime::spawn_blocking(move || end(&app)).await;
    }
}

fn say(text: &str) -> i32 {
    let _ = writeln!(std::io::stderr(), "{text}");
    FAILED
}

/// Start a service that outlives this process, and wait until it listens.
fn start_apart(home: &Path) -> Result<(), String> {
    use std::os::unix::process::CommandExt as _;
    let own = std::env::current_exe().map_err(|error| error.to_string())?;
    // The program that this one installed, where there is one of this build.
    let installed = home.join("bin").join(super::build::BUILD_ID).join(PROGRAM);
    let program = if crate::fs::probe_is_file(&installed) { installed } else { own };
    let log = crate::fs::append_file(&home.join(journal::FILE)).map_err(|e| e.to_string())?;
    let mut command = std::process::Command::new(program);
    command.arg("serve").env(HOME_VARIABLE, home).current_dir("/");
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(log);
    // SAFETY: `setsid` is safe to call between the fork and the exec. The
    // service gets a session of its own, so the end of the SSH session does not
    // reach it.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let started = std::time::Instant::now();
    while started.elapsed() < START_LIMIT {
        if std::os::unix::net::UnixStream::connect(home.join("service.sock")).is_ok() {
            return Ok(());
        }
        // Another service that has the folder is as good as this one.
        match child.try_wait() {
            Ok(Some(status)) if status.code() != Some(RUNS_ALREADY) => {
                return Err(format!(
                    "the service ended ({status}). Read {}/service.log",
                    home.display()
                ))
            }
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    Err("the service did not start in 30 seconds".to_string())
}

/// RNC-FR-SSHX: join the standard streams to the service, and start it where
/// none runs.
fn connect(home: &Path) -> i32 {
    if std::os::unix::net::UnixStream::connect(home.join("service.sock")).is_err() {
        if let Err(error) = start_apart(home) {
            return say(&format!("The service cannot start: {error}"));
        }
    }
    let joined = tauri::async_runtime::block_on(async {
        let mut stream = tokio::net::UnixStream::connect(home.join("service.sock")).await?;
        let (mut from_service, mut to_service) = stream.split();
        let (mut input, mut output) = (tokio::io::stdin(), tokio::io::stdout());
        tokio::select! {
            ended = tokio::io::copy(&mut input, &mut to_service) => ended,
            ended = tokio::io::copy(&mut from_service, &mut output) => ended,
        }
    });
    if joined.is_ok() {
        0
    } else {
        FAILED
    }
}

/// Ask the running service one thing, as a laptop does.
fn ask(home: &Path, cmd: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    use crate::environment::link;
    tauri::async_runtime::block_on(async {
        let stream = tokio::net::UnixStream::connect(home.join("service.sock"))
            .await
            .map_err(|_| "No service runs.".to_string())?;
        let (reader, writer) = stream.into_split();
        link::ask_once(reader, writer, cmd, args).await
    })
}

fn runs(home: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(home.join("service.sock")).is_ok()
}

/// Whether a run or a terminal that is not persistent works on the host.
fn works(status: &serde_json::Value) -> bool {
    status["turns"].as_array().is_some_and(|turns| !turns.is_empty())
}

fn wait_for_end(home: &Path) -> Result<(), String> {
    let started = std::time::Instant::now();
    while runs(home) {
        if started.elapsed() > START_LIMIT {
            return Err("The older service did not end.".to_string());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// RNV-FR-UNST: end the service, and take its start with the computer and its
/// programs away. The data of the author stays.
fn uninstall(home: &Home, now: bool) -> Result<String, String> {
    let path = home.path();
    if runs(path) {
        // This ends each project, so a run that waits and a persistent terminal count too.
        let status = ask(path, "environment_status", json!({}))?;
        if status["work"].as_array().is_some_and(|work| !work.is_empty()) && !now {
            return Err("A run or a terminal works on this host. Try again when it ends, or run `synthesis-host uninstall now`, which ends it.".to_string());
        }
        ask(path, "stop_environment", json!({}))?;
        wait_for_end(path)?;
    }
    autostart::follow(home, false);
    crate::fs::remove_programs(&path.join("bin"))
        .map_err(|error| format!("The programs were not removed. {error}"))?;
    Ok(format!(
        "The service is removed. {} still holds its settings, its run history, and its working copies. Delete this folder when you need none of them.",
        path.display()
    ))
}

/// RNV-FR-INST: put the files beside this program where a laptop puts them, and
/// start the service of this build. An older one ends first. Its projects stay
/// open, and its runs continue.
fn install(home: &Path, now: bool) -> Result<String, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let from = program.parent().ok_or("The folder of the program is not known.")?;
    crate::fs::install_program(from, &home.join("bin"), super::build::BUILD_ID)
        .map_err(|error| format!("The program was not installed. {error}"))?;
    if runs(home) {
        let status = ask(home, "environment_status", json!({}))?;
        if status["host"]["build"] == json!(super::build::BUILD_ID) {
            return Ok("The service of this build runs already.".to_string());
        }
        if works(&status) && !now {
            return Err("A run or a terminal works on this host. Try again when it ends, or run `synthesis-host install now`. That ends the terminal, and the run then continues by itself.".to_string());
        }
        ask(home, "stop_environment", json!({ "keepProjects": true }))?;
        wait_for_end(home)?;
    }
    start_apart(home)?;
    crate::fs::remove_other_programs(&home.join("bin"), super::build::BUILD_ID);
    Ok(format!("The service runs. Its program is {}/bin/current/{PROGRAM}", home.display()))
}

/// RNC-FR-PAIR, RNC-FR-DOFF: a code for a new laptop. An address turns direct
/// connections on first, for a host that no laptop reaches with SSH.
fn pair(home: &Path, address: Option<&str>) -> Result<serde_json::Value, String> {
    if let Some(text) = address {
        let (address, port) = place::parse(text).ok_or_else(|| {
            format!(
                "\"{text}\" is no address. Use one such as 0.0.0.0:7421, or the word tailscale."
            )
        })?;
        if !runs(home) {
            install(home, false)?;
        }
        let direct = json!({ "enabled": true, "address": address, "port": port });
        ask(home, "set_direct_connections", json!({ "direct": direct }))?;
    }
    ask(home, "create_pairing_code", json!({})).map_err(|error| match address {
        Some(_) => error,
        None => format!(
            "{error}\nTo accept laptops from each network of this computer, run: synthesis-host pair 0.0.0.0:{}",
            record::DIRECT_PORT
        ),
    })
}

fn show(answer: Result<serde_json::Value, String>, field: &str) -> i32 {
    match answer {
        Err(error) => say(&error),
        Ok(value) => {
            let text = match value.get(field) {
                Some(serde_json::Value::String(text)) => text.clone(),
                _ => serde_json::to_string_pretty(&value).unwrap_or_default(),
            };
            let _ = writeln!(std::io::stdout(), "{text}");
            0
        }
    }
}

/// RNB-FR-ONNX, RNB-FR-SBOX: whether the files beside the program work on this
/// host. The ONNX Runtime loads the model of the voice detector.
fn check() -> i32 {
    let onnx = crate::voice_ai::activity::silero::SileroModel::load().err();
    #[cfg(has_microsandbox)]
    let sandbox = crate::tools::agent_exec::sandbox::micro::archive().err();
    #[cfg(not(has_microsandbox))]
    let sandbox = Some("Microsandbox needs a Mac with Apple silicon".to_string());
    let complete = onnx.is_none() && sandbox.is_none();
    let word = |missing: Option<String>| missing.unwrap_or_else(|| "ok".to_string());
    let found = json!({ "onnxRuntime": word(onnx), "sandboxRuntime": word(sandbox) });
    let _ = writeln!(std::io::stdout(), "{found}");
    match complete {
        true => 0,
        false => FAILED,
    }
}

const STOPPED: &str = "The service ends. A laptop that is connected starts it again.";

const HELP: &str = "synthesis-host: the service of a remote environment

  serve    Run the service in this terminal. With --agui-server 127.0.0.1:0 or
           --acp-server 127.0.0.1:0, a program on this computer can test the
           agent over AG-UI or ACP.
  install  Put the files of this folder in ~/.synthesis-host and start the
           service. An older service ends first. `install now` does not wait
           for a run or a terminal.
  connect  Join the standard streams to the service. The laptop uses it.
  pair     Show a code that pairs a new laptop. With an address, such as
           `pair 0.0.0.0:7421`, turn direct connections on first. The word
           `tailscale` in place of the address is the tailnet alone.
  status   Show what the service does.
  stop     End the work of each project and the service.
  uninstall
           End the service, and remove its programs and its start with the
           computer. Your data stays. `uninstall now` does not wait for a run
           or a terminal.
  version  Show the build.
  check    Load each library of the package, and show which ones work.
";

/// The program.
pub fn main() -> i32 {
    let command = std::env::args().nth(1).unwrap_or_default();
    if command == "version" {
        let build = json!({
            "build": super::build::BUILD_ID,
            "buildTime": super::build::build_time(),
        });
        let _ = writeln!(std::io::stdout(), "{build}");
        return 0;
    }
    if command == "check" {
        return check();
    }
    let Some(home) = Home::default_path() else { return say("The home folder is not known.") };
    let now = || std::env::args().nth(2).as_deref() == Some("now");
    match command.as_str() {
        "serve" => match Home::open(&home) {
            Ok(home) => serve_forever(home),
            Err(error) => say(&error),
        },
        "connect" => match Home::open(&home) {
            Ok(_) => connect(&home),
            Err(error) => say(&error),
        },
        "pair" => match Home::open(&home) {
            Ok(_) => show(pair(&home, std::env::args().nth(2).as_deref()), "code"),
            Err(error) => say(&error),
        },
        "install" => match Home::open(&home) {
            Ok(_) => show(install(&home, now()).map(|done| json!({ "done": done })), "done"),
            Err(error) => say(&error),
        },
        // A folder that is not there is not made only to remove it.
        "uninstall" if !crate::fs::probe_is_dir(&home) => {
            say(&format!("No service is installed in {}.", home.display()))
        }
        "uninstall" => match Home::open(&home) {
            Ok(home) => show(uninstall(&home, now()).map(|done| json!({ "done": done })), "done"),
            Err(error) => say(&error),
        },
        "status" => show(ask(&home, "environment_status", json!({})), ""),
        "stop" => show(
            ask(&home, "stop_environment", json!({})).map(|_| json!({ "done": STOPPED })),
            "done",
        ),
        _ => {
            let wants_help = matches!(command.as_str(), "" | "help" | "--help");
            let _ = write!(std::io::stdout(), "{HELP}");
            if wants_help || std::io::stdout().is_terminal() {
                0
            } else {
                USAGE
            }
        }
    }
}
