//! The provider registry, the user-data, and the watchdog of a VM.

use std::sync::Arc;

#[cfg(target_os = "linux")]
use super::fake_programs;
use super::MemorySecrets;
#[cfg(target_os = "linux")]
use crate::compute::cloud_init;
use crate::compute::commands::remove_provider;
use crate::compute::ledger::{
    EndReason, EndRequest, Ledger, MachineRecord, SessionRecord, LEDGER_FILE,
};
use crate::compute::manager::{ComputeManager, SshConnector};
use crate::compute::provider::PriceQuote;
use crate::compute::registry::{
    DestroyWhen, ProviderInput, ProviderKind, ProviderRecord, Registry, SshAuth,
};
use crate::compute::{keys, ERR_PROVIDER_INVALID};
use crate::global_settings::GlobalSettingsStore;

fn hetzner_input() -> ProviderInput {
    ProviderInput {
        label: "Cloud".to_string(),
        kind: ProviderKind::Hetzner,
        secret: Some("hz-secret-token-123456".to_string()),
        ..Default::default()
    }
}

// CPV-FR-REGI, CPV-FR-VALT, CPV-FR-DFLT, CPV-FR-SPND, CPV-FR-DELP: the record
// holds the defaults and a hint, the vault holds the secret, a change of the
// limits asks for a new confirmation, and a provider with a VM stays.
#[test]
fn a_record_holds_no_secret_and_keeps_its_confirmation_for_the_same_limits() {
    let secrets = Arc::new(MemorySecrets::default());
    let registry = Registry::new(secrets.clone());
    let settings = GlobalSettingsStore::in_memory();

    let saved = registry.save(&settings, hetzner_input()).unwrap();
    assert_eq!(
        (saved.server_type.as_str(), saved.image.as_str(), saved.idle_timeout_minutes),
        ("cx33", "docker-ce", 30)
    );
    assert_eq!((saved.max_lifetime_minutes, saved.max_machines), (480, 2));
    let stored = serde_json::to_string(&registry.list(&settings).unwrap()).unwrap();
    assert!(!stored.contains("hz-secret-token"), "{stored}");
    assert_eq!(secrets.0.lock().unwrap()[&saved.id], "hz-secret-token-123456");

    let price = PriceQuote { hourly: 0.012, currency: "EUR".to_string() };
    registry
        .update(&settings, &saved.id, |r| {
            r.confirmed_price = Some(price);
            r.architecture = Some("amd64".to_string());
        })
        .unwrap();
    let edit = |idle: u32| ProviderInput {
        id: Some(saved.id.clone()),
        secret: None,
        idle_timeout_minutes: idle,
        ..hetzner_input()
    };
    let when = ProviderInput { destroy_when: DestroyWhen::WorkDone, ..edit(30) };
    let same = registry.save(&settings, when).unwrap();
    assert!(same.confirmed_price.is_some() && same.architecture.is_some());
    assert_eq!(same.destroy_when, DestroyWhen::WorkDone);
    // REX-FR-SKRK: the architecture is that of the server type.
    let other_type = ProviderInput { server_type: "cax21".to_string(), ..edit(30) };
    assert!(registry.save(&settings, other_type).unwrap().architecture.is_none());
    assert_eq!(registry.save(&settings, edit(30)).unwrap().destroy_when, DestroyWhen::Merged);
    // CPV-FR-PUVF: a record of an earlier version has no end choice.
    let earlier: ProviderRecord = serde_json::from_str(r#"{"id":"cp"}"#).unwrap();
    assert_eq!(earlier.destroy_when, DestroyWhen::Merged);
    // MSZ-FR-XJMK: the disk of an AWS record of an earlier version stays.
    let earlier = r#"{"id":"cp","kind":"aws","aws":{"diskGb":200}}"#;
    let earlier: ProviderRecord = serde_json::from_str(earlier).unwrap();
    let store = GlobalSettingsStore::in_memory();
    store.save_compute_providers(vec![earlier]).unwrap();
    let read = store.load_compute_providers().unwrap().remove(0);
    assert_eq!((read.disk.unwrap().gb, read.aws.unwrap().disk_gb), (200, 0));
    let price = PriceQuote { hourly: 0.012, currency: "EUR".to_string() };
    registry.update(&settings, &saved.id, |r| r.confirmed_price = Some(price)).unwrap();
    assert!(registry.save(&settings, edit(60)).unwrap().confirmed_price.is_none());
    assert_eq!(secrets.0.lock().unwrap()[&saved.id], "hz-secret-token-123456");

    let too_long = ProviderInput { max_lifetime_minutes: 1441, ..hetzner_input() };
    assert_eq!(registry.save(&settings, too_long).unwrap_err().code, ERR_PROVIDER_INVALID);

    let manager = ComputeManager::new(
        Arc::new(Ledger::in_memory()),
        Registry::new(secrets.clone()),
        secrets.clone(),
        Arc::new(SshConnector),
    );
    remove_provider(&manager, &settings, &saved.id).unwrap();
    assert!(secrets.0.lock().unwrap().is_empty());
}

// CPV-FR-XSIM, CPV-FR-JXME, CPV-FR-MVJK: a host has one thing to go through, and
// Tailscale SSH leaves no key and no passphrase in the vault.
#[test]
fn an_ssh_host_goes_through_a_jump_host_or_a_proxy_command() {
    let secrets = Arc::new(MemorySecrets::default());
    let registry = Registry::new(secrets.clone());
    let settings = GlobalSettingsStore::in_memory();
    let input = |jump: Option<&str>, proxy: Option<&str>| ProviderInput {
        label: "Box".to_string(),
        host: "box".to_string(),
        user: "me".to_string(),
        auth: SshAuth::Tailscale,
        jump_host_id: jump.map(str::to_string),
        proxy_command: proxy.map(str::to_string),
        ..Default::default()
    };
    for (jump, proxy, stored) in [
        (None, Some("  nc %h %p "), Some(Some("nc %h %p"))),
        (None, Some("  "), Some(None)),
        (Some("h1"), None, Some(None)),
        (Some("h1"), Some("nc %h %p"), None),
        (None, Some("nc %h\nrm x"), None),
    ] {
        let saved = registry.save(&settings, input(jump, proxy));
        match stored {
            Some(stored) => {
                assert_eq!(saved.unwrap().proxy_command.as_deref(), stored, "{proxy:?}")
            }
            None => assert_eq!(saved.unwrap_err().code, ERR_PROVIDER_INVALID, "{proxy:?}"),
        }
    }

    let key = keys::generate("client").unwrap();
    let with_key = ProviderInput {
        auth: SshAuth::StoredKey,
        secret: Some(key.private.expose().to_string()),
        passphrase: Some("words".to_string()),
        ..input(None, None)
    };
    let saved = registry.save(&settings, with_key).unwrap();
    assert!(!secrets.0.lock().unwrap().is_empty());
    let id = Some(saved.id);
    let saved = registry.save(&settings, ProviderInput { id, ..input(None, None) }).unwrap();
    assert_eq!(saved.masked_hint, "Tailscale SSH");
    assert!(secrets.0.lock().unwrap().is_empty());

    // CPV-FR-WQZD, CPV-FR-UJNO: the keys stay where they are, a passphrase for them
    // is stored, and no user is the one of this computer.
    let automatic = ProviderInput {
        id: Some(saved.id.clone()),
        auth: SshAuth::Automatic,
        user: String::new(),
        secret: Some("no key goes along".to_string()),
        passphrase: Some("words".to_string()),
        ..input(None, None)
    };
    let saved = registry.save(&settings, automatic).unwrap();
    assert!(!saved.user.is_empty());
    assert_eq!(registry.passphrase(&saved.id).unwrap().unwrap().expose(), "words");
    assert!(registry.secret(&saved.id).is_err());
}

// CPV-FR-SSHA, CPV-FR-VALT: an SSH provider needs a key that reads, and its
// hint is not the key.
#[test]
fn an_ssh_key_is_checked_at_the_save() {
    let registry = Registry::new(Arc::new(MemorySecrets::default()));
    let settings = GlobalSettingsStore::in_memory();
    let input = |secret: &str| ProviderInput {
        label: "Box".to_string(),
        kind: ProviderKind::Ssh,
        host: "build.example.test".to_string(),
        user: "agent".to_string(),
        secret: Some(secret.to_string()),
        ..Default::default()
    };
    assert!(registry.save(&settings, input("not a key")).is_err());
    let pair = keys::generate("test").unwrap();
    let saved = registry.save(&settings, input(pair.private.expose())).unwrap();
    assert_eq!(saved.port, 22);
    assert!(!pair.private.expose().contains(&saved.masked_hint));
    assert!(registry.secret(&saved.id).unwrap().expose().ends_with('\n'));
}

// CPV-FR-RECD, REX-FR-REAT, CPV-FR-FRJR, CPV-FR-LABL: the ledger is on disk, so
// a new process reads it, with each end that the vendor did not confirm. A damaged ledger keeps the id of the installation, so its VMs are
// still its own.
#[test]
fn the_ledger_outlives_the_process() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(dir.path()).unwrap();
    ledger
        .change(|data| {
            let end = EndRequest { reason: EndReason::RunEnded, tries: 2, failure: None };
            data.machines.push(MachineRecord {
                id: "synth-1".to_string(),
                end: Some(end),
                ..Default::default()
            })
        })
        .unwrap();
    let owner = ledger.owner.clone();
    let before = ledger.machine("synth-1");
    drop(ledger);
    assert_eq!(Ledger::open(dir.path()).unwrap().machine("synth-1"), before);
    std::fs::write(dir.path().join(LEDGER_FILE), "{").unwrap();
    let damaged = Ledger::open(dir.path()).unwrap();
    assert!(damaged.durable && damaged.read().machines.is_empty());
    let kept = dir.path().join("compute-machines.damaged.json");
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "{");
    assert_eq!(damaged.owner, owner);
    // A ledger that exists and does not read is not replaced by an empty one.
    std::fs::remove_file(dir.path().join(LEDGER_FILE)).unwrap();
    std::fs::create_dir(dir.path().join(LEDGER_FILE)).unwrap();
    assert!(Ledger::open(dir.path()).is_err());
}

