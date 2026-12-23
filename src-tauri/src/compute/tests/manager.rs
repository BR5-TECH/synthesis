//! The life of a machine, against the second provider and a scripted shell.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::FutureExt as _;

use super::{FakeProvider, FixedConnector, MemorySecrets};
use crate::compute::ledger::{Ledger, SessionRecord};
use crate::compute::manager::{ComputeManager, Request, Timing};
use crate::compute::provider::{ComputeProvider, PriceQuote, LABEL_MANAGED, LABEL_STREAM};
use crate::compute::registry::{ProviderKind, ProviderRecord, Registry};
use crate::compute::shell::{Input, OutputSink, RemoteShell, ShellFuture, Tunnel};
use crate::compute::{keys, ComputeError, ERR_MACHINE_LIMIT, ERR_NOT_READY, ERR_SPEND};
use crate::tools::agent_exec::remote::end_sessions;

/// A shell that runs nothing: it records each script and answers as a new VM
/// does.
#[derive(Default)]
struct Scripted {
    scripts: Mutex<Vec<String>>,
}

impl RemoteShell for Scripted {
    fn run<'a>(
        &'a self,
        script: &'a str,
        _input: Input,
        sink: &'a mut dyn OutputSink,
    ) -> ShellFuture<'a, Result<u32, ComputeError>> {
        Box::pin(async move {
            self.scripts.lock().unwrap().push(script.to_string());
            if script.contains("ssh-keygen") {
                sink.stdout(keys::generate("rotated").unwrap().public.as_bytes());
            }
            Ok(0)
        })
    }

    fn reverse_tunnel<'a>(
        &'a self,
        local_port: u16,
        _preferred: Option<u16>,
    ) -> ShellFuture<'a, Result<Tunnel, ComputeError>> {
        Box::pin(async move { Ok(Tunnel { remote_port: local_port }) })
    }
}

static CLOCK: AtomicU64 = AtomicU64::new(1_000_000);

fn test_now() -> u64 {
    CLOCK.load(Ordering::SeqCst)
}

const MINUTE: u64 = 60_000;

struct World {
    manager: ComputeManager,
    provider: Arc<FakeProvider>,
    connector: Arc<FixedConnector>,
    shell: Arc<Scripted>,
    machine_secrets: Arc<MemorySecrets>,
}

fn world() -> World {
    let ledger = Arc::new(Ledger::in_memory());
    let provider = Arc::new(FakeProvider::default());
    *provider.ledger.lock().unwrap() = Some(ledger.clone());
    let shell = Arc::new(Scripted::default());
    let connector = FixedConnector::new(shell.clone());
    let machine_secrets = Arc::new(MemorySecrets::default());
    let mut registry = Registry::new(Arc::new(MemorySecrets::default()));
    let adapter = provider.clone();
    registry.adapters = Arc::new(move |_, _| Ok(adapter.clone() as Arc<dyn ComputeProvider>));
    let mut manager =
        ComputeManager::new(ledger, registry, machine_secrets.clone(), connector.clone());
    manager.timing = Timing {
        ready_limit: Duration::from_secs(5),
        ssh_limit: Duration::from_millis(50),
        retry_delay: Duration::from_millis(1),
    };
    manager.now_ms = test_now;
    World { manager, provider, connector, shell, machine_secrets }
}

fn record() -> ProviderRecord {
    ProviderRecord {
        id: "cp-1".to_string(),
        label: "Fake".to_string(),
        kind: ProviderKind::Hetzner,
        idle_timeout_minutes: 30,
        max_lifetime_minutes: 480,
        max_machines: 2,
        confirmed_price: Some(PriceQuote { hourly: 0.012, currency: "EUR".to_string() }),
        ..Default::default()
    }
}

async fn acquire(
    world: &World,
    provider: &ProviderRecord,
    stream: &str,
) -> Result<crate::compute::manager::Lease, ComputeError> {
    world
        .manager
        .acquire(&Request {
            provider,
            project_key: "/work/widgets",
            stream_key: stream,
            stream_name: "Feature",
            cancelled: &|| false,
            phase: &|_, _| {},
        })
        .await
}

