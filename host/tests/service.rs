//! The service as a laptop meets it: the real program, joined through its
//! standard streams as the SSH transport does
//! (`RNV-remote-environments.md`, `RNC-remote-connection.md`).

use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use synthesis_lib::environment::link::{greet, Link, Sink, Waiting};
use synthesis_lib::environment::protocol::{Host, Laptop, Message};

const PROGRAM: &str = env!("CARGO_BIN_EXE_synthesis-host");
/// Only a failure waits for it.
const LIMIT: Duration = Duration::from_secs(60);

/// Everything that a connection brought.
#[derive(Default)]
struct Heard {
    events: Mutex<Vec<(String, Value)>>,
    output: Mutex<Vec<u8>>,
    taken: Mutex<Vec<(String, String)>>,
    key: Mutex<Option<String>>,
    /// The last connection goes on where the one before stopped.
    continued: Mutex<bool>,
}

impl Sink for Heard {
    fn event(&self, name: &str, _project: Option<&str>, body: Vec<u8>) {
        let payload = serde_json::from_slice(&body).unwrap_or(Value::Null);
        self.events.lock().unwrap().push((name.to_string(), payload));
    }
    fn channel(&self, _window: &str, _channel: u32, _raw: bool, body: Vec<u8>) {
        self.output.lock().unwrap().extend(body);
    }
    fn resync(&self) {}
    fn taken(&self, window: &str, by: &str) {
        self.taken.lock().unwrap().push((window.to_string(), by.to_string()));
    }
    fn vault_key(&self, key: &str) {
        *self.key.lock().unwrap() = Some(key.to_string());
    }
    fn port_data(&self, _stream: u64, _body: Vec<u8>) {}
    fn port_closed(&self, _stream: u64) {}
}

struct Computer {
    laptop: Laptop,
    link: Arc<Link>,
    heard: Arc<Heard>,
}

impl Computer {
    fn new(name: &str) -> Self {
        Self {
            laptop: Laptop { id: format!("{name}-000000000000"), name: name.to_string() },
            link: Arc::default(),
            heard: Arc::default(),
        }
    }