// REX-FR-RCON, REX-FR-KILL: a record does not come back after its VM or its
// run dropped it, a lost mark stays, and an end that waits is not replaced by
// the next session of its turn.
#[test]
fn a_session_record_does_not_come_back_or_replace_a_waiting_end() {
    let ledger = Ledger::in_memory();
    let session = |name: &str, kill_pending| SessionRecord {
        session: name.to_string(),
        kill_pending,
        ..Default::default()
    };
    let gone = SessionRecord { machine_id: "synth-gone".to_string(), ..Default::default() };
    ledger.put_session_of(gone, true).unwrap();
    ledger.update_session(&session("synth-0", false)).unwrap();
    assert!(ledger.read().sessions.is_empty());

    ledger.put_session(SessionRecord { lost: true, ..session("synth-1", true) }).unwrap();
    ledger.update_session(&session("synth-1", true)).unwrap();
    ledger.put_session(session("synth-2", false)).unwrap();

    let held = ledger.read().sessions;
    assert!(held.len() == 2 && held[0].lost, "{held:?}");
    assert_eq!(ledger.session("", "", "").unwrap().session, "synth-2");
}

// CPV-FR-BOOT, CPV-FR-NOSC, CPV-FR-WDOG, CPV-FR-WTWS: the user-data carries the injected
// host key and the watchdog. The watchdog powers off a VM with a silent
// application and no turn for the idle time, and a VM past its lifetime.
#[test]
#[cfg(target_os = "linux")]
fn the_watchdog_powers_off_an_abandoned_vm() {
    let host = keys::generate("synthesis-bootstrap").unwrap();
    let user_data = cloud_init::user_data(&host, 30, 480);
    assert!(user_data.starts_with("#cloud-config\n"));
    assert!(user_data.contains("ssh_pwauth: false"));
    assert!(user_data.contains("ed25519_private: |\n    -----BEGIN OPENSSH PRIVATE KEY-----"));

    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().display().to_string();
    let script = cloud_init::watchdog(1, 60).replace("/var/lib/synthesis", &state);
    let bin = fake_programs(
        dir.path(),
        &[
            ("tmux", "#!/bin/sh\n[ -f \"$STATE/session\" ] && echo 'synth-1: 1 windows'\n"),
            ("poweroff", "#!/bin/sh\necho off >>\"$STATE/off\"\n"),
        ],
    );
    std::fs::write(dir.path().join("uptime"), "300.12 1.0\n").unwrap();
    let touch = |name: &str, age_secs: u64| {
        let path = dir.path().join(name);
        std::fs::write(&path, "").unwrap();
        let when = std::time::SystemTime::now() - std::time::Duration::from_secs(age_secs);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(when).unwrap();
    };
    let powers_off = || {
        let _ = std::fs::remove_file(dir.path().join("off"));
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let status = std::process::Command::new("sh")
            .args(["-c", &script])
            .env("PATH", path)
            .env("STATE", &state)
            .env("POWEROFF", "poweroff")
            .env("UPTIME_FILE", dir.path().join("uptime"))
            .status()
            .unwrap();
        assert!(status.success());
        dir.path().join("off").exists()
    };

    touch("born", 600);
    touch("heartbeat", 0);
    assert!(!powers_off(), "the application is there");
    touch("heartbeat", 600);
    touch("session", 0);
    assert!(!powers_off(), "a turn runs");
    std::fs::remove_file(dir.path().join("session")).unwrap();
    assert!(!powers_off(), "the turn ran within the idle time");
    touch("active", 600);
    assert!(powers_off(), "nobody is there");
    std::fs::write(dir.path().join("uptime"), "299.98 1.0\n").unwrap();
    assert!(!powers_off(), "the VM just started");
    std::fs::write(dir.path().join("uptime"), "300.12 1.0\n").unwrap();
    touch("heartbeat", 0);
    touch("born", 3_700);
    assert!(powers_off(), "the lifetime ended");
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    std::fs::write(dir.path().join("ends"), format!("{}\n", now + 600)).unwrap();
    assert!(!powers_off(), "the rescue time runs");
    std::fs::write(dir.path().join("ends"), format!("{}\n", now - 1)).unwrap();
    assert!(powers_off(), "the rescue time ended");
}

