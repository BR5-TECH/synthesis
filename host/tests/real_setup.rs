//! The first use of a new server (`task uat:environment`, TSK-FR-UENV): the author
//! chooses a host of the SSH configuration, answers one question, and installs
//! what the host lacks with one act.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use synthesis_lib::environment::laptop::reach::SshMachines;
use synthesis_lib::environment::laptop::rehearsal::invoke;

mod support;
use support::Laptop;

const NAME: &str = "synthesis-real-setup";
const IMAGE: &str = "synthesis-real-setup";
/// Only a failure waits for it.
const LIMIT: Duration = Duration::from_secs(60);

fn done(command: &mut Command) -> String {
    let output = command.output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{command:?}: {said}");
    String::from_utf8(output.stdout).unwrap()
}

fn docker(args: &[&str]) -> String {
    done(Command::new("docker").args(args))
}

struct Host;

impl Host {
    /// A server that accepts `key`, and its port on this computer.
    fn start(key: &str) -> (Self, u16) {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/real-host");
        let file = here.join("Bare.Dockerfile");
        let (file, folder) = (file.to_str().unwrap(), here.to_str().unwrap());
        // Another system, such as one with `sudo-rs`, is a choice of who runs the test.
        let base = std::env::var("SYNTHESIS_REAL_SETUP_BASE").unwrap_or("ubuntu:24.04".into());
        let base = format!("BASE={base}");
        docker(&["build", "--quiet", "--build-arg", &base, "--tag", IMAGE, "--file", file, folder]);
        let _ = Command::new("docker").args(["rm", "--force", "--volumes", NAME]).output();
        let run = "run --detach --privileged --hostname new-host --cgroupns host --tmpfs /run --tmpfs /tmp \
                   --volume /sys/fs/cgroup:/sys/fs/cgroup:rw --publish 127.0.0.1:0:22 --name";
        let run: Vec<&str> = run.split_whitespace().chain([NAME, IMAGE]).collect();
        docker(&run);
        let host = Self;
        let port = docker(&["port", NAME, "22/tcp"]);
        let port = port.trim().rsplit(':').next().unwrap().parse().unwrap();
        for user in ["author", "guest", "visitor"] {
            let file = format!("/home/{user}/.ssh/authorized_keys");
            host.sh(&format!("echo '{key}' >{file} && chown {user} {file}"));
        }
        let ends = Instant::now() + LIMIT;
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err()
            || !docker(&["exec", NAME, "sh", "-c", "pgrep sshd || true"]).contains(char::is_numeric)
        {
            assert!(Instant::now() < ends, "the SSH server does not run");
            std::thread::sleep(Duration::from_millis(200));
        }
        (host, port)
    }

    fn sh(&self, script: &str) -> String {
        docker(&["exec", NAME, "sh", "-c", script])
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = Command::new("docker").args(["rm", "--force", "--volumes", NAME]).output();
    }
}

