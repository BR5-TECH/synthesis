//! The end of the VMs, their state, and the VMs with no record.

use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::Manager as _;

use super::world::{acquire, record, unread, world, World, CLOCK, MINUTE};
use crate::compute::ledger::{EndReason, MachineRecord};
use crate::compute::manager::MachineState;
use crate::compute::notices::{notices, NoticeKind};
use crate::compute::provider::{Power, VendorMachine, LABEL_ENDS, LABEL_OWNER};
use crate::compute::quit::{busy_machines, end_machines, question, Busy};
use crate::compute::views::{machine_views, Loses, MachineView};
use crate::compute::{ERR_LOGIN, ERR_PROVIDER_IN_USE, ERR_PROVISIONING_FAILED, ERR_TOKEN_REJECTED};

/// A VM of the stream that no turn uses.
async fn held(world: &World, stream: &str) -> String {
    let lease = acquire(world, &record(), stream).await.unwrap();
    world.manager.release(&lease.machine_id);
    lease.machine_id
}

fn end_of(world: &World, id: &str) -> Option<(EndReason, u32)> {
    world.manager.ledger.machine(id)?.end.map(|end| (end.reason, end.tries))
}

fn view(world: &World, id: &str) -> MachineView {
    let views = machine_views(&world.manager, &[record()]);
    views.into_iter().find(|view| view.id == id).unwrap()
}

fn kinds(world: &World, open: &[String]) -> Vec<NoticeKind> {
    notices(&world.manager, open).into_iter().map(|notice| notice.kind).collect()
}

// CPV-FR-FRJR, CPV-FR-AGSD, CPV-FR-SDMQ: a delete that the vendor refuses stays
// on the record and is tried again, the author hears of it after 3 tries, and
// only rejected credentials or an ended sign-in let the author remove the record.
#[tokio::test]
async fn an_end_is_recorded_and_tried_until_the_vendor_confirms_it() {
    let world = world();
    let providers = [record()];
    let id = held(&world, "s1").await;
    world.manager.request_stream_end("/work/widgets", "s1", EndReason::RunEnded);
    *world.provider.refuses.lock().unwrap() = Some(ERR_PROVISIONING_FAILED);

    for tries in 1..=3 {
        assert!(kinds(&world, &[]).is_empty(), "{tries}");
        assert!(world.manager.reap(&providers).await);
        assert_eq!(end_of(&world, &id), Some((EndReason::RunEnded, tries)));
    }
    let told = notices(&world.manager, &[]);
    assert_eq!((told.len(), told[0].kind), (1, NoticeKind::DestroyFailed));
    assert_eq!((told[0].hourly, told[0].currency.as_str()), (Some(0.012), "EUR"));
    assert!(!view(&world, &id).forgettable);
    let kept = world.manager.forget_unreachable(&id).unwrap_err();
    assert_eq!(kept.code, ERR_PROVIDER_IN_USE);

    for refusal in [ERR_TOKEN_REJECTED, ERR_LOGIN] {
        *world.provider.refuses.lock().unwrap() = Some(refusal);
        let second = held(&world, "s2").await;
        world.manager.request_stream_end("/work/widgets", "s2", EndReason::Stream);
        world.manager.reap(&providers).await;
        assert!(view(&world, &second).forgettable, "{refusal}");
        world.manager.forget_unreachable(&second).unwrap();
        assert!(world.manager.ledger.machine(&second).is_none(), "{refusal}");
    }

    *world.provider.refuses.lock().unwrap() = None;
    world.manager.reap(&providers).await;
    assert!(world.manager.ledger.machine(&id).is_none());
    assert!(kinds(&world, &[]).is_empty(), "the notice ends with its cause");
}

// CPV-FR-FRJR, CPV-FR-AUDK, CPV-FR-DEST: a turn that comes before the delete
// keeps a VM whose run, idle time, or quit ended it, and no other. An end by the
// run waits for the work on the VM.
#[tokio::test]
async fn a_turn_keeps_only_a_vm_that_nothing_took_from_it() {
    for (reason, kept) in [
        (EndReason::RunEnded, true),
        (EndReason::Idle, true),
        (EndReason::Quit, true),
        (EndReason::Author, false),
        (EndReason::Stream, false),
        (EndReason::Lifetime, false),
    ] {
        let world = world();
        let id = held(&world, "s1").await;
        world.manager.request_end(&id, reason).unwrap();
        let next = acquire(&world, &record(), "s1").await.unwrap();
        assert_eq!(next.machine_id == id, kept, "{reason:?}");
        assert_eq!(end_of(&world, &next.machine_id), None, "{reason:?}");
    }

    let world = world();
    let id = held(&world, "s1").await;
    world.manager.ledger.put_session(unread(&id)).unwrap();
    world.manager.request_end(&id, EndReason::RunEnded).unwrap();
    assert!(!world.manager.reap(&[record()]).await, "its work is not here");
    world.manager.ledger.remove_session("synth-1").unwrap();
    assert!(world.manager.reap(&[record()]).await);
    assert!(world.manager.ledger.machine(&id).is_none());
}

