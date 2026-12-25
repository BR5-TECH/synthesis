//! The whole way of the author: a laptop with the state, the commands, and the
//! routes of the application, and a host that is a folder of this computer
//! (`RNC-remote-connection.md`). The program is installed from its package, as on
//! a real host.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use synthesis_lib::compute::shell::{Input, OutputSink, RemoteShell, ShellFuture, Tunnel};
use synthesis_lib::compute::{ComputeError, ERR_SSH_UNREACHABLE};
use synthesis_lib::environment::laptop::reach::{Asks, Failure, Machine, Machines, Reader, Writer};
use synthesis_lib::environment::laptop::rehearsal::{invoke, start};
use synthesis_lib::environment::pairing::Code;
use synthesis_lib::runtime::AppHandle;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

mod support;
use support::Laptop;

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
        let path = std::env::var("PATH").unwrap_or_default();
        sh.env("PATH", format!("{}:{path}", self.home.join("bin").display()));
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

    fn address(&self) -> String {
        "box".to_string()
    }
}

struct OneHost(Arc<Host>);

/// Where the host asks the author for an approval.
const APPROVAL: &str = "https://login.example.com/a/1f2";

impl Machines for OneHost {
    fn open<'a>(
        &'a self,
        _app: &'a AppHandle,
        _host: &'a str,
        asks: Asks<'a>,
    ) -> ShellFuture<'a, Result<Arc<dyn Machine>, Failure>> {
        Box::pin(async move {
            if self.0.reachable.load(Ordering::SeqCst) {
                asks(Some(APPROVAL));
                asks(None);
                Ok(Arc::new(Shell(self.0.clone())) as Arc<dyn Machine>)
            } else {
                Err(ComputeError { code: ERR_SSH_UNREACHABLE, message: "No way.".into() }.into())
            }
        })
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

