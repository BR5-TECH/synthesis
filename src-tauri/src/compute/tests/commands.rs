//! The connection test and the removal of a provider.

use std::sync::Arc;

use super::{ssh_server, FakeProvider, FixedConnector, LocalMachine, MemorySecrets};
use crate::compute::commands::{remove_provider, save_provider, test_provider};
use crate::compute::config_hosts::save_config_host;
use crate::compute::ledger::{Ledger, MachineRecord, SessionRecord};
use crate::compute::manager::ComputeManager;
use crate::compute::provider::{ComputeProvider, VendorMachine};
use crate::compute::registry::{ProviderInput, ProviderKind, ProviderRecord, Registry, SshAuth};
use crate::compute::setup_commands::quote_input;
use crate::compute::size::{DiskSize, MachineSize};
use crate::compute::size_commands::quote_size;
use crate::compute::ssh_config;
use crate::compute::{host_keys, keys, ERR_HOST_KEY_MISMATCH, ERR_SPEND, ERR_SSH_AUTH};
use crate::compute::{ComputeError, ERR_PROVIDER_INVALID, ERR_PROVIDER_IN_USE, ERR_TOKEN_REJECTED};
use crate::github_tokens::SecretStore as _;
use crate::global_settings::GlobalSettingsStore;
use crate::tools::agent_exec::remote::retry_ends;

// CPV-FR-TSSH, CPV-FR-HKEY, CPV-FR-DELP: the test of a new host gives the
// fingerprint to confirm, the test of a confirmed host reports the system, and
// a provider with a held VM stays.
#[tokio::test]
async fn a_test_reports_the_host_and_a_provider_with_a_vm_stays() {
    let client = keys::generate("client").unwrap();
    let server = ssh_server::start(&client.public).await;
    let secrets = Arc::new(MemorySecrets::default());
    secrets.set("box", client.private.expose()).unwrap();
    let ledger = Arc::new(Ledger::in_memory());
    let manager = ComputeManager::new(
        ledger.clone(),
        Registry::new(secrets.clone()),
        secrets,
        FixedConnector::new(LocalMachine::new(Vec::new())),
    );
    let provider = ProviderRecord {
        id: "box".to_string(),
        kind: ProviderKind::Ssh,
        host: "127.0.0.1".to_string(),
        port: server.port,
        user: "agent".to_string(),
        ..Default::default()
    };

    let settings = GlobalSettingsStore::in_memory();
    settings.save_compute_providers(vec![provider.clone()]).unwrap();
    let test = || test_provider(&manager, &settings, &provider, "", &|_| {});
    let first = test().await.unwrap();
    assert_eq!(first.fingerprint.as_deref(), Some(server.fingerprint.as_str()));
    assert!(!first.confirmed && !first.key_differs && first.system.is_none());
    host_keys::confirm(&manager, &settings, "box", &server.fingerprint).unwrap();
    let second = test().await.unwrap();
    assert!(second.confirmed);
    assert!(!second.system.unwrap().is_empty());
    // CPV-FR-MISM: the author can confirm a changed key, and it is a warning.
    host_keys::confirm(&manager, &settings, "box", "SHA256:earlier").unwrap();
    let changed = test().await.unwrap();
    assert!(!changed.confirmed && changed.key_differs, "{changed:?}");

    ledger
        .change(|data| {
            data.machines.push(MachineRecord {
                id: "m1".to_string(),
                provider_id: "box".to_string(),
                ..Default::default()
            });
        })
        .unwrap();
    let refused = remove_provider(&manager, &settings, "box").unwrap_err();
    assert_eq!(refused.code, ERR_PROVIDER_IN_USE);

    // CPV-FR-DELP: edits on a host of the provider keep it too, and their
    // record waits for a provider that is not there.
    let session = SessionRecord {
        provider_id: "box".to_string(),
        session: "synth-1".to_string(),
        started: true,
        work: true,
        collect_pending: true,
        kill_pending: true,
        ..Default::default()
    };
    ledger
        .change(|data| {
            data.machines.clear();
            data.sessions.push(session.clone());
        })
        .unwrap();
    let refused = remove_provider(&manager, &settings, "box").unwrap_err();
    assert_eq!(refused.code, ERR_PROVIDER_IN_USE);
    retry_ends(&manager, &[], vec![session]).await;
    assert_eq!(ledger.read().sessions.len(), 1);
}

