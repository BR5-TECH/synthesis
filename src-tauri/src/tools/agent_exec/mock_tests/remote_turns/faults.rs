//! A turn on a remote machine that is cancelled, fails, or loses its machine,
//! and the end of its stream.

use std::path::PathBuf;

use super::*;
use crate::compute::{
    ERR_IMAGE_ARCH, ERR_IMAGE_MISSING, ERR_IMAGE_PREPARE, ERR_MACHINE_DESTROYED, ERR_SSH_APPROVAL,
    ERR_SSH_UNREACHABLE,
};

fn until(condition: impl Fn() -> bool, turn_ended: impl Fn() -> bool) {
    let ends = std::time::Instant::now() + Duration::from_secs(30);
    while !condition() {
        assert!(!turn_ended(), "the turn ended too early");
        assert!(std::time::Instant::now() < ends, "the turn did not get there");
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl World {
    /// Run a turn and cancel it once `reached` holds.
    fn cancelled_at(&self, run_id: &str, reached: impl Fn() -> bool) -> AgentExecution {
        let cancellation = CancellationToken::new();
        std::thread::scope(|scope| {
            let turn = scope.spawn(|| self.turn(run_id, cancellation.clone()));
            until(&reached, || turn.is_finished());
            cancellation.cancel();
            turn.join().unwrap().expect("a cancelled turn is no failure")
        })
    }

    /// The process id that a script of the machine wrote, once it is there.
    fn pid(&self, name: &str) -> Option<String> {
        self.state(name).filter(|pid| pid.ends_with('\n'))
    }

    pub(super) fn failure(&self, run_id: &str) -> crate::compute::ComputeError {
        match self.turn(run_id, CancellationToken::new()) {
            Err(AgentExecutionError::RemoteFailed(error)) => error,
            other => panic!("{run_id}: {other:?}"),
        }
    }
}

// REX-FR-DKBT, REX-FR-SAKF: a cancel during the image build ends the build on
// the machine, although a closed channel does not end it.
#[test]
fn a_cancel_during_the_image_build_ends_the_build() {
    let mut world = world("");
    world.build_the_image();
    world.set_state("hold-build");
    world.machine.detaches.store(true, Ordering::SeqCst);

    let ended = world.cancelled_at("run-1", || world.pid("build-pid").is_some());

    assert_eq!(ended.process_outcome, ProcessOutcome::Cancelled, "{ended:?}");
    wait_until_ended(&world.state("build-pid").unwrap());
    assert!(world.state("runs").is_none() && world.state("loads").is_none());
}

// REX-FR-DKBT, REX-FR-SAKF, REX-FR-REAT: a cancel while the result comes back
// ends the push. After an exit of the application, a later turn reads the same
// result. After a cancel by the author, it brings the edits back and starts a
// new session.
#[test]
fn a_cancel_during_the_result_return_keeps_the_result() {
    for exit in [true, false] {
        result_return_is_cancelled(exit);
    }
}

fn result_return_is_cancelled(exit: bool) {
    let world = world("");
    world.machine.detaches.store(true, Ordering::SeqCst);
    let hook = world.bare.path().join("hooks/pre-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let marker = world.machine_dir.path().join("state/push-pid");
    std::fs::write(&hook, format!("#!/bin/sh\necho $$ >'{}'\nsleep 30\n", marker.display()))
        .unwrap();
    let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&hook, executable).unwrap();

    let ended = world.cancelled_at("run-1", || {
        let pushing = world.pid("push-pid").is_some();
        if pushing && exit {
            detach_run("run-1");
        }
        pushing
    });

    assert_eq!(ended.process_outcome, ProcessOutcome::Cancelled, "{ended:?}");
    wait_until_ended(&world.state("push-pid").unwrap());
    assert_eq!(world.ledger.read().sessions.len(), 1);
    assert_eq!(world.ledger.read().sessions[0].collect_pending, !exit);
    assert_eq!(world.note().contains("still on the machine"), !exit, "{}", world.note());

    std::fs::remove_file(hook).unwrap();
    let execution = world.turn("run-1", CancellationToken::new()).expect("the next turn");
    assert_eq!(execution.process_outcome, ProcessOutcome::Completed, "{execution:?}");
    assert!(world.ledger.read().sessions.is_empty());
    match exit {
        true => {
            world.assert_change_arrived();
            assert_eq!(world.state("runs").unwrap(), "run\n", "no second agent");
        }
        false => {
            assert_eq!(world.state("runs").unwrap(), "run\nrun\n");
            let readme = read(&world.harness.workspace(), "README.md").unwrap();
            assert_eq!(readme, "hello\nremote change\nremote change\n");
        }
    }
}

// REX-FR-DKBT, CPV-FR-FAIL: a cancel while the VM is made leaves no VM.
#[test]
fn a_cancel_during_provisioning_leaves_no_vm() {
    let mut world = world("");
    let vm = world.provisioned();
    world.connector.refusals.store(u32::MAX, Ordering::SeqCst);

    let ended = world.cancelled_at("run-1", || !world.connector.targets.lock().unwrap().is_empty());

    assert_eq!(ended.process_outcome, ProcessOutcome::Cancelled, "{ended:?}");
    assert_eq!(*vm.destroyed.lock().unwrap(), ["v1"]);
    assert!(world.ledger.read().machines.is_empty());
    // REX-FR-NIYX: the snapshot went while the VM started.
    let remote = git2::Repository::open_bare(world.bare.path()).unwrap();
    assert_eq!(remote.branches(None).unwrap().count(), 1);
}

// REX-FR-SKRK, REX-FR-ZRCG: a refusal that this computer can see makes no VM.
#[test]
fn a_refusal_on_this_computer_makes_no_vm() {
    let nothing = BTreeMap::new;
    for (image_way, local_image, code, hint) in [
        (ImageWay::Ship, None, ERR_IMAGE_MISSING, "Build way"),
        (ImageWay::Auto(nothing()), None, ERR_IMAGE_MISSING, "Build way"),
        (ImageWay::Build(nothing()), None, ERR_IMAGE_MISSING, "no Dockerfile"),
        // The vendor says that its machine is an `amd64`.
        (ImageWay::Ship, Some("arm64"), ERR_IMAGE_ARCH, "server type with the architecture arm64"),
    ] {
        let mut world = world("");
        let vm = world.provisioned();
        world.local_image = local_image;
        world.image_way = image_way;

        let error = world.failure("run-1");

        assert_eq!(error.code, code, "{error:?}");
        assert!(error.message.contains(hint), "{error:?}");
        assert!(vm.creates.lock().unwrap().is_empty(), "{hint}");
        assert!(world.connector.targets.lock().unwrap().is_empty(), "{hint}");
    }

    let mut world = world("");
    let vm = world.provisioned();
    world.no_git_remote = true;

    let refused = world.turn("run-1", CancellationToken::new());

    assert!(matches!(refused, Err(AgentExecutionError::ProtocolLaunchFailed(_))), "{refused:?}");
    assert!(vm.creates.lock().unwrap().is_empty());
}

// REX-FR-SXUK: a failed build says why.
#[test]
fn a_failed_build_gives_its_cause() {
    let mut world = world("");
    world.build_the_image();
    world.set_state("build-fails");

    let error = world.failure("run-1");

    assert_eq!(error.code, ERR_IMAGE_PREPARE, "{error:?}");
    assert!(error.message.contains("(exit 1)"), "{error:?}");
    assert!(error.message.contains("no space left on device"), "{error:?}");
    assert!(world.state("runs").is_none());
    // The output is for the run only.
    let (log, _) = crate::logging::BUFFER.export_text(&Default::default()).expect("a log");
    assert!(log.contains("remote turn step failed") && !log.contains("no space left"), "{log}");
}

// REX-FR-RCON: the reconnect to a VM that is destroyed here or gone at the
// vendor ends at once, and no session of that VM is recorded again.
#[test]
fn a_destroyed_vm_ends_the_reconnect() {
    for gone_at_the_vendor in [false, true] {
        let mut world = world("send()");
        world.held_vm();
        world.set_state("hold");
        world.machine.cuts.store(u32::MAX, Ordering::SeqCst);

        std::thread::scope(|scope| {
            let turn = scope.spawn(|| world.failure("run-1"));
            let lost = || world.phases.0.lock().unwrap().iter().any(|p| p == "reconnecting");
            until(|| lost() && world.pid("pid").is_some(), || turn.is_finished());
            if gone_at_the_vendor {
                world.connector.refusals.store(u32::MAX, Ordering::SeqCst);
                world.vm.as_ref().unwrap().machines.lock().unwrap().clear();
            } else {
                world
                    .ledger
                    .change(|data| {
                        data.machines.clear();
                        data.sessions.clear();
                    })
                    .unwrap();
            }
            let error = turn.join().unwrap();
            assert_eq!(error.code, ERR_MACHINE_DESTROYED, "{error:?}");
        });

        assert!(world.ledger.read().sessions.is_empty(), "{gone_at_the_vendor}");
        world.set_state("go");
        wait_until_ended(&world.state("pid").unwrap());
    }
}

// REX-FR-RCON: a link that does not come back within the limit fails the turn,
// and its session stays for the next one.
#[test]
fn a_link_that_stays_lost_keeps_the_session() {
    // The host can also ask for an approval that nobody gives (CPV-FR-SBLD).
    for code in [ERR_SSH_UNREACHABLE, ERR_SSH_APPROVAL] {
        a_link_stays_lost(code);
    }
}

fn a_link_stays_lost(code: &'static str) {
    let mut world = world("send()");
    world.reconnect_limit = Duration::from_millis(200);
    world.set_state("hold");
    world.machine.cuts.store(u32::MAX, Ordering::SeqCst);

    std::thread::scope(|scope| {
        let turn = scope.spawn(|| world.failure("run-1"));
        let lost = || world.phases.0.lock().unwrap().iter().any(|p| p == "reconnecting");
        until(|| lost() && world.pid("pid").is_some(), || turn.is_finished());
        *world.connector.refusal.lock().unwrap() = Some(code);
        world.connector.refusals.store(u32::MAX, Ordering::SeqCst);
        let error = turn.join().unwrap();
        assert_eq!(error.code, code, "{error:?}");
    });

    let held = world.ledger.read().sessions;
    assert!(held.len() == 1 && !held[0].kill_pending && !held[0].collect_pending, "{held:?}");
    assert!(world.sessions_on_the_machine().contains("synth-"));
}

// REX-FR-KILL, REX-FR-UHPR, REX-FR-QUIT: a cancel while the application
// connects to the session that an exit left stops that session, and the next
// turn brings its edits back. A second exit leaves the session.
#[test]
fn a_cancel_before_the_attach_stops_the_session() {
    for case in ["connecting", "connected", "review", "exit"] {
        cancelled_before_the_attach(case);
    }
}

fn cancelled_before_the_attach(case: &str) {
    let mut world = world("");
    if case == "review" {
        world.turn_kind = TurnKind::Review;
    }
    world.set_state("hold");
    std::thread::scope(|scope| {
        let cancellation = CancellationToken::new();
        let turn = world.held_turn(scope, "run-1", cancellation.clone());
        detach_run("run-1");
        cancellation.cancel();
        turn.join().unwrap().expect("a cancelled turn");
    });
    let agent = world.state("pid").expect("an agent");

    // The next turn gets no answer at the point where the cancel comes.
    const HOME_QUERY: &str = "chmod 700 \"$HOME/.synthesis\"";
    if case == "connecting" {
        world.connector.slow.store(true, Ordering::SeqCst);
        world.connector.refusals.store(1, Ordering::SeqCst);
    } else {
        *world.machine.unanswered.lock().unwrap() = HOME_QUERY;
    }
    let asked = || match case {
        "connecting" => world.connector.targets.lock().unwrap().len(),
        _ => {
            world.machine.scripts.lock().unwrap().iter().filter(|s| s.contains(HOME_QUERY)).count()
        }
    };
    let before = asked();
    let cancellation = CancellationToken::new();
    let ended = std::thread::scope(|scope| {
        let turn = scope.spawn(|| world.turn("run-1", cancellation.clone()));
        until(|| asked() > before, || turn.is_finished());
        if case == "exit" {
            detach_run("run-1");
        }
        cancellation.cancel();
        world.connector.slow.store(false, Ordering::SeqCst);
        turn.join().unwrap().expect("a cancelled turn is no failure")
    });
    assert_eq!(ended.process_outcome, ProcessOutcome::Cancelled, "{case}: {ended:?}");
    *world.machine.unanswered.lock().unwrap() = "";

    let held = world.ledger.read().sessions;
    let marks: Vec<_> = held.iter().map(|s| (s.kill_pending, s.collect_pending)).collect();
    let expected: &[(bool, bool)] = match case {
        "connecting" => &[(true, true)],
        "connected" => &[(false, true)],
        "review" => &[],
        _ => &[(false, false)],
    };
    assert_eq!(marks, expected, "{case}");
    let told = matches!(case, "connecting" | "connected");
    assert_eq!(world.note().contains("still on the machine"), told, "{case}: {}", world.note());

    if case == "connecting" {
        // With no connection, the timer ends the session.
        let launch = world.launch("run-1");
        let providers = std::slice::from_ref(&launch.provider);
        block_on(crate::compute::commands::tick(&launch.manager, providers));
    }
    if case == "exit" {
        assert!(world.sessions_on_the_machine().contains("synth-"), "{case}");
    } else {
        wait_until_ended(&agent);
    }
    if case == "review" {
        return;
    }

    world.set_state("go");
    let execution = world.turn("run-1", CancellationToken::new()).expect("the next turn");
    assert_eq!(execution.process_outcome, ProcessOutcome::Completed, "{case}: {execution:?}");
    // A new agent starts from the edits of the stopped one.
    let agents = if case == "exit" { 1 } else { 2 };
    assert_eq!(world.state("runs").unwrap(), "run\n".repeat(agents), "{case}");
    let edits = read(&world.harness.workspace(), "partial.txt").unwrap();
    assert_eq!(edits, "partial\n".repeat(agents), "{case}");
    assert!(world.ledger.read().sessions.is_empty(), "{case}");
}

// REX-FR-LKAA: the end of a stream removes its folder on the host, also where
// the host answers only on a later try.
#[test]
fn the_end_of_a_stream_removes_its_folder_on_the_host() {
    let world = world("");
    world.turn("run-1", CancellationToken::new()).expect("the turn runs");
    let folder = PathBuf::from(&world.ledger.read().folders[0].path);
    assert!(folder.is_dir());
    let launch = world.launch("run-1");
    let providers = std::slice::from_ref(&launch.provider);

    world.connector.refusals.store(1, Ordering::SeqCst);
    block_on(launch.manager.end_host_folders(providers, PROJECT_KEY, "stream-1"));
    assert!(folder.is_dir() && world.ledger.read().folders[0].ended);

    block_on(crate::compute::commands::tick(&launch.manager, providers));
    assert!(!folder.exists() && world.ledger.read().folders.is_empty());
}

// REX-FR-MRCX: the image goes while the machine clones. A failed image ends a
// clone that hangs, and it is the cause that the author reads.
#[test]
fn a_failed_image_ends_the_clone_beside_it() {
    let world = world("");
    world.set_state("load-fails");
    *world.machine.unanswered.lock().unwrap() = "checkout -q -f -B synthesis-turn";

    let error = world.failure("run-1");

    assert_eq!(error.code, ERR_IMAGE_PREPARE, "{error:?}");
    assert!(error.message.contains("unexpected EOF"), "{error:?}");
}