// CPV-FR-PORT: each test here drives a second adapter of the port, with no
// change to the manager or the SSH path.
//
// CPV-FR-RECD, CPV-FR-LABL, CPV-FR-EKEY, CPV-FR-BOOT, CPV-FR-ROTA, CPV-FR-STRM,
// CPV-FR-NOSC: one VM serves the stream. Its record precedes the create call,
// its host key is pinned before the first connection and replaced over it, and
// no secret is in the labels, the user-data key or the ledger.
#[tokio::test]
async fn one_vm_is_provisioned_and_reused_for_a_stream() {
    let world = world();
    let provider = record();
    let first = acquire(&world, &provider, "stream-1").await.unwrap();
    world.manager.release(&first.machine_id);
    let second = acquire(&world, &provider, "stream-1").await.unwrap();

    assert_eq!(first.machine_id, second.machine_id);
    assert_eq!(*world.provider.creates.lock().unwrap(), [(first.machine_id.clone(), true)]);
    let vendor = world.provider.machines.lock().unwrap()[0].clone();
    assert_eq!(vendor.labels[LABEL_MANAGED], "true");
    assert!(!vendor.labels[LABEL_STREAM].contains("stream-1"), "a label is a digest");

    let targets = world.connector.targets.lock().unwrap().clone();
    let injected = targets[0].1.clone().expect("pinned before the first connection");
    assert_ne!(targets[1].1.clone().unwrap(), injected, "the injected key is replaced");

    let client_key =
        world.machine_secrets.0.lock().unwrap().get(&first.machine_id).cloned().unwrap();
    // The first lines of each key are the same header, so a later one.
    let body = client_key.lines().nth(3).unwrap().to_string();
    let ledger = serde_json::to_string(&world.manager.ledger.read()).unwrap();
    let user_data = world.provider.user_data.lock().unwrap()[0].clone();
    assert!(!ledger.contains(&body) && !user_data.contains(&body), "the client key stays here");
}

// CPV-FR-FAIL, CPV-FR-SPND, CPV-FR-LIMT: a VM that never answers SSH is
// destroyed, and no VM is made with no confirmed spend or above the maximum.
#[tokio::test]
async fn a_failed_or_refused_provisioning_leaves_no_vm() {
    let world = world();
    let mut provider = record();
    provider.max_machines = 1;

    world.connector.refusals.store(u32::MAX, Ordering::SeqCst);
    let failed = acquire(&world, &provider, "s1").await.err().unwrap();
    assert_eq!(failed.code, ERR_NOT_READY);
    assert!(world.provider.machines.lock().unwrap().is_empty());
    assert!(world.manager.ledger.read().machines.is_empty());
    assert!(world.machine_secrets.0.lock().unwrap().is_empty());

    world.connector.refusals.store(0, Ordering::SeqCst);
    // A full vendor is tried again (REX-FR-REST).
    world.provider.full.store(2, Ordering::SeqCst);
    acquire(&world, &provider, "s1").await.unwrap();
    let limit = acquire(&world, &provider, "s2").await.err().unwrap();
    assert_eq!(limit.code, ERR_MACHINE_LIMIT);

    provider.confirmed_price = None;
    provider.max_machines = 5;
    let unconfirmed = acquire(&world, &provider, "s3").await.err().unwrap();
    assert_eq!(unconfirmed.code, ERR_SPEND);
}

// CPV-FR-WAKE, REX-FR-REAT: a powered-off VM that holds an unread result starts
// again, and one with no unread result is replaced.
#[tokio::test]
async fn a_powered_off_vm_with_an_unread_result_starts_again() {
    let world = world();
    let provider = record();
    let first = acquire(&world, &provider, "s1").await.unwrap();
    world.manager.release(&first.machine_id);
    let power_off =
        || world.provider.machines.lock().unwrap().iter_mut().for_each(|m| m.running = false);
    world
        .manager
        .ledger
        .put_session(SessionRecord {
            machine_id: first.machine_id.clone(),
            session: "synth-1".to_string(),
            started: true,
            ..Default::default()
        })
        .unwrap();
    power_off();

    let again = acquire(&world, &provider, "s1").await.unwrap();

    assert_eq!(again.machine_id, first.machine_id);
    assert!(world.provider.machines.lock().unwrap()[0].running);
    world.manager.release(&again.machine_id);
    world.manager.ledger.remove_session("synth-1").unwrap();
    power_off();
    let replaced = acquire(&world, &provider, "s1").await.unwrap();
    assert_ne!(replaced.machine_id, first.machine_id);
}

// CPV-FR-IDLE, CPV-FR-DEST, CPV-FR-GONE: the idle time starts at the release. A
// VM with a turn result that is not read is not idle, also where the turn ended
// with no reader and the VM does not answer SSH. The end of the run starts the
// idle time, and the lifetime ends each VM.
#[tokio::test]
async fn a_vm_ends_when_it_is_idle_or_too_old() {
    let world = world();
    let provider = record();
    let providers = [provider.clone()];
    let lease = acquire(&world, &provider, "s1").await.unwrap();

    CLOCK.fetch_add(60 * MINUTE, Ordering::SeqCst);
    assert!(!world.manager.reap(&providers).await, "a busy VM stays");
    world.manager.release(&lease.machine_id);
    CLOCK.fetch_add(29 * MINUTE, Ordering::SeqCst);
    assert!(!world.manager.reap(&providers).await);

    let session = SessionRecord {
        provider_id: provider.id.clone(),
        machine_id: lease.machine_id.clone(),
        session: "synth-1".to_string(),
        dir: "/home/agent/turns/synth-1".to_string(),
        started: true,
        ..Default::default()
    };
    world.manager.ledger.put_session(session.clone()).unwrap();
    // The turn ended there, and no SSH connection succeeds.
    world.connector.refusals.store(u32::MAX, Ordering::SeqCst);
    CLOCK.fetch_add(2 * MINUTE, Ordering::SeqCst);
    assert!(!world.manager.reap(&providers).await, "the result is not read");
    CLOCK.fetch_add(120 * MINUTE, Ordering::SeqCst);
    assert!(!world.manager.reap(&providers).await);

    // The run ends.
    world.connector.refusals.store(0, Ordering::SeqCst);
    end_sessions(&world.manager, &providers, vec![session]).await;
    // REX-FR-KILL: the end of a run removes the turn folder.
    let ran = world.shell.scripts.lock().unwrap().join("\n");
    assert!(ran.contains("rm -rf -- '/home/agent/turns/synth-1'"), "{ran}");
    CLOCK.fetch_add(29 * MINUTE, Ordering::SeqCst);
    assert!(!world.manager.reap(&providers).await, "the idle time starts at the end of the run");
    CLOCK.fetch_add(2 * MINUTE, Ordering::SeqCst);
    assert!(world.manager.reap(&providers).await);
    assert_eq!(*world.provider.destroyed.lock().unwrap(), ["v1"]);
    assert!(world.manager.ledger.read().sessions.is_empty());

    let next = acquire(&world, &provider, "s1").await.unwrap();
    CLOCK.fetch_add(481 * MINUTE, Ordering::SeqCst);
    assert!(world.manager.reap(&providers).await, "the lifetime ends a busy VM too");
    assert!(world.manager.ledger.machine(&next.machine_id).is_none());
}