// CPV-FR-EDIT: a new token replaces the stored one only where it reaches each
// held VM. So a token that the vendor revoked can be replaced.
#[tokio::test]
async fn a_new_token_must_reach_the_held_vms() {
    let secrets = Arc::new(MemorySecrets::default());
    let vendor = Arc::new(FakeProvider::default());
    let mut registry = Registry::new(secrets.clone());
    // The vendor knows two projects, and rejects each other token.
    registry.adapters = Arc::new({
        let vendor = vendor.clone();
        move |registry, record| match registry.secret(&record.id)?.expose() {
            "same-project" => Ok(vendor.clone() as Arc<dyn ComputeProvider>),
            "other-project" => Ok(Arc::new(FakeProvider::default())),
            _ => Err(ComputeError::new(ERR_TOKEN_REJECTED, "Rejected.")),
        }
    });
    let manager = ComputeManager::new(
        Arc::new(Ledger::in_memory()),
        registry,
        secrets.clone(),
        FixedConnector::new(LocalMachine::new(Vec::new())),
    );
    let settings = GlobalSettingsStore::in_memory();
    let input = |id: Option<&String>, token: &str| ProviderInput {
        id: id.cloned(),
        label: "Cloud".to_string(),
        kind: ProviderKind::Hetzner,
        secret: Some(token.to_string()),
        ..Default::default()
    };
    let id = save_provider(&manager, &settings, input(None, "revoked"), None).await.unwrap().id;
    vendor.machines.lock().unwrap().push(VendorMachine {
        vendor_id: "v1".to_string(),
        name: "synth-1".to_string(),
        address: None,
        running: true,
        labels: Default::default(),
        created_at: None,
    });
    let machine = MachineRecord {
        id: "synth-1".to_string(),
        provider_id: id.clone(),
        vendor_id: Some("v1".to_string()),
        ..Default::default()
    };
    manager.ledger.change(|data| data.machines.push(machine)).unwrap();

    for (token, refusal) in [
        ("other-project", Some(ERR_PROVIDER_IN_USE)),
        ("unknown", Some(ERR_TOKEN_REJECTED)),
        ("same-project", None),
    ] {
        let saved = save_provider(&manager, &settings, input(Some(&id), token), None).await;
        assert_eq!(saved.err().map(|error| error.code), refusal, "{token}");
        let stored = secrets.get(&id).unwrap().unwrap();
        assert_eq!(stored, if refusal.is_some() { "revoked" } else { token }, "{token}");
    }
}

// MSZ-FR-JMUR, MSZ-FR-PPCK, MSZ-FR-EWCB: a quote is for the chosen size of a
// stored provider, and a size that breaks the rules asks the vendor nothing.
#[tokio::test]
async fn a_quote_is_for_the_chosen_size() {
    let secrets = Arc::new(MemorySecrets::default());
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut registry = Registry::new(secrets.clone());
    registry.adapters = Arc::new({
        let asked = asked.clone();
        move |_, record| {
            asked.lock().unwrap().push(record.size());
            Ok(Arc::new(FakeProvider::default()))
        }
    });
    let manager = ComputeManager::new(
        Arc::new(Ledger::in_memory()),
        registry,
        secrets,
        FixedConnector::new(LocalMachine::new(Vec::new())),
    );
    let provider = ProviderRecord { kind: ProviderKind::Aws, ..Default::default() }.settled();
    let facts = ProviderKind::Aws.facts().unwrap();
    let mut size = MachineSize { server_type: "c8g.8xlarge".to_string(), disk: None };

    let quoted = quote_size(&manager, provider.clone(), &size).await.unwrap();
    let quote = quoted.quote;
    assert_eq!((quote.price.hourly, quote.architecture.as_deref()), (0.012, Some("amd64")));
    let whole = MachineSize { disk: facts.disk, ..size.clone() };
    assert_eq!(quoted.terms, provider.clone().with_size(whole.clone()).spend_terms());
    assert_eq!(*asked.lock().unwrap(), [whole]);

    size.disk = Some(DiskSize { gb: 1, ..Default::default() });
    let refused = quote_size(&manager, provider, &size).await.unwrap_err();
    assert_eq!((refused.code, asked.lock().unwrap().len()), (ERR_PROVIDER_INVALID, 1));
}

