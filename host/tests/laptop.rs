//! The whole way of the author: a laptop with the state, the commands, and the
//! routes of the application, and a host that is a folder of this computer
//! (`RNC-remote-connection.md`). The program is installed from its package, as on
//! a real host.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use synthesis_lib::compute::shell::{Input, OutputSink, RemoteShell, ShellFuture, Tunnel};
use synthesis_lib::compute::{ComputeError, ERR_SSH_UNREACHABLE};
use synthesis_lib::environment::laptop::reach::{Failure, Machine, Machines, Reader, Writer};
use synthesis_lib::environment::laptop::rehearsal::{invoke, laptop, open_window, Listener};
use synthesis_lib::runtime::AppHandle;
use synthesis_lib::secret_vault::VaultBackend;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Only a failure waits for it.
const LIMIT: Duration = Duration::from_secs(90);

/// A host whose home is a folder. It can be out of reach.
struct Host {
    home: PathBuf,
    reachable: AtomicBool,
    tunnels: Mutex<Vec<tokio::process::Child>>,
}

impl Host {
    fn sh(&self, script: &str) -> tokio::process::Command {
        let mut sh = tokio::process::Command::new("sh");
        sh.args(["-c", script]).env("HOME", &self.home).env_remove("SYNTHESIS_HOST_HOME");
        sh.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        sh
    }

    /// Lose each connection, as a laptop that closes does.
    fn cut(&self) {
        for mut tunnel in self.tunnels.lock().unwrap().drain(..) {
            tunnel.start_kill().unwrap();
        }
    }
}

struct Shell(Arc<Host>);

impl RemoteShell for Shell {
    fn run<'a>(
        &'a self,
        script: &'a str,
        input: Input,
        sink: &'a mut dyn OutputSink,
    ) -> ShellFuture<'a, Result<u32, ComputeError>> {
        Box::pin(async move {
            let mut child = self.0.sh(script).spawn().unwrap();
            let mut stdin = child.stdin.take().unwrap();
            match input {
                Input::None => {}
                Input::Bytes(bytes) => stdin.write_all(&bytes).await.unwrap(),
                Input::Reader(mut reader) => {
                    let mut bytes = Vec::new();
                    reader.read_to_end(&mut bytes).await.unwrap();
                    stdin.write_all(&bytes).await.unwrap();
                }
            }
            drop(stdin);
            let done = child.wait_with_output().await.unwrap();
            sink.stdout(&done.stdout);
            sink.stderr(&done.stderr);
            Ok(done.status.code().unwrap_or(255) as u32)
        })
    }

    fn reverse_tunnel<'a>(
        &'a self,
        _local_port: u16,
        _preferred: Option<u16>,
    ) -> ShellFuture<'a, Result<Tunnel, ComputeError>> {
        unreachable!("a connection to an environment makes no reverse tunnel")
    }
}

impl Machine for Shell {
    fn join<'a>(
        &'a self,
        script: &'a str,
    ) -> ShellFuture<'a, Result<(Reader, Writer), ComputeError>> {
        Box::pin(async move {
            let mut child = self.0.sh(script).spawn().unwrap();
            let (reader, writer) = (child.stdout.take().unwrap(), child.stdin.take().unwrap());
            self.0.tunnels.lock().unwrap().push(child);
            Ok((Box::new(reader) as Reader, Box::new(writer) as Writer))
        })
    }
}

struct OneHost(Arc<Host>);

impl Machines for OneHost {
    fn open<'a>(
        &'a self,
        _app: &'a AppHandle,
        _host: &'a str,
    ) -> ShellFuture<'a, Result<Arc<dyn Machine>, Failure>> {
        Box::pin(async move {
            if self.0.reachable.load(Ordering::SeqCst) {
                Ok(Arc::new(Shell(self.0.clone())) as Arc<dyn Machine>)
            } else {
                Err(ComputeError { code: ERR_SSH_UNREACHABLE, message: "No way.".into() }.into())
            }
        })
    }
}

/// The keychain of the laptop.
#[derive(Default)]
struct Keychain(Mutex<Option<String>>);