// CPV-FR-FRJR: the author ends a VM whose create call has no answer. The record
// stays until the vendor can name the VM.
#[tokio::test]
async fn a_vm_that_is_being_made_keeps_its_record_until_the_vendor_names_it() {
    let world = world();
    let record = MachineRecord { id: "synth-new".to_string(), ..Default::default() };
    world.manager.ledger.change(|data| data.machines.push(record)).unwrap();
    world.manager.mark_busy("synth-new");
    let ends = || world.manager.end("synth-new", EndReason::Author, world.provider.clone());

    ends().await.unwrap_err();
    assert_eq!(end_of(&world, "synth-new"), Some((EndReason::Author, 1)));

    world.manager.release("synth-new");
    ends().await.unwrap();
    assert!(world.manager.ledger.machine("synth-new").is_none());
}

// CPV-FR-WTWS, CPV-FR-WAKE: a VM whose lifetime ended while the application was
// closed gets one hour for the work that it holds, and the watchdog hears of it.
// A VM with no work, and one that is half made, end.
#[tokio::test]
async fn work_on_a_vm_of_an_earlier_day_gets_one_rescue_time() {
    let world = world();
    let providers = [record()];
    let holds = held(&world, "s1").await;
    let empty = held(&world, "s2").await;
    world.manager.ledger.put_session(unread(&holds)).unwrap();
    let half = MachineRecord {
        id: "synth-half".to_string(),
        provider_id: "cp-1".to_string(),
        ..Default::default()
    };
    world.manager.ledger.change(|data| data.machines.push(half)).unwrap();
    CLOCK.fetch_add(2000 * MINUTE, Ordering::SeqCst);
    world.provider.machines.lock().unwrap().iter_mut().for_each(|m| m.power = Power::Stopped);

    world.manager.settle_after_start();
    assert_eq!(end_of(&world, "synth-half"), Some((EndReason::Unusable, 0)));
    world.manager.reap(&providers).await;
    let left: Vec<_> = world.manager.ledger.read().machines.into_iter().map(|m| m.id).collect();
    assert_eq!(left, [holds.as_str()], "{empty} holds nothing");

    let again = acquire(&world, &record(), "s1").await.unwrap();
    assert_eq!(again.machine_id, holds);
    let until = (CLOCK.load(Ordering::SeqCst) + 60 * MINUTE) / 1000;
    let scripts = world.shell.scripts.lock().unwrap().join("\n");
    assert!(scripts.contains(&format!("echo {until} >/var/lib/synthesis/ends")), "{scripts}");
    world.manager.release(&holds);

    CLOCK.fetch_add(61 * MINUTE, Ordering::SeqCst);
    world.manager.settle_after_start();
    assert!(world.manager.reap(&providers).await, "there is no second hour");
    assert!(world.manager.ledger.read().machines.is_empty());
}