// CPV-FR-WQZD, CPV-FR-HVXK, CPV-FR-GLRT, CPV-FR-NYBS, RNC-FR-ZQTB, RNC-FR-VOKH,
// CPV-FR-TSSH, REX-FR-QMXA, REX-FR-HWBP, REX-FR-YCNV, REX-FR-TWCI, RNV-FR-KTYA, RNV-FR-JTQK: from an SSH configuration to
// a host with Docker.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a Docker daemon that allows privileged containers; run `task uat:environment`"]
async fn a_new_server_becomes_a_host() {
    let folder = tempfile::tempdir().unwrap();
    let packages = Path::new(env!("CARGO_MANIFEST_DIR")).join("dist");
    std::env::set_var("SYNTHESIS_HOST_PACKAGES", packages);
    // The home of the author, with more keys than the host takes in one connection.
    let ssh = folder.path().join("home/.ssh");
    std::fs::create_dir_all(&ssh).unwrap();
    // The `docker` program finds its daemon through the real home.
    let real_home = std::env::var("HOME").unwrap_or_default();
    if std::env::var_os("DOCKER_CONFIG").is_none() {
        std::env::set_var("DOCKER_CONFIG", format!("{real_home}/.docker"));
    }
    std::env::set_var("HOME", ssh.parent().unwrap());
    std::env::remove_var("SSH_AUTH_SOCK");
    let make = |name: &str, kind: &str| {
        let file = ssh.join(name);
        done(Command::new("ssh-keygen").args(["-q", "-t", kind, "-N", "", "-f"]).arg(&file));
        std::fs::read_to_string(file.with_extension("pub")).unwrap()
    };
    make("work", "ed25519");
    make("id_ed25519", "ed25519");
    make("id_ecdsa", "ecdsa");
    let key = make("id_rsa", "rsa");
    let (host, port) = Host::start(key.trim());
    std::fs::write(
        ssh.join("config"),
        format!(
            "Host gate\n HostName 127.0.0.1\n Port {port}\n\
             Host box locked visitor\n HostName localhost\n ProxyJump gate\n\
             Host locked\n User guest\n\
             Host visitor\n User visitor\n\
             Host box gate\n User author\n\
             Host *\n IdentityFile ~/.ssh/work\n"
        ),
    )
    .unwrap();
    // The author used `gate` with `ssh`, whose file has hashed names.
    let known = ssh.join("known_hosts");
    let scan = ["-p", &port.to_string(), "-t", "ed25519", "-H", "127.0.0.1"].map(str::to_string);
    // The port of the container answers before its SSH server does.
    let ends = Instant::now() + LIMIT;
    let keys = loop {
        let found = Command::new("ssh-keyscan").args(&scan).output().unwrap().stdout;
        if !found.is_empty() {
            break found;
        }
        assert!(Instant::now() < ends, "the SSH server gives no key");
        std::thread::sleep(Duration::from_millis(200));
    };
    std::fs::write(&known, keys).unwrap();

    let laptop = Laptop::new(&folder.path().join("laptop"), Box::new(SshMachines));

    // The one question is of the host behind the jump host.
    let input = json!({ "input": { "configHost": "box" } });
    let first = laptop.ask("main", "connect_environment", input).await;
    let failure = &first["failure"];
    assert_eq!(failure["code"], json!("host_key_unconfirmed"), "{first}");
    assert_eq!(failure["keyHost"]["label"], json!("box"), "{first}");
    let input = json!({ "input": {
        "sshHost": first["sshHost"],
        "confirmedKey": failure["fingerprint"],
        "confirmedHost": failure["keyHost"]["id"],
    } });
    let connected = laptop.ask("main", "connect_environment", input).await;
    assert_eq!(connected["failure"], Value::Null, "{connected}");
    let environment = connected["environment"]["id"].clone();
    let status = || laptop.ask("main", "environment_status", json!({ "environment": environment }));
    assert_eq!(status().await["dockerWorks"], json!(false));

    // The `sudo` of another user asks for a password. A wrong one changes nothing.
    let install_as = |alias: &'static str, passwords: &'static [&'static str]| {
        let laptop = &laptop;
        async move {
            let saved = laptop.ask("main", "save_ssh_config_host", json!({ "alias": alias })).await;
            let id = saved["id"].clone();
            let mut tested = laptop.ask("main", "test_compute_provider", json!({ "id": id })).await;
            if tested["confirmed"] != json!(true) {
                let args = json!({ "id": id, "fingerprint": tested["fingerprint"] });
                laptop.ask("main", "confirm_compute_host_key", args).await;
                tested = laptop.ask("main", "test_compute_provider", json!({ "id": id })).await;
            }
            assert_eq!(tested["install"]["possible"], json!(false), "{tested}");
            assert_eq!(tested["install"]["needsPassword"], json!(true), "{tested}");
            let mut answers = Vec::new();
            for password in passwords {
                let args = json!({ "id": id, "password": password });
                answers.push(invoke(&laptop.app, "main", "install_host_tools", args).await);
            }
            answers
        }
    };
    let code = |answer: &Result<Value, Value>| answer.as_ref().err().map(|why| why.to_string());
    let refused = install_as("visitor", &["open sesame"]).await;
    let why = code(&refused[0]).expect("refused");
    assert!(why.contains("sudo_not_permitted"), "{why}");
    let tried = install_as("locked", &["wrong", "open sesame"]).await;
    let why = code(&tried[0]).expect("refused");
    assert!(why.contains("sudo_password_refused"), "{why}");
    let ready = tried[1].as_ref().expect("installed");
    assert_eq!((&ready["missing"], &ready["confirmed"]), (&json!([]), &json!(true)), "{ready}");
    assert!(host.sh("id -nG guest").contains("docker"));
    let kept = host.sh("grep -rl 'open sesame' /home /tmp /var/log /etc 2>/dev/null; true");
    assert_eq!(kept, "", "no file of the host holds the password");
    host.sh("apt-get remove -y docker.io tmux && apt-get autoremove -y");

    // The author has the rights, so one act is enough, and the service has Docker.
    let started = Instant::now();
    let install = json!({ "environment": environment, "what": "docker" });
    let installed = laptop.ask("main", "install_environment_tools", install).await;
    assert_eq!(installed["state"], json!("installed"), "{installed}");
    eprintln!("Docker was installed in {:?}: {installed}", started.elapsed());
    assert_eq!(status().await["dockerWorks"], json!(true), "{installed}");
    assert!(host.sh("id -nG author").contains("docker"));

    // The same host as an executor lacks one tool, and gets it with one act.
    host.sh("apt-get remove -y tmux");
    let provider = json!({ "id": first["sshHost"] });
    let tested = laptop.ask("main", "test_compute_provider", provider.clone()).await;
    assert_eq!(tested["install"]["possible"], json!(true), "{tested}");
    let ready = laptop.ask("main", "install_host_tools", provider).await;
    assert_eq!((&ready["missing"], &ready["confirmed"]), (&json!([]), &json!(true)), "{ready}");

    // RNV-FR-JTQK: an environment of a user whose `sudo` asks. Each act first says
    // that it needs the password, and a wrong one changes nothing.
    host.sh("apt-get remove -y docker.io && apt-get autoremove -y; gpasswd -d guest docker; true");
    let input = json!({ "input": { "configHost": "locked" } });
    let connected = laptop.ask("main", "connect_environment", input).await;
    assert_eq!(connected["failure"], Value::Null, "{connected}");
    let guest = connected["environment"]["id"].clone();
    assert_ne!(guest, environment, "each user has an environment");
    for what in ["docker", "linger"] {
        let install = |password: Option<&str>| {
            let args = json!({ "environment": guest, "what": what, "password": password });
            invoke(&laptop.app, "main", "install_environment_tools", args)
        };
        let asked = install(None).await.expect("an answer");
        assert_eq!(asked["state"], json!("needs_password"), "{what}: {asked}");
        assert!(asked["command"].as_str().is_some_and(|c| c.starts_with("sudo ")), "{asked}");
        let refused = install(Some("wrong")).await.expect_err("refused");
        assert!(refused.to_string().contains("did not accept"), "{what}: {refused}");
        let done = install(Some("open sesame")).await.expect("an answer");
        assert_eq!(done["state"], json!("installed"), "{what}: {done}");
    }
    let named = json!({ "environment": guest });
    let status = laptop.ask("main", "environment_status", named).await;
    assert_eq!(status["dockerWorks"], json!(true), "{status}");
    assert!(host.sh("ls /var/lib/systemd/linger").contains("guest"));
    let kept = host.sh("grep -rl 'open sesame' /home /tmp /var/log /etc 2>/dev/null; true");
    assert_eq!(kept, "", "no file of the host holds the password");

    // RNV-FR-HLOG: the services of the user run with no login.
    let linger = json!({ "environment": environment, "what": "linger" });
    let allowed = laptop.ask("main", "install_environment_tools", linger).await;
    assert_eq!(allowed["state"], json!("installed"), "{allowed}");
    assert!(host.sh("ls /var/lib/systemd/linger").contains("author"));
}