// REX-FR-INST, REX-FR-BULD, CPV-FR-JHUQ: which packages the procedure installs,
// that it waits for the first boot and tries again, and what it says of an image that it cannot use.
#[test]
#[cfg(target_os = "linux")]
fn the_install_procedure_completes_a_vm() {
    /// It fails as often as the file `failures` says, then it records.
    const APT_GET: &str = "#!/bin/sh\nn=$(cat \"$STATE/failures\")\nif [ \"$n\" -gt 0 ]; then echo $((n - 1)) >\"$STATE/failures\"; exit 1; fi\necho \"$@\" >>\"$STATE/apt\"\n";
    const OK: &str = "#!/bin/sh\nexit 0\n";
    /// The first boot ends when the procedure waits for it.
    const CLOUD_INIT: &str = "#!/bin/sh\n[ \"$*\" = 'status --wait' ] && : >\"$STATE/booted\"\n";
    const NO: &str = "#!/bin/sh\nexit 1\n";
    const NO_BUILDX: &str = "#!/bin/sh\n[ \"$1\" != buildx ]\n";
    let all = ["tmux", "git", "tar", "pkill", "timeout", "base64", "sha256sum"];
    // `ca` in `lacks` is the file with the CA certificates.
    for (name, lacks, docker, apt, failures, expected) in [
        ("complete", "", Some(OK), true, 0, Ok("")),
        ("no certificates", "pkill ca", Some(OK), true, 0, Ok("procps ca-certificates")),
        ("no buildx package", "tmux buildx", None, true, 0, Ok("tmux docker.io")),
        ("no buildx", "", Some(NO_BUILDX), true, 0, Ok("docker-buildx-plugin")),
        ("no docker", "tmux", None, true, 2, Ok("tmux docker.io docker-buildx")),
        ("apt always fails", "pkill", Some(OK), true, 9, Err("")),
        ("no apt", "git", Some(OK), false, 0, Err("Choose an Ubuntu or Debian image")),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut programs: Vec<(&str, &str)> =
            all.iter().filter(|tool| !lacks.contains(**tool)).map(|tool| (*tool, OK)).collect();
        let packages = if lacks.contains("buildx") { NO } else { OK };
        programs.extend([("apt-cache", packages), ("sleep", OK), ("cloud-init", CLOUD_INIT)]);
        programs.extend(docker.map(|body| ("docker", body)));
        programs.extend(apt.then_some(("apt-get", APT_GET)));
        let bin = fake_programs(dir.path(), &programs);
        // The procedure reads no other program of this computer.
        std::os::unix::fs::symlink("/bin/cat", bin.join("cat")).unwrap();
        std::os::unix::fs::symlink("/bin/true", bin.join("systemctl")).unwrap();
        std::fs::write(dir.path().join("failures"), failures.to_string()).unwrap();
        if !lacks.contains("ca") {
            std::fs::write(dir.path().join("ca"), "certificates").unwrap();
        }

        let ran = std::process::Command::new("/bin/sh")
            .args(["-c", crate::compute::setup::INSTALL_TOOLS])
            .env("PATH", &bin)
            .env("STATE", dir.path())
            .env("CA_FILE", dir.path().join("ca"))
            .output()
            .unwrap();

        let said = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert!(dir.path().join("booted").exists(), "{name}");
        assert_eq!(ran.status.success(), expected.is_ok(), "{name}: {said}");
        let apt = std::fs::read_to_string(dir.path().join("apt")).unwrap_or_default();
        match expected {
            Ok("") => assert_eq!(apt, "", "{name}"),
            Ok(packages) => {
                assert!(apt.trim_end().ends_with(&format!("-q {packages}")), "{name}: {apt}")
            }
            Err(cause) => assert!(said.contains(cause), "{name}: {said}"),
        }
    }
}