// CPV-FR-VSVE, CPV-FR-VEWK, CPV-FR-GONE, CPV-FR-IDLE: the check gives each VM one state and
// destroys nothing. A turn that the ledger does not know keeps the VM, also
// where the VM does not answer the next time.
#[tokio::test]
async fn the_check_gives_each_vm_one_state() {
    use EndReason::{Idle as IdleTime, Lifetime};
    use Loses::{Edits, Nothing, Turn};
    use MachineState::{HoldsEdits, Idle, PoweredOff, RunningTurn, Unreachable};
    // The session of the ledger, the sessions there, the power, the SSH answer.
    // Then what the author reads: the state, the loss, and the reason of the end.
    for (name, session, there, on, answers, state, loses, ends_by) in [
        ("a known turn", true, "synth-1\n", true, true, RunningTurn, Turn, Lifetime),
        ("an unknown turn", false, "synth-9\n", true, true, RunningTurn, Turn, Lifetime),
        ("a turn that ended", true, "", true, true, HoldsEdits, Edits, Lifetime),
        ("nothing", false, "", true, true, Idle, Nothing, IdleTime),
        ("powered off with edits", true, "", false, true, PoweredOff, Edits, Lifetime),
        ("no answer", false, "", true, false, Unreachable, Nothing, IdleTime),
    ] {
        let world = world();
        let id = held(&world, "s1").await;
        if session {
            world.manager.ledger.put_session(unread(&id)).unwrap();
        }
        world.provider.machines.lock().unwrap()[0].power =
            if on { Power::Running } else { Power::Stopped };
        *world.shell.answers.lock().unwrap() = vec![("tmux ls", there, 0)];
        world.connector.refusals.store(if answers { 0 } else { 1 }, Ordering::SeqCst);

        world.manager.survey(&[record()]).await;

        let machine = world.manager.ledger.machine(&id).unwrap();
        assert_eq!(world.manager.state_of(&machine), state, "{name}");
        assert_eq!(world.manager.is_idle(&id), loses == Nothing, "{name}");
        let shown = view(&world, &id);
        assert_eq!((shown.state, shown.loses, shown.ends_by), (state, loses, ends_by), "{name}");
        assert!(world.manager.checked_at_ms(&id).is_some(), "{name}");
    }

    let world = world();
    let id = held(&world, "s1").await;
    *world.shell.answers.lock().unwrap() = vec![("tmux ls", "synth-9\n", 0)];
    world.manager.survey(&[record()]).await;
    world.connector.refusals.store(1, Ordering::SeqCst);
    world.manager.heartbeat(&[record()]).await;
    CLOCK.fetch_add(31 * MINUTE, Ordering::SeqCst);
    assert!(!world.manager.reap(&[record()]).await, "the turn can still run there");
    world.shell.answers.lock().unwrap().clear();
    world.manager.heartbeat(&[record()]).await;
    assert!(world.manager.reap(&[record()]).await, "the turn ended");

    // AWP-FR-SKVD: a silent VM is looked at again where its firewall changed.
    let moved = held(&world, "s1").await;
    for (changes, state) in [(false, MachineState::Unreachable), (true, Idle)] {
        world.provider.firewall_changes.store(changes, Ordering::SeqCst);
        world.provider.let_in.lock().unwrap().clear();
        world.connector.refusals.store(1, Ordering::SeqCst);
        world.manager.heartbeat(&[record()]).await;
        assert_eq!(view(&world, &moved).state, state, "{changes}");
        assert_eq!(world.provider.let_in.lock().unwrap().len(), 1, "{changes}");
    }

    let gone = moved;
    world.provider.machines.lock().unwrap().clear();
    world.manager.survey(&[record()]).await;
    assert!(world.manager.ledger.machine(&gone).is_none(), "{id} and {gone} are gone");
}

fn labelled(name: &str, owner: Option<&str>, ends_ms: Option<u64>) -> VendorMachine {
    let mut labels = std::collections::BTreeMap::new();
    labels.extend(owner.map(|owner| (LABEL_OWNER.to_string(), owner.to_string())));
    labels.extend(ends_ms.map(|ms| (LABEL_ENDS.to_string(), (ms / 1000).to_string())));
    VendorMachine {
        vendor_id: format!("id-{name}"),
        name: name.to_string(),
        power: Power::Running,
        labels,
        ..Default::default()
    }
}

// CPV-FR-ORPH, CPV-FR-VIOW, CPV-FR-ZSIQ, CPV-FR-AGSD: the scan destroys only
// what this installation made and whose time is over. It shows the others, also
// after a scan of another provider, and it keeps the key of a VM that is made.
#[tokio::test]
async fn the_scan_destroys_only_forgotten_vms_of_this_installation() {
    let world = world();
    let providers = [record()];
    let kept = held(&world, "s1").await;
    CLOCK.fetch_add(100 * MINUTE, Ordering::SeqCst);
    let now = CLOCK.load(Ordering::SeqCst);
    let mine = Some(world.manager.ledger.owner.clone());
    let mine = mine.as_deref();
    let long_ago = Some(now - 62 * MINUTE);
    world.provider.machines.lock().unwrap().extend([
        labelled("forgotten", mine, long_ago),
        labelled("just-ended", mine, Some(now - 60 * MINUTE)),
        labelled("no-end", mine, None),
        labelled("of-another", Some("other"), long_ago),
        labelled("no-labels", None, None),
    ]);
    let half = MachineRecord { id: "synth-half".to_string(), ..Default::default() };
    world.manager.ledger.change(|data| data.machines.push(half)).unwrap();
    *world.provider.keys.lock().unwrap() =
        vec![("synth-half".to_string(), false), (kept, true), ("gone".to_string(), true)];

    world.manager.sweep(&providers).await;

    assert_eq!(*world.provider.destroyed.lock().unwrap(), ["id-forgotten"]);
    let used: Vec<bool> = world.provider.keys.lock().unwrap().iter().map(|k| k.1).collect();
    assert_eq!(used, [true, false, false]);
    let shown = notices(&world.manager, &[]);
    let names = |kind| {
        let of = shown.iter().find(|notice| notice.kind == kind);
        of.map(|notice| notice.names.join(" ")).unwrap_or_default()
    };
    assert_eq!(names(NoticeKind::OrphansFound), "just-ended no-end no-labels of-another");
    assert_eq!(names(NoticeKind::OrphansDestroyed), "forgotten");

    let mut other = record();
    other.id = "cp-2".to_string();
    world.provider.machines.lock().unwrap().clear();
    world.manager.orphans(&[other]).await;
    assert_eq!(notices(&world.manager, &[]), shown, "only the asked provider changes");
}

