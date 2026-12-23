//! The provider registry, the user-data, and the watchdog of a VM.

use std::sync::Arc;

#[cfg(target_os = "linux")]
use super::fake_programs;
use super::MemorySecrets;
#[cfg(target_os = "linux")]
use crate::compute::cloud_init;
use crate::compute::commands::remove_provider;
use crate::compute::ledger::{Ledger, MachineRecord, SessionRecord, LEDGER_FILE};
use crate::compute::manager::{ComputeManager, SshConnector};
use crate::compute::provider::PriceQuote;
use crate::compute::registry::{ProviderInput, ProviderKind, Registry};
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
    registry.update(&settings, &saved.id, |r| r.confirmed_price = Some(price)).unwrap();
    let edit = |idle: u32| ProviderInput {
        id: Some(saved.id.clone()),
        secret: None,
        idle_timeout_minutes: idle,
        ..hetzner_input()
    };
    assert!(registry.save(&settings, edit(30)).unwrap().confirmed_price.is_some());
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

// CPV-FR-RECD, REX-FR-REAT: the ledger is on disk, so a new process reads it.
#[test]
fn the_ledger_outlives_the_process() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::open(dir.path()).unwrap();
    ledger
        .change(|data| {
            data.machines.push(MachineRecord { id: "synth-1".to_string(), ..Default::default() })
        })
        .unwrap();
    drop(ledger);
    assert!(dir.path().join(LEDGER_FILE).is_file());
    assert!(Ledger::open(dir.path()).unwrap().machine("synth-1").is_some());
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

// CPV-FR-BOOT, CPV-FR-NOSC, CPV-FR-WDOG: the user-data carries the injected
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
    touch("heartbeat", 0);
    touch("born", 3_700);
    assert!(powers_off(), "the lifetime ended");
}
