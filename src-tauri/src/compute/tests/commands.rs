//! The connection test and the removal of a provider.

use std::sync::Arc;

use super::{ssh_server, FakeProvider, FixedConnector, LocalMachine, MemorySecrets};
use crate::compute::commands::{remove_provider, save_provider, test_provider};
use crate::compute::keys;
use crate::compute::ledger::{Ledger, MachineRecord, SessionRecord};
use crate::compute::manager::ComputeManager;
use crate::compute::provider::{ComputeProvider, VendorMachine};
use crate::compute::registry::{ProviderInput, ProviderKind, ProviderRecord, Registry};
use crate::compute::size::{DiskSize, MachineSize};
use crate::compute::size_commands::quote_size;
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
    let mut provider = ProviderRecord {
        id: "box".to_string(),
        kind: ProviderKind::Ssh,
        host: "127.0.0.1".to_string(),
        port: server.port,
        user: "agent".to_string(),
        ..Default::default()
    };

    let first = test_provider(&manager, &provider, &|_| {}).await.unwrap();
    assert_eq!(first.fingerprint.as_deref(), Some(server.fingerprint.as_str()));
    assert!(!first.confirmed && first.system.is_none());
    provider.host_fingerprint = first.fingerprint;
    let second = test_provider(&manager, &provider, &|_| {}).await.unwrap();
    assert!(second.confirmed);
    assert!(!second.system.unwrap().is_empty());

    ledger
        .change(|data| {
            data.machines.push(MachineRecord {
                id: "m1".to_string(),
                provider_id: "box".to_string(),
                ..Default::default()
            });
        })
        .unwrap();
    let settings = GlobalSettingsStore::in_memory();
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
    let id = save_provider(&manager, &settings, input(None, "revoked")).await.unwrap().id;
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
        let saved = save_provider(&manager, &settings, input(Some(&id), token)).await;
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