// CPV-FR-DEST: a turn that takes the VM while the expiry check destroys it gets
// a new one, and not the VM that ends.
#[tokio::test]
async fn a_turn_takes_no_vm_that_the_expiry_check_ends() {
    let world = world();
    let provider = record();
    let providers = [provider.clone()];
    let old = acquire(&world, &provider, "s1").await.unwrap();
    world.manager.release(&old.machine_id);
    CLOCK.fetch_add(31 * MINUTE, Ordering::SeqCst);
    let gate = world.provider.gate.clone();
    let held = gate.lock().unwrap();

    let turn = async {
        while !world.provider.destroying.load(Ordering::SeqCst) {
            tokio::task::yield_now().await;
        }
        let mut taking = Box::pin(acquire(&world, &provider, "s1"));
        assert!((&mut taking).now_or_never().is_none(), "the turn waits for the check");
        assert!(!world.manager.is_busy(&old.machine_id), "it does not take the old VM");
        drop(held);
        taking.await.unwrap()
    };
    let both = async { tokio::join!(world.manager.reap(&providers), turn) };
    let (reaped, taken) =
        tokio::time::timeout(Duration::from_secs(30), both).await.expect("both end");

    assert!(reaped);
    assert_ne!(taken.machine_id, old.machine_id);
    assert!(world.manager.ledger.machine(&taken.machine_id).is_some());
}

// CPV-FR-IDLE, REX-FR-KILL, REX-FR-PVYF: which session record keeps a VM from
// being idle.
#[test]
fn a_session_holds_its_vm_until_its_result_or_edits_are_here() {
    let world = world();
    for (started, kill_pending, collect_pending, lost, idle) in [
        (false, false, false, false, true),
        (true, false, false, false, false),
        (true, true, false, false, true),
        (true, true, true, false, false),
        (true, false, true, true, true),
    ] {
        let session = SessionRecord {
            machine_id: "synth-vm".to_string(),
            session: "synth-1".to_string(),
            started,
            kill_pending,
            collect_pending,
            lost,
            ..Default::default()
        };
        world.manager.ledger.put_session(session).unwrap();
        assert_eq!(world.manager.is_idle("synth-vm"), idle, "{started} {kill_pending} {lost}");
        world.manager.ledger.remove_session("synth-1").unwrap();
    }
}

// CPV-FR-ORPH, CPV-FR-DEST, CPV-FR-HBEA: a labelled VM with no record is an
// orphan and is not destroyed by the scan, the heartbeat reaches each held VM,
// and the end of a stream destroys its VMs.
#[tokio::test]
async fn orphans_are_listed_and_a_stream_end_destroys_its_vm() {
    let world = world();
    let provider = record();
    let providers = [provider.clone()];
    acquire(&world, &provider, "s1").await.unwrap();
    world.provider.machines.lock().unwrap().push(crate::compute::provider::VendorMachine {
        vendor_id: "v9".to_string(),
        name: "synth-lost".to_string(),
        address: None,
        running: true,
        labels: Default::default(),
        created_at: None,
    });

    let orphans = world.manager.orphans(&providers).await;
    assert_eq!(orphans.len(), 1);
    assert_eq!(orphans[0].1.vendor_id, "v9");
    assert!(world.provider.destroyed.lock().unwrap().is_empty());

    world.manager.heartbeat().await;
    let touched = world.shell.scripts.lock().unwrap().last().cloned().unwrap();
    assert_eq!(touched, "touch /var/lib/synthesis/heartbeat");

    world.manager.destroy_stream(&providers, "/work/widgets", "s1").await;
    assert_eq!(*world.provider.destroyed.lock().unwrap(), ["v1"]);
    assert!(world.manager.ledger.read().machines.is_empty());
}
