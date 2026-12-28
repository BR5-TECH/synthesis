//! The life of a machine, against the second provider and a scripted shell.

use std::sync::atomic::Ordering;
use std::time::Duration;

use futures_util::FutureExt as _;

use super::world::{acquire, record, world, world_over, CLOCK, MINUTE};
use crate::compute::ledger::{Ledger, SessionRecord};
use crate::compute::provider::{Power, LABEL_ENDS, LABEL_MANAGED, LABEL_OWNER, LABEL_STREAM};
use crate::compute::registry::ProviderRecord;
use crate::compute::{
    ERR_MACHINE_LIMIT, ERR_NOT_READY, ERR_PERMISSION, ERR_SETUP, ERR_SPEND, ERR_STORE,
};
use crate::tools::agent_exec::remote::end_sessions;

// CPV-FR-PORT: each test here drives a second adapter of the port, with no
// change to the manager or the SSH path.
//
// CPV-FR-RECD, CPV-FR-LABL, CPV-FR-EKEY, CPV-FR-BOOT, CPV-FR-ROTA, CPV-FR-STRM,
// CPV-FR-NOSC, CPV-FR-JHUQ: one VM serves the stream. Its record precedes the create call,
// its host key is pinned before the first connection and replaced over it, and
// no secret is in the labels, the user-data key or the ledger.
#[tokio::test]
async fn one_vm_is_provisioned_and_reused_for_a_stream() {
    let world = world();
    let provider = record();
    let first = acquire(&world, &provider, "stream-1").await.unwrap();
    world.manager.release(&first.machine_id);
    // MSZ-FR-TUEF: a new size is for the next VM.
    let provider = ProviderRecord { server_type: "cx43".to_string(), ..provider };
    let second = acquire(&world, &provider, "stream-1").await.unwrap();

    assert_eq!(first.machine_id, second.machine_id);
    // AWP-FR-SKVD: a held VM can be behind a firewall. Its refusal is the reason
    // that the author reads, and it stops no connection that works.
    assert_eq!(world.provider.let_in.lock().unwrap().len(), 1);
    world.manager.release(&second.machine_id);
    *world.provider.firewall_refuses.lock().unwrap() = Some(ERR_PERMISSION);
    world.connector.refusals.store(1, Ordering::SeqCst);
    let refused = acquire(&world, &provider, "stream-1").await.err().unwrap();
    assert_eq!(refused.code, ERR_PERMISSION);
    acquire(&world, &provider, "stream-1").await.unwrap();
    assert_eq!(*world.provider.creates.lock().unwrap(), [(first.machine_id.clone(), true)]);
    let vendor = world.provider.machines.lock().unwrap()[0].clone();
    assert_eq!(vendor.labels[LABEL_MANAGED], "true");
    assert_eq!(vendor.labels[LABEL_OWNER], world.manager.ledger.owner);
    let machine = world.manager.ledger.machine(&first.machine_id).unwrap();
    assert_eq!(machine.server_type, "cx33");
    let ends = (machine.created_at_ms + 480 * MINUTE) / 1000;
    assert_eq!(vendor.labels[LABEL_ENDS], ends.to_string());
    assert!(!vendor.labels[LABEL_STREAM].contains("stream-1"), "a label is a digest");

    // The tools are there before the first turn has the VM.
    let ran = world.shell.scripts.lock().unwrap().clone();
    let at = |marker: &str| ran.iter().position(|script| script.contains(marker)).expect(marker);
    assert!(at("ssh-keygen") < at("apt-get") && at("apt-get") < at("synthesis-watchdog.timer"));
    assert!(at("synthesis-watchdog.timer") < at("touch /var/lib/synthesis/heartbeat"));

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

// CPV-FR-FAIL, CPV-FR-JHUQ, CPV-FR-DSNX, CPV-FR-SPND, CPV-FR-LIMT, MSZ-FR-EMUD: a VM that
// never answers SSH, or whose setup fails, is destroyed. No VM is made with no
// durable ledger, with no confirmed spend, or above the maximum.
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
    for (step, marker, cause) in [
        ("install", "apt-get", "no space left on device"),
        ("check", "synthesis-watchdog.timer", "The watchdog of the VM does not run."),
    ] {
        *world.shell.answers.lock().unwrap() = vec![(marker, cause, 1)];
        let failed = acquire(&world, &provider, "s1").await.err().unwrap();
        assert_eq!(failed.code, ERR_SETUP, "{step}");
        assert!(failed.message.contains(step) && failed.message.contains(cause), "{failed}");
        assert!(world.provider.machines.lock().unwrap().is_empty(), "{step}");
        assert!(world.manager.ledger.read().machines.is_empty(), "{step}");
    }
    world.shell.answers.lock().unwrap().clear();

    let unsafe_world = world_over(Ledger::not_durable());
    let refused = acquire(&unsafe_world, &provider, "s1").await.err().unwrap();
    assert_eq!(refused.code, ERR_STORE);
    assert!(unsafe_world.provider.creates.lock().unwrap().is_empty());

    // A full vendor is tried again (REX-FR-REST).
    world.provider.full.store(2, Ordering::SeqCst);
    acquire(&world, &provider, "s1").await.unwrap();
    // MSZ-FR-SKSL: a VM of another size counts too.
    let sized = ProviderRecord { server_type: "cx43".to_string(), ..provider.clone() };
    let limit = acquire(&world, &sized, "s2").await.err().unwrap();
    assert_eq!(limit.code, ERR_MACHINE_LIMIT);

    provider.confirmed_price = None;
    provider.max_machines = 5;
    let unconfirmed = acquire(&world, &provider, "s3").await.err().unwrap();
    assert_eq!(unconfirmed.code, ERR_SPEND);
    assert!(unconfirmed.message.contains("Settings → Machines → Compute"), "{unconfirmed}");
    provider.sized_by_project = true;
    let unconfirmed = acquire(&world, &provider, "s3").await.err().unwrap();
    assert!(unconfirmed.message.contains("Settings → Runs → Execution"), "{unconfirmed}");
}

// CPV-FR-WAKE, CPV-FR-MNHZ, AWP-FR-SKVD, REX-FR-REAT: a powered-off VM that holds an unread result starts
// again, at the address that it has then, and one with no unread result is
// replaced.
#[tokio::test]
async fn a_powered_off_vm_with_an_unread_result_starts_again() {
    let world = world();
    let provider = record();
    let first = acquire(&world, &provider, "s1").await.unwrap();
    world.manager.release(&first.machine_id);
    let power_off = || {
        world.provider.machines.lock().unwrap().iter_mut().for_each(|m| m.power = Power::Stopped)
    };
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
    *world.provider.next_address.lock().unwrap() = Some("192.0.2.99".to_string());

    let again = acquire(&world, &provider, "s1").await.unwrap();

    assert_eq!(again.machine_id, first.machine_id);
    // CPV-FR-MNHZ, AWP-FR-SKVD.
    let machine = world.manager.ledger.machine(&first.machine_id).unwrap();
    assert_eq!(machine.address.as_deref(), Some("192.0.2.99"));
    assert_eq!(world.connector.targets.lock().unwrap().last().unwrap().0, "192.0.2.99");
    assert_eq!(world.provider.let_in.lock().unwrap().join(" "), world.manager.ledger.owner);
    assert!(world.provider.machines.lock().unwrap()[0].is_running());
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