// CPV-FR-GLRT, CPV-FR-DKZE, CPV-FR-NYBS, RNC-FR-ZQTB, CPV-FR-UJNO: a host of the
// SSH configuration is saved with its jump host, and only a key that the author
// does not know is a question, which names its host.
#[tokio::test]
async fn the_known_hosts_file_answers_the_question_of_a_key() {
    let client = keys::generate("client").unwrap();
    let (jump, server) =
        (ssh_server::start(&client.public).await, ssh_server::start(&client.public).await);
    let folder = tempfile::tempdir().unwrap();
    let key_file = folder.path().join("key");
    std::fs::write(&key_file, client.private.expose()).unwrap();
    let secrets = Arc::new(MemorySecrets::default());
    let manager = ComputeManager::new(
        Arc::new(Ledger::in_memory()),
        Registry::new(secrets.clone()),
        secrets,
        FixedConnector::new(LocalMachine::new(Vec::new())),
    );
    let settings = GlobalSettingsStore::in_memory();
    let hosts = ssh_config::hosts(&format!(
        "Host gate\n Port {}\nHost box\n Port {}\n ProxyJump gate\nHost *\n HostName 127.0.0.1\n IdentityFile {}\n",
        jump.port,
        server.port,
        key_file.display()
    ));
    let saved = save_config_host(&manager, &settings, &hosts, "box").await.unwrap();
    let again = save_config_host(&manager, &settings, &hosts, "box").await.unwrap();
    assert_eq!((&saved.id, saved.user.is_empty()), (&again.id, false));
    let all = manager.registry.list(&settings).unwrap();
    assert_eq!(all.iter().map(|host| host.label.as_str()).collect::<Vec<_>>(), ["gate", "box"]);
    assert_eq!(saved.jump_host_id.as_ref(), Some(&all[0].id));

    let entry = |server: &ssh_server::TestServer, mark: &str, public: &str| {
        let key = public.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
        format!("{mark}[127.0.0.1]:{} {key}\n", server.port)
    };
    let look = |known: String| {
        let (manager, settings, id) = (&manager, &settings, saved.id.clone());
        async move { host_keys::look(manager, settings, &id, &known, &|_| {}).await.err() }
    };
    let gate = entry(&jump, "", &jump.public);
    let asked = |refused: Option<host_keys::Refused>| {
        let question = refused.expect("refused").question.expect("a question");
        (question.host.label, question.differs)
    };
    assert_eq!(asked(look(String::new()).await), ("gate".to_string(), false));
    let other = keys::generate("other").unwrap().public;
    assert_eq!(asked(look(entry(&jump, "", &other)).await), ("gate".to_string(), true));
    assert_eq!(asked(look(gate.clone()).await), ("box".to_string(), false));
    let revoked = look(entry(&server, "@revoked ", &server.public)).await.expect("refused");
    assert_eq!((revoked.error.code, revoked.question), (ERR_HOST_KEY_MISMATCH, None));
    assert!(server.logins.lock().unwrap().is_empty(), "no sign-in before the key is known");
    assert!(look(entry(&server, "", &server.public)).await.is_none(), "connected");
    let revoked = look(entry(&server, "@revoked ", &server.public)).await.expect("refused");
    assert_eq!(revoked.error.code, ERR_HOST_KEY_MISMATCH, "also a key that was confirmed");

    // RNC-FR-VOKH: a refused sign-in names the host that refused.
    let as_user = |id: &str, key_path: &str| {
        let change = |host: &mut ProviderRecord| host.key_path = key_path.to_string();
        manager.registry.update(&settings, id, change).unwrap();
    };
    let own = key_file.to_string_lossy().into_owned();
    let stranger = folder.path().join("stranger");
    std::fs::write(&stranger, keys::generate("x").unwrap().private.expose()).unwrap();
    for (host, label) in [(&all[0].id, "gate"), (&saved.id, "box")] {
        let auth = |auth| {
            manager.registry.update(&settings, host, |host| host.auth = auth).unwrap();
        };
        auth(SshAuth::KeyFile);
        as_user(host, &stranger.to_string_lossy());
        let refused = look(String::new()).await.expect("refused");
        assert_eq!(refused.error.code, ERR_SSH_AUTH, "{label}");
        assert_eq!(refused.sign_in_host.expect("a host").label, label);
        // The connection test says it where the author must look elsewhere.
        let provider = manager.registry.get(&settings, &saved.id).unwrap();
        let tested = test_provider(&manager, &settings, &provider, "", &|_| {}).await;
        let jump = tested.ok().and_then(|tested| tested.jump_refused);
        assert_eq!(jump.map(|refused| refused.host.label), (label == "gate").then(|| label.into()));
        as_user(host, &own);
    }

    // The key of the jump host changed after that, also where the key of the host
    // is not confirmed yet.
    host_keys::confirm(&manager, &settings, &all[0].id, "SHA256:earlier").unwrap();
    assert_eq!(asked(look(gate.clone()).await), ("gate".to_string(), true));
    manager.registry.update(&settings, &saved.id, |host| host.host_fingerprint = None).unwrap();
    assert_eq!(asked(look(gate).await), ("gate".to_string(), true));
}