// RNC-FR-INST, RNC-FR-SSHX, RNC-FR-ROUT, RNC-FR-ADDR, RNC-FR-EVTS, RNC-FR-FILE,
// RNC-FR-RETR, RNC-FR-SYNC, RNC-FR-HMQE, RNC-FR-OZKD, RNC-FR-PSSH, RNC-FR-WAYS, RNC-FR-LAPT, RNV-FR-COPY,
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

    let laptop = Laptop::new(&folder.path().join("laptop"), Box::new(OneHost(host.clone())));

    // The host has nothing, so the program is installed first.
    let input = json!({ "input": { "sshHost": "h1" } });
    let added = laptop.ask("main", "connect_environment", input).await;
    assert_eq!(added["failure"], Value::Null, "{added}");
    assert_eq!(added["environment"]["state"], json!("connected"), "{added}");
    laptop.until_event("environment-changed", |event| event["step"] == json!("install")).await;
    let id = added["environment"]["id"].as_str().unwrap().to_string();
    // CPV-FR-CLDC, RNC-FR-STAT: the first connection has no id yet.
    for asks in [Value::Null, json!(id)] {
        let is_there = |event: &Value| {
            let told = (&event["step"], &event["approval"], &event["id"]);
            told == (&json!("approve"), &json!(APPROVAL), &asks)
        };
        laptop.until_event("environment-changed", is_there).await;
    }
    let now = &added["environment"];
    assert_eq!((&now["address"], &now["approval"]), (&json!("box"), &Value::Null), "{added}");
    let home = json!({ "environment": id, "path": "" });
    let listed = laptop.ask("main", "list_environment_folder", home).await;
    assert_eq!(listed["folders"][0], json!({ "name": "widgets", "repository": true }));

    // RNV-FR-XGPE: a project of the laptop comes to the home folder one time, next
    // to another folder of its name.
    let url = json!({ "environment": id, "url": format!("file://{project}") });
    for _ in 0..2 {
        let cloned = laptop.ask("main", "clone_environment_repository", url.clone()).await;
        let path = cloned["path"].as_str().unwrap_or_default();
        assert!(path.ends_with("/widgets-2") && Path::new(path).join(".git").exists(), "{cloned}");
    }

    let address = format!("remote://{id}{project}");
    let own = json!({ "projectId": address, "path": "" });
    let opened = laptop.ask("main", "open_project_at_path", json!({ "path": address })).await;
    assert_eq!((&opened["path"], &opened["name"]), (&json!(address), &json!("widgets")));
    let recent = laptop.ask("main", "list_recent_projects", json!({})).await;
    assert_eq!(recent[0]["path"], json!(address), "{recent}");
    let tree = laptop.ask("main", "list_tree_children", own.clone()).await;
    assert!(tree.to_string().contains("README.md"), "{tree}");
    laptop.forget_events();
    std::fs::write(Path::new(&project).join("new.md"), "x").unwrap();
    laptop.until_event("project-tree-changed", |event| event["projectId"] == json!(address)).await;

    let make = |name: &str| json!({ "environment": id, "folder": listed["path"], "name": name });
    let made = laptop.ask("main", "create_environment_folder", make("fresh")).await;
    assert!(Path::new(made["path"].as_str().unwrap()).is_dir(), "{made}");
    std::fs::create_dir(host.home.join("fresh/.git")).unwrap();
    for refused in ["fresh", "../out", ""] {
        let answer = invoke(&laptop.app, "main", "create_environment_folder", make(refused)).await;
        assert!(answer.is_err(), "{refused}");
    }
    let inside = json!({ "environment": id, "folder": made["path"], "name": "in" });
    let answer = invoke(&laptop.app, "main", "create_environment_folder", inside).await;
    assert!(answer.is_err(), "a repository is around it");

    // Settings: two stores, and a copy from one to the other.
    let limit = |window: &'static str| laptop.ask(window, "load_document_limit_percent", json!({}));
    laptop.ask("other", "save_document_limit_percent", json!({ "percent": 77 })).await;
    assert_ne!(limit("main").await, json!(77));
    let copy = json!({ "environment": id, "groups": ["limits"] });
    assert_eq!(laptop.ask("main", "copy_settings_to_environment", copy).await, json!([]));
    assert_eq!(limit("main").await, json!(77));
    // A key that changes on the laptop after its copy is named, until it is copied.
    let changed = || laptop.ask("main", "list_changed_settings", json!({ "environment": id }));
    let cloud = |secret: &str, id: Value| {
        let provider = json!({ "id": id, "label": "C", "kind": "hetzner", "secret": secret });
        laptop.ask("other", "save_compute_provider", json!({ "provider": provider }))
    };
    let compute = json!({ "environment": id, "groups": ["compute"] });
    let saved_cloud = cloud("token-1-abcdefgh", Value::Null).await;
    laptop.ask("main", "copy_settings_to_environment", compute.clone()).await;
    assert_eq!(changed().await, json!([]));
    cloud("token-2-abcdefgh", saved_cloud["id"].clone()).await;
    assert_eq!(changed().await, json!(["compute"]));
    // The host keeps its own settings of the provider, and takes the token alone.
    let mut there = laptop.ask("main", "list_compute_providers", own.clone()).await[0].take();
    there["label"] = json!("Of the host");
    let change = json!({ "projectId": address, "provider": there });
    laptop.ask("main", "save_compute_provider", change).await;
    let mut token = compute;
    token["secretsOnly"] = json!(true);
    laptop.ask("main", "copy_settings_to_environment", token).await;
    assert_eq!(changed().await, json!([]));
    let there = laptop.ask("main", "list_compute_providers", own.clone()).await[0].take();
    let mine = laptop.ask("other", "list_compute_providers", json!({})).await[0].take();
    assert_eq!(there["label"], json!("Of the host"));
    assert_eq!(there["maskedHint"], mine["maskedHint"], "{there} {mine}");

    // A file for the author is written on the laptop.
    let saved = folder.path().join("saved.log");
    let export = json!({ "projectId": address, "filter": {}, "destinationPath": saved });
    laptop.ask("main", "export_logs", export).await;
    assert!(std::fs::metadata(&saved).unwrap().len() > 0);
    let left = std::fs::read_dir(host.home.join(".synthesis-host/exports")).unwrap().count();
    assert_eq!(left, 0, "the host keeps no copy");

    // The laptop closes and opens again. The second time, the service crashed in the
    // meantime.
    for (crash, event) in [(false, "project-continued"), (true, "project-resynced")] {
        host.reachable.store(false, Ordering::SeqCst);
        host.cut();
        laptop.until_state("reconnecting", Value::Null).await;
        if crash {
            let script = "kill -9 $(cat ~/.synthesis-host/service.pid)";
            assert!(host.sh(script).status().await.unwrap().success());
        }
        host.reachable.store(true, Ordering::SeqCst);
        // Nobody asks for a try.
        laptop.until_event(event, |event| event["projectId"] == json!(address)).await;
    }
    // RNC-FR-XGUA: the log of the laptop says how the connections ended and came back.
    let logs = laptop
        .ask("other", "query_logs", json!({ "filter": {}, "cursor": null, "limit": 1000 }))
        .await;
    let logs = logs.to_string();
    for text in ["an environment came back", "continued", "resynced", "sentPackedBytes"] {
        assert!(logs.contains(text), "{text}: {logs}");
    }
    let tree = laptop.ask("main", "list_tree_children", own.clone()).await;
    assert!(tree.to_string().contains("new.md"), "{tree}");

    // RNV-FR-KTYA: the service starts again, so that it has the rights that an
    // installation gave to the user, and its projects stay open. The Docker of the
    // host is a program that always succeeds, so that nothing is installed.
    let docker = host.home.join("bin/docker");
    std::fs::create_dir_all(docker.parent().unwrap()).unwrap();
    std::fs::write(&docker, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&docker, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let pid = || std::fs::read_to_string(host.home.join(".synthesis-host/service.pid")).unwrap();
    let before = pid();
    let install = json!({ "environment": id, "what": "docker" });
    let installed = laptop.ask("main", "install_environment_tools", install).await;
    assert_eq!(installed["state"], json!("installed"), "{installed}");
    assert_ne!(pid(), before);
    let status = laptop.ask("main", "environment_status", json!({ "environment": id })).await;
    assert_eq!(status["openProjects"], json!([project]), "{status}");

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
    laptop.ask("main", "remove_paired_laptop", remove).await;
    laptop.until_state("reconnecting", Value::Null).await;
    host.reachable.store(true, Ordering::SeqCst);
    laptop.ask("main", "retry_environment", json!({ "environment": id })).await;
    laptop.until_state("connected", json!("ssh")).await;

    // RNC-FR-VOKH, RNC-FR-ZQTB: a corrected sign-in is saved on its own host, and
    // the connection is to the other one.
    let jump = json!({ "label": "Gate", "host": "gate", "user": "a", "auth": "automatic" });
    let input = json!({ "input": { "sshHost": "h1", "newHost": jump } });
    let again = laptop.ask("main", "connect_environment", input).await;
    assert_eq!((&again["sshHost"], &again["failure"]), (&json!("h1"), &Value::Null), "{again}");
    let hosts = laptop.ask("main", "list_laptop_ssh_hosts", json!({})).await;
    assert!(hosts.to_string().contains("Gate"), "{hosts}");

    // RNC-FR-OZKD: the keys of a window go out in the order of their calls.
    let mut keys = json!({ "projectId": address });
    keys["target"] = json!({ "kind": "worktree", "path": project });
    keys["kind"] = json!("host_shell");
    let terminal = laptop.ask("main", "create_terminal", keys.clone()).await;
    keys["terminalId"] = terminal["id"].clone();
    let line = "printf '%s' 0123456789abcdefghijklmnopqrstuvwxyz >keys; touch typed\n";
    let calls: Vec<_> = line
        .chars()
        .map(|key| {
            let mut args = keys.clone();
            args["data"] = json!(key.to_string());
            start(&laptop.app, "main", "write_terminal_input", args)
        })
        .collect();
    for call in calls {
        assert_eq!(call.await.unwrap(), Ok(()));
    }
    let typed = Path::new(&project).join("typed");
    let ends = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !typed.exists() {
        assert!(std::time::Instant::now() < ends, "the shell did not run the line");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let written = std::fs::read_to_string(Path::new(&project).join("keys")).unwrap();
    assert_eq!(written, "0123456789abcdefghijklmnopqrstuvwxyz");

    // The window closes, and the project stays open on the host.
    laptop.ask("main", "close_project", json!({ "projectId": address })).await;
    let status = laptop.ask("main", "environment_status", named).await;
    assert_eq!(status["openProjects"], json!([project]), "{status}");
    laptop.ask("main", "disconnect_environment", json!({ "environment": id })).await;
    laptop.until_state("disconnected", Value::Null).await;
}

// RNC-FR-DOFF, RNC-FR-PAIR, RNC-FR-TLSM, RNC-FR-LAPT, RNC-FR-FAIL: a host with no
// SSH accepts the laptop with the code that its program shows, and no other one.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_pairs_a_laptop_on_the_network() {
    let folder = tempfile::tempdir().unwrap();
    let host = Arc::new(Host {
        home: folder.path().join("h"),
        reachable: AtomicBool::new(false),
        tunnels: Mutex::default(),
    });
    std::fs::create_dir_all(&host.home).unwrap();
    let _ends = Ends(host.clone());
    let program = |args: &[&str]| {
        let home = host.home.join(".synthesis-host");
        let mut program = std::process::Command::new(env!("CARGO_BIN_EXE_synthesis-host"));
        let done = program.args(args).env("SYNTHESIS_HOST_HOME", home).output().unwrap();
        let text = String::from_utf8(if done.status.success() { done.stdout } else { done.stderr });
        (done.status.success(), text.unwrap().trim().to_string())
    };
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let laptop = Laptop::new(&folder.path().join("laptop"), Box::new(OneHost(host.clone())));
    let pair = |code: String| laptop.ask("main", "pair_environment", json!({ "code": code }));

    let (made, code) = program(&["pair", &free.to_string()]);
    assert!(made, "{code}");
    // The program is where a laptop puts it, so a later start finds it.
    assert!(host.home.join(".synthesis-host/bin/current/synthesis-host").is_file());
    let good = Code::from_text(&code).unwrap();
    assert_eq!((&good.addresses, good.port), (&vec!["127.0.0.1".to_string()], free.port()));
    let other_secret = Code { secret: "wrong".to_string(), ..good.clone() };
    let other_service = Code { environment: "ab".repeat(16), ..good.clone() };
    for (code, refusal) in [
        ("hello".to_string(), "pairing_code_invalid"),
        (other_secret.to_text(), "pairing_code_invalid"),
        (other_service.to_text(), "environment_identity_mismatch"),
    ] {
        let answer = pair(code).await;
        assert_eq!(answer["failure"]["code"], json!(refusal), "{answer}");
    }
    assert_eq!(laptop.ask("main", "list_environments", json!({})).await, json!([]));

    let paired = pair(code.clone()).await;
    assert_eq!(paired["failure"], Value::Null, "{paired}");
    assert_eq!(paired["environment"]["transport"], json!("direct"), "{paired}");
    let again = pair(code).await;
    assert_eq!(again["failure"]["code"], json!("pairing_code_invalid"), "one code, one laptop");

    // Another computer removes this laptop. It stays out until the author pairs it
    // again.
    let id = paired["environment"]["id"].as_str().unwrap();
    program(&["stop"]);
    let ends = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while program(&["status"]).0 {
        assert!(std::time::Instant::now() < ends, "the service did not end");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let config = host.home.join(".synthesis-host/config.json");
    let mut stored: Value = serde_json::from_slice(&std::fs::read(&config).unwrap()).unwrap();
    assert_eq!(stored["laptops"].as_array().map(Vec::len), Some(1), "{stored}");
    stored["laptops"] = json!([]);
    std::fs::write(&config, stored.to_string()).unwrap();
    assert!(program(&["pair", &free.to_string()]).0);
    let input = json!({ "input": { "environment": id } });
    let refused = laptop.ask("main", "connect_environment", input).await;
    assert_eq!(refused["failure"]["code"], json!("laptop_not_paired"), "{refused}");
    assert_eq!(laptop.state().await["state"], json!("failed"));
    let (made, code) = program(&["pair"]);
    assert!(made, "{code}");
    // RNC-FR-MRVY: the code of a host behind a router names no address that the
    // laptop reaches, so the author enters one.
    let inside =
        Code { addresses: vec!["192.0.2.1".to_string()], ..Code::from_text(&code).unwrap() };
    let own = free.to_string();
    let args = json!({ "code": inside.to_text(), "address": own });
    let paired = laptop.ask("main", "pair_environment", args).await;
    assert_eq!(paired["failure"], Value::Null, "{paired}");
    assert_eq!(paired["environment"]["address"], json!("127.0.0.1"), "{paired}");
    assert_eq!(laptop.state().await["ownAddresses"], json!([own]));

    // RNV-FR-SLJD: with no SSH, the author installs by hand.
    let install = json!({ "environment": id, "what": "docker" });
    let by_hand = laptop.ask("main", "install_environment_tools", install).await;
    assert_eq!(by_hand["state"], json!("by_hand"), "{by_hand}");
    assert!(by_hand["command"].as_str().unwrap().starts_with("sudo "), "{by_hand}");

    // The answer comes before the connection ends. With the switch off, nothing listens on the port.
    let off = json!({ "enabled": false, "address": "127.0.0.1", "port": free.port() });
    let change = json!({ "environment": id, "direct": off });
    let status = laptop.ask("main", "set_direct_connections", change).await;
    assert_eq!(status["direct"]["enabled"], json!(false));
    let ends = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while std::net::TcpStream::connect(free).is_ok() {
        assert!(std::time::Instant::now() < ends, "the port is still open");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let (made, refusal) = program(&["pair"]);
    assert!(!made && refusal.contains("synthesis-host pair 0.0.0.0:7421"), "{refusal}");
}