    /// Connect through `synthesis-host connect`. The returned process is the
    /// tunnel: its end is a lost link.
    async fn connect(&self, home: &Path) -> (Host, tokio::process::Child) {
        let mut tunnel = tokio::process::Command::new(PROGRAM)
            .arg("connect")
            .env("SYNTHESIS_HOST_HOME", home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let (reader, writer) = (tunnel.stdout.take().unwrap(), tunnel.stdin.take().unwrap());
        let greeted = greet(reader, writer, &self.laptop, None, self.link.comes_back()).await;
        let greeted = greeted.unwrap();
        let host = greeted.host.clone();
        *self.heard.continued.lock().unwrap() = greeted.continues();
        let (link, heard) = (self.link.clone(), self.heard.clone());
        tokio::spawn(async move { link.serve(greeted, heard.as_ref()).await });
        until("the link", || self.link.is_up()).await;
        (host, tunnel)
    }

    async fn ask(&self, window: &str, cmd: &str, args: Value) -> Result<Value, Value> {
        let body = args.to_string().into_bytes();
        let reply = self.link.request(window, cmd, Vec::new(), false, body).await;
        let reply = reply.map_err(|error| Value::String(error.wire()))?;
        let value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
        if reply.ok {
            Ok(value)
        } else {
            Err(value)
        }
    }

    fn output(&self) -> String {
        String::from_utf8_lossy(&self.heard.output.lock().unwrap()).into_owned()
    }
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let ends = tokio::time::Instant::now() + LIMIT;
    while !done() {
        assert!(tokio::time::Instant::now() < ends, "not in time: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Ends the service of a test, also where the test fails.
struct Environment(tempfile::TempDir);

impl Environment {
    fn home(&self) -> std::path::PathBuf {
        self.0.path().join("env")
    }

    fn program(&self, command: &str) -> std::process::Output {
        std::process::Command::new(PROGRAM)
            .args(command.split(' '))
            .env("SYNTHESIS_HOST_HOME", self.home())
            .output()
            .unwrap()
    }
}

impl Drop for Environment {
    fn drop(&mut self) {
        self.program("stop");
    }
}

fn repository(at: &Path) -> String {
    std::fs::create_dir_all(at).unwrap();
    std::fs::write(at.join("README.md"), "# Widgets\n").unwrap();
    let steps =
        ["init -q -b main", "add .", "-c user.name=A -c user.email=a@example.com commit -qm First"];
    for step in steps {
        let mut git = std::process::Command::new("git");
        let git = git.args(step.split(' ')).current_dir(at).status().unwrap();
        assert!(git.success());
    }
    at.canonicalize().unwrap().to_string_lossy().into_owned()
}

// RNV-FR-SVCE, RNV-FR-DTCH, RNC-FR-SSHX, RNC-FR-ROUT, RNC-FR-EVTS, RNC-FR-STRM,
// RNC-FR-TAKE, RNC-FR-ONCE, RNC-FR-OZKD, RNC-FR-HMQE, TRS-FR-VQNB, RNV-FR-STOP: a laptop works in a project of the host,
// loses its link, and comes back to work that went on.
#[tokio::test(flavor = "multi_thread")]
async fn a_laptop_works_in_a_project_and_comes_back_to_it() {
    let environment = Environment(tempfile::tempdir().unwrap());
    let project = repository(&environment.0.path().join("widgets"));
    let one = Computer::new("one");
    let (host, mut tunnel) = one.connect(&environment.home()).await;
    assert_eq!((host.os.as_str(), host.locked), (std::env::consts::OS, false));

    let own = json!({ "projectId": project });
    let opened = one.ask("w", "open_project_at_path", json!({ "path": project })).await.unwrap();
    assert_eq!(opened["path"], json!(project));
    let refused = one.ask("w", "no_such_command", json!({})).await.unwrap_err();
    assert!(refused.to_string().contains("no_such_command"), "{refused}");

    // A request that comes two times, as after a lost link, runs one time.
    let mut create = own.clone();
    create["target"] = json!({ "kind": "worktree", "path": project });
    create["kind"] = json!("host_shell");
    for _ in 0..2 {
        let same = Message::Request {
            id: "same".to_string(),
            window: "w".to_string(),
            cmd: "create_terminal".to_string(),
            raw: false,
            headers: Vec::new(),
            has: None,
            base: None,
        };
        one.link.send(same, create.to_string().into_bytes());
    }

    // A terminal, whose shell stays while the laptop is away.
    let terminal = one.ask("w", "create_terminal", create).await.unwrap();
    let mut attach = own.clone();
    attach["terminalId"] = terminal["id"].clone();
    attach["output"] = json!("__CHANNEL__:7");
    let mut write = own.clone();
    write["terminalId"] = terminal["id"].clone();
    let attached = one.ask("w", "attach_terminal", attach.clone()).await.unwrap();
    let file = |name: &str| environment.0.path().join(name);
    let (go, pid, done) = (file("go"), file("pid"), file("done"));
    // The shell goes on while the laptop is away, and not before.
    // It then writes more than a window takes without an acknowledgement.
    let line = format!(
        "echo $$ >{}; printf 'a%sb\\n' 1; while [ ! -e {} ]; do sleep 0.1; done; head -c 3000000 /dev/zero | tr '\\0' x; printf 'c%sd\\n' 2; touch {}\n",
        pid.display(),
        go.display(),
        done.display()
    );
    // Each key goes out before the answer of the one before.
    let keys: Vec<Waiting> = line
        .chars()
        .map(|key| {
            write["data"] = json!(key.to_string());
            let body = write.to_string().into_bytes();
            one.link.begin("w", "write_terminal_input", Vec::new(), false, body)
        })
        .collect();
    for key in keys {
        assert!(one.link.wait(key).await.unwrap().ok);
    }
    until("the first output", || one.output().contains("a1b")).await;

    tunnel.kill().await.unwrap();
    until("the lost link", || !one.link.is_up()).await;
    std::fs::write(&go, "").unwrap();
    until("the end of the program", || done.exists()).await;
    let has = one.heard.output.lock().unwrap().len() as u64;
    let before = attached["historyBytes"].as_u64().unwrap();
    let position = attached["position"].as_u64().unwrap() + has - before;
    let (second, _tunnel) = one.connect(&environment.home()).await;
    assert_eq!(second.run, host.run, "the same service");
    assert!(*one.heard.continued.lock().unwrap(), "the laptop was away for a short time");
    let back = one.ask("w", "resume_environment_project", json!({ "path": project })).await;
    assert_eq!(back.unwrap(), json!({ "takenBy": null }));
    one.heard.output.lock().unwrap().clear();
    attach["after"] = json!(position);
    let again = one.ask("w", "attach_terminal", attach).await.unwrap();
    assert_eq!(again["continued"], json!(true), "{again}");
    until("the later output", || one.output().contains("c2d")).await;
    assert!(!one.output().contains("a1b"), "the window has it");

    // A second laptop takes the project over, and its work goes on.
    let two = Computer::new("two");
    let (_, _second_tunnel) = two.connect(&environment.home()).await;
    two.ask("x", "open_project_at_path", json!({ "path": project })).await.unwrap();
    until("the takeover", || !one.heard.taken.lock().unwrap().is_empty()).await;
    assert_eq!(*one.heard.taken.lock().unwrap(), [("w".to_string(), "two".to_string())]);
    let terminals = two.ask("x", "list_terminals", own.clone()).await.unwrap();
    assert_eq!(terminals.as_array().map(Vec::len), Some(2), "{terminals}");
    assert_eq!(terminals[0]["state"], json!("running"), "{terminals}");

    let late = one.ask("w", "resume_environment_project", json!({ "path": project })).await;
    assert_eq!(late.unwrap(), json!({ "takenBy": "two" }), "it does not take it back by itself");

    two.ask("x", "stop_environment_project", json!({ "project": project })).await.unwrap();
    let status = two.ask("x", "environment_status", json!({})).await.unwrap();
    assert_eq!(status["openProjects"], json!([]), "{status}");
    let pid = std::fs::read_to_string(pid).unwrap();
    until("the end of the shell", || {
        let alive = std::process::Command::new("kill").args(["-0", pid.trim()]).output();
        !alive.unwrap().status.success()
    })
    .await;
}

// RNV-FR-UNST: an open terminal holds up the removal, and `now` ends it. The
// data of the author stays.
#[tokio::test(flavor = "multi_thread")]
async fn an_uninstall_waits_for_work_and_keeps_the_data() {
    let environment = Environment(tempfile::tempdir().unwrap());
    let project = repository(&environment.0.path().join("widgets"));
    let one = Computer::new("one");
    let (_, _tunnel) = one.connect(&environment.home()).await;
    one.ask("w", "open_project_at_path", json!({ "path": project })).await.unwrap();
    let create = json!({
        "projectId": project,
        "target": { "kind": "worktree", "path": project },
        "kind": "host_shell",
    });
    one.ask("w", "create_terminal", create).await.unwrap();
    let programs = environment.home().join("bin/some-build");
    std::fs::create_dir_all(&programs).unwrap();

    let refused = environment.program("uninstall");
    assert_eq!(refused.status.code(), Some(1));
    assert!(programs.exists());
    let status = one.ask("w", "environment_status", json!({})).await.unwrap();
    assert_eq!(status["openProjects"].as_array().map(Vec::len), Some(1), "{status}");

    let done = environment.program("uninstall now");
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(done.status.success(), "{said}");
    assert!(said.contains(&*environment.home().to_string_lossy()), "{said}");
    assert!(!environment.home().join("bin").exists());
    assert!(environment.home().join("identity.json").exists());
    assert!(std::path::Path::new(&project).join(".git").exists());
}

// RNV-FR-ONLY, RNV-FR-LCKD, RNV-FR-OPNS, RNV-FR-STRT, RNC-FR-ONCE: a restart
// locks the secrets, the laptop unlocks them, and the project is open again.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_waits_for_the_key_and_goes_on() {
    let environment = Environment(tempfile::tempdir().unwrap());
    let project = repository(&environment.0.path().join("widgets"));
    let one = Computer::new("one");
    let (first, tunnel) = one.connect(&environment.home()).await;
    one.ask("w", "open_project_at_path", json!({ "path": project })).await.unwrap();
    // A secret, so that there is something to lock.
    let provider = json!({ "label": "Cloud", "kind": "hetzner", "secret": "token-1234-abcd" });
    one.ask("w", "save_compute_provider", json!({ "provider": provider })).await.unwrap();
    until("the key", || one.heard.key.lock().unwrap().is_some()).await;
    // Another computer that connects now needs no key and can unlock later.
    let two = Computer::new("two");
    let (_, other_tunnel) = two.connect(&environment.home()).await;
    until("the key of the other computer", || two.heard.key.lock().unwrap().is_some()).await;
    drop(other_tunnel);
    let second = environment.program("serve");
    assert_eq!(second.status.code(), Some(75), "one service for one folder");

    // A crash: nothing is closed.
    let pid = std::fs::read_to_string(environment.home().join("service.pid")).unwrap();
    let killed = std::process::Command::new("kill").args(["-9", pid.trim()]).status().unwrap();
    assert!(killed.success());
    until("the lost link", || !one.link.is_up()).await;
    drop(tunnel);

    let (again, _tunnel) = one.connect(&environment.home()).await;
    assert_ne!(again.run, first.run);
    assert_eq!(again.environment, first.environment, "the same environment");
    assert!(again.locked, "the key was in memory alone");
    let status = one.ask("w", "environment_status", json!({})).await.unwrap();
    assert_eq!(status["locked"], json!(true), "{status}");
    let key = two.heard.key.lock().unwrap().clone().unwrap();
    one.link.send(Message::Unlock { key }, Vec::new());
    let ends = tokio::time::Instant::now() + LIMIT;
    loop {
        let tree =
            one.ask("w", "list_tree_children", json!({ "projectId": project, "path": "" })).await;
        if tree.is_ok_and(|tree| tree.to_string().contains("README.md")) {
            break;
        }
        assert!(tokio::time::Instant::now() < ends, "the project is not open again");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let everything = std::process::Command::new("grep")
        .args(["-r", "token-1234-abcd"])
        .arg(environment.home())
        .output()
        .unwrap();
    assert!(everything.stdout.is_empty(), "a secret stands on the disk");
}
