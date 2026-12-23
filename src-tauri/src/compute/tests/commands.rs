//! The connection test and the removal of a provider.

use std::sync::Arc;

use super::{ssh_server, FixedConnector, LocalMachine, MemorySecrets};
use crate::compute::commands::{remove_provider, save_provider, test_provider};
use crate::compute::keys;
use crate::compute::ledger::{Ledger, MachineRecord, SessionRecord};
use crate::compute::manager::ComputeManager;
use crate::compute::registry::{ProviderInput, ProviderKind, ProviderRecord, Registry};
use crate::compute::ERR_PROVIDER_IN_USE;
use crate::github_tokens::SecretStore as _;
use crate::global_settings::GlobalSettingsStore;
use crate::tools::agent_exec::remote::retry_ends;

// CPV-FR-TSSH, CPV-FR-HKEY, CPV-FR-DELP, CPV-FR-EDIT: the test of a new host gives the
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

    let first = test_provider(&manager, &provider).await.unwrap();
    assert_eq!(first.fingerprint.as_deref(), Some(server.fingerprint.as_str()));
    assert!(!first.confirmed && first.system.is_none());
    provider.host_fingerprint = first.fingerprint;
    let second = test_provider(&manager, &provider).await.unwrap();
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
    // A new token can be of another vendor project, which holds no such VM.
    let change = ProviderInput {
        id: Some("box".to_string()),
        kind: ProviderKind::Hetzner,
        secret: Some("another-token".to_string()),
        ..Default::default()
    };
    let refused = save_provider(&manager, &settings, change).unwrap_err();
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