// CPV-FR-BWTE, CPV-FR-SPND: the price of settings that are not saved confirms the
// spend of those settings, and of no other ones.
#[tokio::test]
async fn a_quote_confirms_the_spend_of_its_settings() {
    let secrets = Arc::new(MemorySecrets::default());
    let mut registry = Registry::new(secrets.clone());
    registry.adapters = Arc::new(|registry: &Registry, record: &ProviderRecord| {
        assert_eq!(registry.secret(&record.id)?.expose(), "token");
        Ok(Arc::new(FakeProvider::default()) as Arc<dyn ComputeProvider>)
    });
    let manager = ComputeManager::new(
        Arc::new(Ledger::in_memory()),
        registry,
        secrets,
        FixedConnector::new(LocalMachine::new(Vec::new())),
    );
    let settings = GlobalSettingsStore::in_memory();
    let input = |max_machines| ProviderInput {
        label: "Cloud".to_string(),
        kind: ProviderKind::Hetzner,
        secret: Some("token".to_string()),
        max_machines,
        ..Default::default()
    };
    let quote = quote_input(&manager, &settings, &input(2)).await.unwrap();
    assert!(manager.registry.list(&settings).unwrap().is_empty(), "a quote saves nothing");
    let refused = save_provider(&manager, &settings, input(3), Some(quote.clone())).await;
    assert_eq!(refused.unwrap_err().code, ERR_SPEND);
    assert!(manager.registry.list(&settings).unwrap().is_empty());
    let saved = save_provider(&manager, &settings, input(2), Some(quote.clone())).await.unwrap();
    assert_eq!(saved.confirmed_price, Some(quote.quote.price));
    assert_eq!(saved.architecture.as_deref(), Some("amd64"));
}