// CPV-FR-JHUQ: what makes a new VM incomplete.
#[test]
#[cfg(target_os = "linux")]
fn the_check_of_a_new_vm_names_what_is_wrong() {
    const OK: &str = "#!/bin/sh\nexit 0\n";
    const NO: &str = "#!/bin/sh\nexit 1\n";
    const DISK: &str = "#!/bin/sh\necho 'Filesystem 1024-blocks Used Available Capacity Mounted'\necho \"/dev/sda1 1 1 $FREE 1% /\"\n";
    let ten_gb = "10485760";
    for (name, program, body, free, born, cause) in [
        ("complete", "git", Some(OK), ten_gb, true, None),
        ("full disk", "git", Some(OK), "10485759", true, Some("less than 10 GB")),
        ("no watchdog", "systemctl", Some(NO), ten_gb, true, Some("watchdog")),
        ("no first boot", "git", Some(OK), ten_gb, false, Some("start-up configuration")),
        ("no tool", "git", None, ten_gb, true, Some("lacks git")),
        ("no Docker", "docker", Some(NO), ten_gb, true, Some("Docker does not run")),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let tools = ["tmux", "git", "docker", "tar", "timeout", "pkill", "base64", "sha256sum"];
        let mut programs: Vec<(&str, &str)> = tools
            .into_iter()
            .chain(["systemctl", "sleep"])
            .filter(|tool| *tool != program)
            .map(|tool| (tool, OK))
            .collect();
        programs.push(("df", DISK));
        programs.extend(body.map(|body| (program, body)));
        let bin = fake_programs(dir.path(), &programs);
        for real in ["tail", "tr", "cut"] {
            std::os::unix::fs::symlink(format!("/usr/bin/{real}"), bin.join(real)).unwrap();
        }
        if born {
            std::fs::write(dir.path().join("born"), "").unwrap();
        }
        let state = dir.path().display().to_string();
        let ran = std::process::Command::new("/bin/sh")
            .args(["-c", &crate::compute::setup::VERIFY.replace("/var/lib/synthesis", &state)])
            .env("PATH", &bin)
            .env("FREE", free)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert_eq!(ran.status.success(), cause.is_none(), "{name}: {said}");
        assert!(said.contains(cause.unwrap_or_default()), "{name}: {said}");
    }
}
