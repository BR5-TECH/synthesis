//! What an author does with a real host (`task uat:environment`, TSK-FR-UENV): a
//! container with an SSH server and a Docker daemon, the package of the service
//! for Linux, and agent turns in containers of that host.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use synthesis_lib::environment::laptop::reach::SshMachines;

mod support;
use support::Laptop;

const NAME: &str = "synthesis-real-host";
const HOST_IMAGE: &str = "synthesis-real-host";
const AGENT_IMAGE: &str = "synthesis-real-agent";
/// The token that no file of the host can hold.
const TOKEN: &str = "sk-ant-oat01-real-host-secret-value";
const PROJECT: &str = "/home/author/widgets";
/// Only a failure waits for it.
const LIMIT: Duration = Duration::from_secs(180);

fn done(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn docker(args: &[&str]) -> String {
    done(Command::new("docker").args(args))
}

/// The computer that the author reaches with SSH.
struct Host {
    port: u16,
}

impl Host {
    fn start(key: &str) -> Self {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/real-host");
        let folder = here.to_str().unwrap();
        docker(&["build", "--quiet", "--tag", HOST_IMAGE, folder]);
        let agent = here.join("agent");
        docker(&["build", "--quiet", "--tag", AGENT_IMAGE, agent.to_str().unwrap()]);
        let _ = Command::new("docker").args(["rm", "--force", "--volumes", NAME]).output();
        let run = [
            "run",
            "--detach",
            "--privileged",
            "--name",
            NAME,
            "--hostname",
            "real-host",
            "--cgroupns",
            "host",
            "--volume",
            "/sys/fs/cgroup:/sys/fs/cgroup:rw",
            "--tmpfs",
            "/run",
            "--tmpfs",
            "/tmp",
        ];
        // Its data is a volume, so a restart keeps it, as a disk does.
        // The port stays the same at a restart, as the one of a server does.
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let publish = format!("127.0.0.1:{port}:22");
        docker(&[&run[..], &["--publish", &publish, HOST_IMAGE]].concat());
        let host = Self { port };
        host.sh(&format!("echo '{key}' >/home/author/.ssh/authorized_keys && chown author /home/author/.ssh/authorized_keys"));
        host.until("docker info >/dev/null 2>&1");
        let mut saved = Command::new("docker")
            .args(["save", AGENT_IMAGE])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        done(
            Command::new("docker")
                .args(["exec", "--interactive", NAME, "docker", "load"])
                .stdin(saved.stdout.take().unwrap()),
        );
        saved.wait().unwrap();
        host.author(&format!(
            "git config --global user.name Author && git config --global user.email author@example.com \
             && git init -q -b main {PROJECT} && cd {PROJECT} && echo '# Widgets' >README.md \
             && git add . && git commit -qm First"
        ));
        host
    }

    /// As the administrator of the host.
    fn sh(&self, script: &str) -> String {
        docker(&["exec", NAME, "sh", "-c", script])
    }

    fn author(&self, script: &str) -> String {
        docker(&[
            "exec",
            "--user",
            "author",
            "--env",
            "HOME=/home/author",
            NAME,
            "sh",
            "-c",
            script,
        ])
    }

    fn holds(&self, script: &str) -> bool {
        Command::new("docker")
            .args(["exec", NAME, "sh", "-c", script])
            .output()
            .unwrap()
            .status
            .success()
    }

    fn until(&self, script: &str) {
        let ends = Instant::now() + LIMIT;
        while !self.holds(script) {
            assert!(Instant::now() < ends, "never true on the host: {script}");
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// The network goes, and the laptop with it.
    fn cut(&self) {
        self.sh("systemctl stop ssh; pkill -9 sshd; true");
    }

    fn mend(&self) {
        self.sh("systemctl start ssh");
    }

    /// A weak cellular network from here on: 100 KB/s in each direction, and a
    /// delay of 400 ms.
    fn slow_down(&self) {
        self.sh("tc qdisc add dev eth0 root netem delay 400ms 50ms rate 800kbit limit 2000");
        // What comes in cannot wait in a queue here, so the network loses what is too
        // much. A packet of the network of Docker can have 64 KB.
        self.sh("tc qdisc add dev eth0 handle ffff: ingress \
             && tc filter add dev eth0 parent ffff: protocol all matchall \
                action police rate 800kbit burst 128kb mtu 66kb drop");
    }

    fn restart(&self) {
        docker(&["restart", "--time", "5", NAME]);
        self.until("docker info >/dev/null 2>&1");
    }

    /// A file on the disk of the host with the token, if there is one. The image
    /// of a process in memory is no file.
    fn leaks(&self) -> String {
        self.sh(&format!(
            "grep -rlF --exclude-dir=proc --exclude-dir=sys --exclude-dir=dev '{TOKEN}' / 2>/dev/null; true"
        ))
    }

    fn report(&self) -> String {
        let script = "tail -n 60 /home/author/.synthesis-host/service.log*; docker ps -a";
        let shown = Command::new("docker").args(["exec", NAME, "sh", "-c", script]).output();
        shown.map(|shown| String::from_utf8_lossy(&shown.stdout).into_owned()).unwrap_or_default()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("{}", self.report());
        }
        let _ = Command::new("docker").args(["rm", "--force", "--volumes", NAME]).output();
    }
}

struct Author {
    laptop: Laptop,
    environment: String,
    address: String,
}

impl Author {
    async fn ask(&self, cmd: &str, mut args: Value) -> Value {
        args["projectId"] = json!(self.address);
        self.laptop.ask("main", cmd, args).await
    }

    /// Start a run whose first turn waits for the author of this test.
    async fn start_run(&self, name: &str) -> (String, String) {
        let stream = self.ask("create_work_stream", json!({ "name": name })).await;
        let made = self.ask("create_draft", json!({ "name": name })).await;
        let draft = made["draft"]["id"].as_str().unwrap_or_else(|| panic!("{made}")).to_string();
        let file = made["draft"]["promptPath"].as_str().unwrap_or("prompt.md").to_string();
        let write = json!({ "id": draft, "path": file, "body": "Write the panel." });
        self.ask("save_draft_file_contents", write).await;
        let start = json!({
            "draftId": draft,
            "streamId": stream["id"],
            "standingWork": "keep",
            "standingWorkMessage": null,
            "openspecChange": null,
        });
        let run = self.ask("start_graduation", start).await;
        let folder = stream["worktreePath"].as_str().unwrap_or_else(|| panic!("{stream}"));
        (run["id"].as_str().unwrap().to_string(), folder.to_string())
    }

    async fn run(&self, id: &str) -> Value {
        self.ask("get_graduation_run", json!({ "runId": id })).await
    }

    async fn until_completed(&self, id: &str) -> Value {
        let ends = Instant::now() + LIMIT;
        loop {
            let run = self.run(id).await;
            if run["state"] == json!("completed") {
                return run;
            }
            assert!(Instant::now() < ends, "the run did not complete: {run:#}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    async fn reconnect(&self) {
        let named = json!({ "environment": self.environment });
        self.laptop.ask("main", "retry_environment", named).await;
        self.laptop.until_state("connected", json!("ssh")).await;
    }
}

fn key(at: &Path) -> (PathBuf, String) {
    let file = at.join("key");
    done(Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f"]).arg(&file));
    let public = std::fs::read_to_string(at.join("key.pub")).unwrap();
    (file, public.trim().to_string())
}

/// Whether a run committed the work of its second pass, and came to its end.
fn ended(run: &str, worktree: &str) -> String {
    format!(
        "grep 'pull request end recorded' /home/author/.synthesis-host/service.log | grep -q {run} \
         && git -c safe.directory='*' -C {worktree} show HEAD:panel.txt | grep -q second"
    )
}

const TURN_RUNS: &str = "docker ps --format '{{.Image}}' | grep -q synthesis-real-agent";

// RNC-FR-INST, RNC-FR-SSHX, RNV-FR-DTCH, RNV-FR-STRT, RNV-FR-AWAY, RNV-FR-VLTF,
// RNB-FR-ONNX, RNV-FR-LCKD, RNV-FR-KEPT, RNV-FR-HLOG, RNV-FR-NODK, RNV-FR-SAME: the author starts a run,
// closes the laptop, and finds the finished run. Then the host starts again in the
// middle of a run. At last the network is slow (RNC-FR-ERJA, RNC-FR-HMQE,
// TSK-FR-UENV).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a Docker daemon that allows privileged containers; run `task uat:environment`"]
async fn a_run_goes_on_while_the_laptop_is_closed() {
    let folder = tempfile::tempdir().unwrap();
    let packages = Path::new(env!("CARGO_MANIFEST_DIR")).join("dist");
    std::env::set_var("SYNTHESIS_HOST_PACKAGES", packages);
    let (private, public) = key(folder.path());
    let host = Host::start(&public);
    let laptop = Laptop::new(&folder.path().join("laptop"), Box::new(SshMachines));

    // The first connection asks for the key of the host, and installs.
    let new = json!({
        "label": "Real host",
        "host": "127.0.0.1",
        "port": host.port,
        "user": "author",
        "auth": "key_file",
        "keyPath": private,
        "jumpHostId": null,
    });
    let first = laptop.ask("main", "connect_environment", json!({ "input": { "newHost": new } }));
    let first = first.await;
    let fingerprint = first["failure"]["fingerprint"].as_str().unwrap_or_else(|| panic!("{first}"));
    let input = json!({ "input": { "sshHost": first["sshHost"], "confirmedKey": fingerprint } });
    let started = Instant::now();
    let connected = laptop.ask("main", "connect_environment", input).await;
    assert_eq!(connected["failure"], Value::Null, "{connected}");
    eprintln!("installed and connected in {:?}", started.elapsed());
    let environment = connected["environment"]["id"].as_str().unwrap().to_string();
    let address = format!("remote://{environment}{PROJECT}");
    laptop.ask("main", "open_project_at_path", json!({ "path": address })).await;
    let author = Author { laptop, environment: environment.clone(), address };

    // The settings of the host, as the author enters them in its window.
    // The service found Docker by itself.
    let docker_works = author.ask("load_docker_backend", json!({})).await;
    assert_eq!(docker_works["state"], json!("verified"), "{docker_works}");
    let agent = json!({ "path": "/home/author/.local/bin/claude", "oauthToken": TOKEN });
    let verify = json!({ "vendor": "claude_code", "config": agent });
    author.ask("verify_agentic_integration", verify).await;
    author.ask("set_active_agentic_integration", json!({ "vendor": "claude_code" })).await;
    let image = json!({ "imageName": AGENT_IMAGE, "tag": "latest" });
    let entry = json!({ "vendor": "claude_code", "entry": image });
    author.ask("save_project_vendor_image", entry).await;

    let checked = host.author("~/.synthesis-host/bin/current/synthesis-host check");
    assert_eq!(checked.trim(), r#"{"onnxRuntime":"ok","sandboxRuntime":"ok"}"#);

    // The laptop closes in the first turn, and the run goes on to its end.
    let (run, worktree) = author.start_run("panel").await;
    host.until(TURN_RUNS);
    let configured = host.sh("docker inspect $(docker ps -q)");
    assert!(!configured.contains(TOKEN), "a container shows the token");
    host.cut();
    author.laptop.until_state("reconnecting", Value::Null).await;
    host.author(&format!("touch {worktree}/go"));
    host.until(&ended(&run, &worktree));
    host.mend();
    author.reconnect().await;
    let finished = author.until_completed(&run).await;
    assert_eq!(finished["workTurns"], json!(2), "{finished:#}");
    let page = json!({
        "runId": run, "phaseId": "working", "pass": { "kind": "phase" }, "stream": "activity",
        "cursor": null, "limit": null, "query": null,
    });
    let log = author.ask("read_graduation_logs", page).await.to_string();
    for line in ["The work starts.", "The work ends."] {
        assert!(log.contains(line), "{line} is not in the log: {log}");
    }
    let named = json!({ "environment": environment, "project": PROJECT });
    let away = author.laptop.ask("main", "list_ended_while_away", named.clone()).await;
    assert_eq!(
        (&away[0]["runId"], &away[0]["state"]),
        (&json!(run), &json!("completed")),
        "{away}"
    );
    let again = author.laptop.ask("main", "list_ended_while_away", named).await;
    assert_eq!(again, json!([]), "a run is told one time");

    // The host starts again in the first turn of a run. It has no key of the
    // secrets, so the run waits for the laptop, and then continues.
    let (run, worktree) = author.start_run("restart").await;
    host.until(TURN_RUNS);
    host.restart();
    assert_eq!(host.leaks(), "", "a file of the host holds the token");
    author.reconnect().await;
    host.until(TURN_RUNS);
    host.author(&format!("touch {worktree}/go"));
    author.until_completed(&run).await;

    // With the key on the host, the run continues with no laptop. The secrets are
    // still not readable text.
    let kept = json!({ "environment": environment, "mode": "kept" });
    let status = author.laptop.ask("main", "set_environment_secret_mode", kept).await;
    let start = (&status["secretMode"], &status["autostart"]);
    assert_eq!(start, (&json!("kept"), &json!("needs_linger")), "{status}");
    // This host lets only its administrator do it.
    host.sh("loginctl enable-linger author");
    let named = json!({ "environment": environment });
    let status = author.laptop.ask("main", "environment_status", named).await;
    assert_eq!(status["autostart"], json!("on"), "{status}");
    assert_eq!(host.leaks(), "", "a file of the host holds the token");
    let modes = "cd /home/author && stat -c %a .synthesis-host .synthesis-host/secrets*";
    assert_eq!(host.sh(modes), "700\n600\n600\n");
    let (run, worktree) = author.start_run("alone").await;
    host.until(TURN_RUNS);
    host.sh("systemctl disable ssh");
    host.restart();
    host.until(TURN_RUNS);
    host.author(&format!("touch {worktree}/go"));
    host.until(&ended(&run, &worktree));
    host.mend();
    author.reconnect().await;
    author.until_completed(&run).await;

    // The network gets slow and breaks in the middle of a save and of a read. Each
    // one comes to its end, and the window goes on.
    host.slow_down();
    author.laptop.forget_events();
    // Text that does not get smaller by much.
    let mut state = 7u64;
    let mut word = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        state >> 8
    };
    let text: String = (0..60_000).map(|_| format!("{:x}{:x}\n", word(), word())).collect();
    let made = author.ask("create_draft", json!({ "name": "large" })).await;
    let draft = &made["draft"];
    let file =
        json!({ "id": draft["id"], "path": draft["promptPath"].as_str().unwrap_or("prompt.md") });
    let mut save = file.clone();
    save["body"] = json!(text);
    let mut answers = Vec::new();
    for (cmd, args) in [("save_draft_file_contents", save), ("load_draft_file_contents", file)] {
        let started = Instant::now();
        let asked = author.ask(cmd, args);
        tokio::pin!(asked);
        tokio::select! {
            _ = &mut asked => panic!("{cmd} ended before the break"),
            () = tokio::time::sleep(Duration::from_secs(4)) => {}
        }
        host.cut();
        host.mend();
        answers.push(asked.await);
        eprintln!("{cmd} with a break took {:?}", started.elapsed());
    }
    let read = &answers[1];
    assert!(read["body"].as_str() == Some(&text), "the text is whole");
    author.laptop.until_event("project-continued", |_| true).await;

    let locked = json!({ "environment": environment, "mode": "locked" });
    author.laptop.ask("main", "set_environment_secret_mode", locked).await;
    assert!(!host.holds("test -e /home/author/.synthesis-host/secrets.key"));
}