impl VaultBackend for Keychain {
    fn read(&self) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn write(&self, value: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(value.to_string());
        Ok(())
    }
    fn delete(&self) -> Result<(), String> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
    fn read_legacy(&self, _: &str, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn delete_legacy(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// The package that a build makes.
fn package(at: &Path) {
    let program = Path::new(env!("CARGO_BIN_EXE_synthesis-host"));
    std::fs::create_dir_all(at).unwrap();
    let system = if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let name = format!("synthesis-host-{system}-{}.tar.gz", std::env::consts::ARCH);
    let packed = std::process::Command::new("tar")
        .arg("czf")
        .arg(at.join(name))
        .arg("-C")
        .arg(program.parent().unwrap())
        .arg("synthesis-host")
        .status()
        .unwrap();
    assert!(packed.success());
}

fn repository(at: &Path) -> String {
    std::fs::create_dir_all(at).unwrap();
    std::fs::write(at.join("README.md"), "# Widgets\n").unwrap();
    let steps =
        ["init -q -b main", "add .", "-c user.name=A -c user.email=a@example.com commit -qm First"];
    for step in steps {
        let git = std::process::Command::new("git").args(step.split(' ')).current_dir(at).status();
        assert!(git.unwrap().success());
    }
    at.canonicalize().unwrap().to_string_lossy().into_owned()
}

/// Ends the service of the test, also where the test fails.
struct Ends(Arc<Host>);

impl Drop for Ends {
    fn drop(&mut self) {
        let _ = std::process::Command::new(env!("CARGO_BIN_EXE_synthesis-host"))
            .arg("stop")
            .env("SYNTHESIS_HOST_HOME", self.0.home.join(".synthesis-host"))
            .output();
    }
}

struct Laptop {
    app: AppHandle,
    events: Arc<Mutex<Vec<(String, Value)>>>,
}

impl Laptop {
    async fn ask(&self, window: &str, cmd: &str, args: Value) -> Value {
        match invoke(&self.app, window, cmd, args).await {
            Ok(answer) => answer,
            Err(error) => panic!("{cmd}: {error}"),
        }
    }

    async fn state(&self) -> Value {
        self.ask("other", "list_environments", json!({})).await[0].take()
    }

    async fn until_state(&self, state: &str, transport: Value) {
        let ends = tokio::time::Instant::now() + LIMIT;
        loop {
            let now = self.state().await;
            if now["state"] == json!(state) && now["transport"] == transport {
                return;
            }
            assert!(tokio::time::Instant::now() < ends, "no {state} {transport}: {now}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn until_event(&self, name: &str, accepts: impl Fn(&Value) -> bool) {
        let ends = tokio::time::Instant::now() + LIMIT;
        loop {
            let heard = self.events.lock().unwrap().iter().any(|(n, p)| n == name && accepts(p));
            if heard {
                return;
            }
            assert!(tokio::time::Instant::now() < ends, "no event {name}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

// RNC-FR-INST, RNC-FR-SSHX, RNC-FR-ROUT, RNC-FR-ADDR, RNC-FR-EVTS, RNC-FR-FILE,
// RNC-FR-RETR, RNC-FR-SYNC, RNC-FR-PSSH, RNC-FR-WAYS, RNC-FR-LAPT, RNV-FR-COPY,
// RNV-FR-DTCH: the author adds a host, works in a project of it, loses the link,
// comes back, and moves between the two ways.
#[tokio::test(flavor = "multi_thread")]
async fn the_author_works_on_a_host() {
    let folder = tempfile::tempdir().unwrap();
    let packages = folder.path().join("packages");
    package(&packages);
    std::env::set_var("SYNTHESIS_HOST_PACKAGES", &packages);
    let host = Arc::new(Host {
        home: folder.path().join("h"),
        reachable: AtomicBool::new(true),
        tunnels: Mutex::default(),
    });
    std::fs::create_dir_all(&host.home).unwrap();
    let _ends = Ends(host.clone());
    let project = repository(&host.home.join("widgets"));

    let app = laptop(
        &folder.path().join("laptop"),
        Box::new(Keychain::default()),
        Box::new(OneHost(host.clone())),
        Box::new(|_, _, _| {}),
    );
    let events: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    for name in ["environment-changed", "project-resynced", "project-tree-changed"] {
        let events = events.clone();
        app.listen_any(name, move |event| {
            let payload = serde_json::from_str(event.payload()).unwrap_or(Value::Null);
            events.lock().unwrap().push((name.to_string(), payload));
        });
    }
    open_window(app.handle(), "main");
    open_window(app.handle(), "other");
    let laptop = Laptop { app: app.handle().clone(), events };

    // The host has nothing, so the program is installed first.
    let input = json!({ "input": { "sshHost": "h1" } });
    let added = laptop.ask("main", "connect_environment", input).await;
    assert_eq!(added["failure"], Value::Null, "{added}");
    assert_eq!(added["environment"]["state"], json!("connected"), "{added}");
    laptop.until_event("environment-changed", |event| event["step"] == json!("install")).await;
    let id = added["environment"]["id"].as_str().unwrap().to_string();
    let home = json!({ "environment": id, "path": "" });
    let listed = laptop.ask("main", "list_environment_folder", home).await;
    assert_eq!(listed["folders"][0], json!({ "name": "widgets", "repository": true }));

    let address = format!("remote://{id}{project}");
    let own = json!({ "projectId": address, "path": "" });
    let opened = laptop.ask("main", "open_project_at_path", json!({ "path": address })).await;
    assert_eq!((&opened["path"], &opened["name"]), (&json!(address), &json!("widgets")));
    let recent = laptop.ask("main", "list_recent_projects", json!({})).await;
    assert_eq!(recent[0]["path"], json!(address), "{recent}");
    let tree = laptop.ask("main", "list_tree_children", own.clone()).await;
    assert!(tree.to_string().contains("README.md"), "{tree}");
    std::fs::write(Path::new(&project).join("new.md"), "x").unwrap();
    laptop.until_event("project-tree-changed", |event| event["projectId"] == json!(address)).await;

    // Settings: two stores, and a copy from one to the other.
    let limit = |window: &'static str| laptop.ask(window, "load_document_limit_percent", json!({}));
    laptop.ask("other", "save_document_limit_percent", json!({ "percent": 77 })).await;
    assert_ne!(limit("main").await, json!(77));
    let copy = json!({ "environment": id, "groups": ["limits"] });
    assert_eq!(laptop.ask("main", "copy_settings_to_environment", copy).await, json!([]));
    assert_eq!(limit("main").await, json!(77));

    // A file for the author is written on the laptop.
    let saved = folder.path().join("saved.log");
    let export = json!({ "projectId": address, "filter": {}, "destinationPath": saved });
    laptop.ask("main", "export_logs", export).await;
    assert!(std::fs::metadata(&saved).unwrap().len() > 0);
    let left = std::fs::read_dir(host.home.join(".synthesis-host/exports")).unwrap().count();
    assert_eq!(left, 0, "the host keeps no copy");

    // The laptop closes and opens again.
    host.reachable.store(false, Ordering::SeqCst);
    host.cut();
    laptop.until_state("reconnecting", Value::Null).await;
    host.reachable.store(true, Ordering::SeqCst);
    laptop.ask("main", "retry_environment", json!({ "environment": id })).await;
    laptop.until_event("project-resynced", |event| event["projectId"] == json!(address)).await;
    let tree = laptop.ask("main", "list_tree_children", own.clone()).await;
    assert!(tree.to_string().contains("new.md"), "{tree}");

    // Direct connections, for a laptop that is paired through the SSH one.
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let direct = json!({ "enabled": true, "address": "127.0.0.1", "port": free });
    let change = json!({ "environment": id, "direct": direct });
    laptop.ask("main", "set_direct_connections", change).await;
    let named = json!({ "environment": id });
    let status = laptop.ask("main", "pair_connected_laptop", named.clone()).await;
    assert_eq!(status["paired"], json!(true));
    host.reachable.store(false, Ordering::SeqCst);
    host.cut();
    laptop.until_state("connected", json!("direct")).await;
    let tree = laptop.ask("main", "list_tree_children", own.clone()).await;
    assert!(tree.to_string().contains("README.md"));

    // A laptop that is removed loses its connection, and SSH stays a way.
    let paired = laptop.ask("main", "list_paired_laptops", named.clone()).await;
    let remove = json!({ "environment": id, "laptop": paired[0]["id"] });
    let _ = invoke(&laptop.app, "main", "remove_paired_laptop", remove).await;
    laptop.until_state("reconnecting", Value::Null).await;
    host.reachable.store(true, Ordering::SeqCst);
    laptop.ask("main", "retry_environment", json!({ "environment": id })).await;
    laptop.until_state("connected", json!("ssh")).await;

    // The window closes, and the project stays open on the host.
    laptop.ask("main", "close_project", json!({ "projectId": address })).await;
    let status = laptop.ask("main", "environment_status", named).await;
    assert_eq!(status["openProjects"], json!([project]), "{status}");
    laptop.ask("main", "disconnect_environment", json!({ "environment": id })).await;
    laptop.until_state("disconnected", Value::Null).await;
}