// CPV-FR-AGSD: work of a project that is not open is announced.
#[tokio::test]
async fn work_of_a_closed_project_is_announced() {
    let world = world();
    let id = held(&world, "s1").await;
    world.manager.ledger.put_session(unread(&id)).unwrap();
    assert_eq!(kinds(&world, &[]), [NoticeKind::EditsWaiting]);
    assert!(kinds(&world, &["/work/widgets".to_string()]).is_empty());
}

// CPV-FR-HZUP, CPV-FR-MEUG: a quit ends each VM with no work, also where a turn
// is only prepared on it, and asks about the others. A delete with no answer in
// time keeps its mark.
#[tokio::test]
// The lock makes the delete at the vendor wait, and no task of the test takes it.
#[allow(clippy::await_holding_lock)]
async fn a_quit_ends_the_vms_with_no_work_and_asks_about_the_others() {
    let world = world();
    let providers = [record()];
    let works = held(&world, "s1").await;
    world.manager.ledger.put_session(unread(&works)).unwrap();
    let prepared = acquire(&world, &record(), "s2").await.unwrap().machine_id;

    let busy = busy_machines(&world.manager);
    assert_eq!(busy.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), [works.as_str()]);
    let text = question(&world.manager, &busy);
    assert!(text.contains("widgets, Feature: EUR 0.0120 for each hour"), "{text}");
    assert!(text.contains("holds work that is not on this computer"), "{text}");
    assert!(text.contains("The vendor bills each VM until you open Synthesis again"), "{text}");
    world.manager.mark_busy(&works);
    assert!(question(&world.manager, &busy).contains("a turn runs on it"));
    world.manager.release(&works);

    let gate = world.provider.gate.clone();
    let slow = gate.lock().unwrap();
    end_machines(&world.manager, &providers, Busy::Keep, Duration::from_millis(50)).await;
    assert_eq!(end_of(&world, &prepared), Some((EndReason::Quit, 0)));
    assert_eq!(end_of(&world, &works), None);
    drop(slow);

    let limit = Duration::from_secs(30);
    end_machines(&world.manager, &providers, Busy::Destroy, limit).await;
    assert!(world.manager.ledger.read().machines.is_empty());
}

// CPV-FR-DEST: the end of a stream destroys its VMs.
#[tokio::test]
async fn the_end_of_a_stream_destroys_its_vm() {
    let world = world();
    let lease = acquire(&world, &record(), "s1").await.unwrap();
    let other = held(&world, "s2").await;
    world.manager.destroy_stream(&[record()], "/work/widgets", "s1").await;
    assert!(world.manager.ledger.machine(&lease.machine_id).is_none());
    assert!(world.manager.ledger.machine(&other).is_some());
}

// CPV-FR-VSVE, CPV-FR-ORPH, CPV-FR-VIOW: a start of the application checks each
// VM and destroys what was forgotten, with no act of the author.
#[test]
fn a_start_checks_the_vms_and_scans_for_forgotten_ones() {
    CLOCK.fetch_add(100 * MINUTE, Ordering::SeqCst);
    let world = world();
    let id = tauri::async_runtime::block_on(held(&world, "s1"));
    let long_ago = Some(CLOCK.load(Ordering::SeqCst) - 62 * MINUTE);
    let forgotten = labelled("forgotten", Some(&world.manager.ledger.owner.clone()), long_ago);
    world.provider.machines.lock().unwrap().push(forgotten);
    let vendor = world.provider.clone();
    let manager = std::sync::Arc::new(world.manager);
    let app = tauri::test::mock_app();
    let settings = crate::global_settings::GlobalSettingsStore::in_memory();
    settings.save_compute_providers(vec![record()]).unwrap();
    app.manage(settings);
    app.manage(crate::compute::commands::ComputeState::with(manager.clone()));

    crate::compute::commands::start(app.handle());

    let ends = std::time::Instant::now() + Duration::from_secs(30);
    let done = || {
        manager.checked_at_ms(&id).is_some()
            && *vendor.destroyed.lock().unwrap() == ["id-forgotten"]
    };
    while !done() {
        assert!(std::time::Instant::now() < ends, "the start did not do both");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(manager.ledger.machine(&id).is_some());
}
