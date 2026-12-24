//! The edits of a remote turn that did not complete: how they come back, and
//! what the author hears where they cannot.

use super::*;
use crate::compute::{ERR_MACHINE_DESTROYED, ERR_SSH_UNREACHABLE};
use crate::git_exchange::{delete_exchange_branch, exchange_branch};
use crate::tools::agent_exec::remote::{after_pushes, mark_discarded};

impl World {
    /// A turn that is cancelled while the machine does not answer the end of
    /// its session, so that its edits stay there.
    fn leave_edits_on_the_machine(&self) {
        self.set_state("hold");
        std::thread::scope(|scope| {
            let cancellation = CancellationToken::new();
            let turn = self.held_turn(scope, "run-1", cancellation.clone());
            cancellation.cancel();
            turn.join().unwrap().expect("a cancelled turn");
        });
        let held = self.ledger.read().sessions;
        assert!(held[0].collect_pending, "{held:?}");
        assert!(self.note().contains("still on the machine"), "{}", self.note());
        std::fs::remove_file(self.machine_dir.path().join("state/hold")).unwrap();
    }

    fn partial_edits(&self) -> Option<String> {
        read(&self.harness.workspace(), "partial.txt")
    }
}

// REX-FR-UHPR: the edits of a turn that did not complete come back, as the
// edits of a local turn stay, and the turn keeps its own outcome.
#[test]
fn the_edits_of_an_unfinished_turn_come_back() {
    for (knob, outcome) in
        [("exit-code", ProcessOutcome::NonZeroExit), ("reply", ProcessOutcome::Completed)]
    {
        let world = world("");
        let failure = claude_stdout(&envelope_json("failure"));
        match knob {
            "reply" => {
                std::fs::write(world.machine_dir.path().join("state/reply"), failure).unwrap()
            }
            knob => world.set_state(knob),
        }

        let execution = world.turn("run-1", CancellationToken::new()).expect(knob);

        assert_eq!(execution.process_outcome, outcome, "{knob}: {execution:?}");
        assert_eq!(world.partial_edits().as_deref(), Some("partial\n"), "{knob}");
        assert!(world.ledger.read().sessions.is_empty(), "{knob}");
    }
}

// REX-FR-UHPR: a session that stopped with no result gives its edits back.
#[test]
fn a_session_that_is_gone_gives_its_edits_back() {
    let world = world("");
    world.set_state("hold");

    std::thread::scope(|scope| {
        let turn = world.held_turn(scope, "run-1", CancellationToken::new());
        let killed = std::process::Command::new("tmux")
            .arg("kill-server")
            .env("TMUX", "")
            .env("TMUX_TMPDIR", world.machine_dir.path())
            .status()
            .unwrap();
        assert!(killed.success());
        turn.join().unwrap().expect("an outcome");
    });

    assert_eq!(world.partial_edits().as_deref(), Some("partial\n"));
    assert!(world.ledger.read().sessions.is_empty());
}

// REX-FR-UHPR: a turn whose kind changes no file leaves nothing for the next
// turn to apply, also where the machine missed its cancel.
#[test]
fn a_missed_cancel_of_a_review_leaves_no_edits() {
    let mut world = world("pkill -TERM");
    world.turn_kind = TurnKind::Review;
    world.set_state("hold");
    std::thread::scope(|scope| {
        let cancellation = CancellationToken::new();
        let turn = world.held_turn(scope, "run-1", cancellation.clone());
        cancellation.cancel();
        turn.join().unwrap().expect("a cancelled turn");
    });
    let held = world.ledger.read().sessions;
    assert!(held[0].kill_pending && !held[0].collect_pending, "{held:?}");

    world.turn_kind = TurnKind::Work;
    world.set_state("go");
    world.turn("run-1", CancellationToken::new()).expect("the next turn");

    assert_eq!(world.partial_edits().as_deref(), Some("partial\n"));
}

// REX-FR-PVYF: edits that do not come back stop two turns, each says what is
// next, and the third turn goes on without them.
#[test]
fn edits_that_do_not_come_back_stop_two_turns() {
    let world = world("pkill -TERM");
    world.leave_edits_on_the_machine();
    // The remote refuses the three returns of the edits, and no later push.
    let hook = world.bare.path().join("hooks/pre-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let count = world.machine_dir.path().join("state/pushes");
    let script = format!(
        "#!/bin/sh\nn=$(cat '{0}' 2>/dev/null || echo 0)\necho $((n+1)) >'{0}'\n[ $n -ge 3 ]\n",
        count.display()
    );
    std::fs::write(&hook, script).unwrap();
    let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&hook, executable).unwrap();

    for next in ["try again", "without them"] {
        let error = world.failure("run-1");
        assert_eq!(error.code, ERR_SSH_UNREACHABLE, "{error:?}");
        assert!(error.message.contains(next) && error.message.contains("push"), "{error:?}");
    }
    world.turn("run-1", CancellationToken::new()).expect("goes on without them");

    assert_eq!(world.partial_edits().as_deref(), Some("partial\n"), "of the new agent alone");
    let left = world.ledger.read().sessions;
    assert!(left.len() == 1 && left[0].kill_pending && !left[0].collect_pending, "{left:?}");
}

// REX-FR-PUSH: a change set that cannot apply is told with its branch, one
// time, the work of the author stays, and the turn folder goes.
#[test]
fn a_change_that_cannot_apply_is_told_one_time() {
    for case in ["completed", "cancelled", "earlier"] {
        let world = world(if case == "earlier" { "pkill -TERM" } else { "" });
        let own = || write(&world.harness.workspace(), "partial.txt", "the author\n");

        if case == "earlier" {
            world.leave_edits_on_the_machine();
            own();
            let error = world.failure("run-1");
            assert!(error.message.contains("cannot apply"), "{error:?}");
            assert!(error.message.contains("on the branch "), "{error:?}");
        } else {
            world.set_state("hold");
            std::thread::scope(|scope| {
                let cancellation = CancellationToken::new();
                let turn = world.held_turn(scope, "run-1", cancellation.clone());
                own();
                match case {
                    "cancelled" => cancellation.cancel(),
                    _ => world.set_state("go"),
                }
                let ended = turn.join().unwrap();
                assert_eq!(ended.is_ok(), case == "cancelled", "{case}: {ended:?}");
            });
            let note = world.note();
            assert!(note.contains("cannot apply") && note.contains("on the branch "), "{note}");
        }

        assert_eq!(world.partial_edits().as_deref(), Some("the author\n"), "{case}");
        assert!(world.ledger.read().sessions.is_empty(), "{case}");
        assert_eq!(world.turn_folders(), 0, "{case}");
    }
}

// REX-FR-KILL, GRD-FR-LCWE: a discarded run brings nothing back, also where
// its edits are on the way, and its exchange branch is gone after a push that
// was in progress.
#[test]
fn a_discarded_run_brings_nothing_back() {
    for (run_id, during_the_push) in [("run-discarded", false), ("run-discarded-push", true)] {
        let world = world("");
        world.set_state("hold");
        let state = world.machine_dir.path().join("state");
        let (pushing, go) = (state.join("pushing"), state.join("push-go"));
        let delete = || {
            after_pushes(run_id, || {
                let work = world.harness.workspace();
                let buffer = &crate::logging::BUFFER;
                delete_exchange_branch(&Silent, buffer, &world.git_remote(), &work, run_id)
            })
        };

        std::thread::scope(|scope| {
            let cancellation = CancellationToken::new();
            let turn = world.held_turn(scope, run_id, cancellation.clone());
            if during_the_push {
                // The push of the edits of a cancelled turn waits for `go`.
                let hook = world.bare.path().join("hooks/pre-receive");
                std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
                let script = format!(
                    "#!/bin/sh\n: >'{}'\nwhile [ ! -f '{}' ]; do sleep 0.1; done\n",
                    pushing.display(),
                    go.display()
                );
                std::fs::write(&hook, script).unwrap();
                let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
                std::fs::set_permissions(&hook, executable).unwrap();
                cancellation.cancel();
                while !pushing.exists() {
                    assert!(!turn.is_finished(), "the turn ended before its push");
                    std::thread::sleep(Duration::from_millis(20));
                }
                mark_discarded(run_id);
                let deleted = scope.spawn(delete);
                // The delete waits for the push. This pause only gives a delete
                // that does not wait the time to end.
                std::thread::sleep(Duration::from_millis(300));
                assert!(!deleted.is_finished(), "the delete did not wait for the push");
                std::fs::write(&go, "").unwrap();
                assert_eq!(deleted.join().unwrap(), Ok(true));
            } else {
                mark_discarded(run_id);
                cancellation.cancel();
                assert_eq!(delete(), Ok(true));
            }
            let ended = turn.join().unwrap().expect("a cancelled turn");
            assert_eq!(ended.process_outcome, ProcessOutcome::Cancelled);
        });

        let work = world.harness.workspace();
        assert_eq!(world.partial_edits(), None, "{run_id}");
        assert_eq!(read(&work, "README.md").unwrap(), "hello\n", "{run_id}");
        assert_eq!(read(&work, ".synthesis-checks/report.md"), None, "{run_id}");
        let bare = git2::Repository::open_bare(world.bare.path()).unwrap();
        let branch = format!("refs/heads/{}", exchange_branch(run_id));
        assert!(bare.find_reference(&branch).is_err(), "{run_id}: the branch stays");
        assert!(world.ledger.read().sessions.is_empty(), "{run_id}");
        assert!(world.sessions_on_the_machine().is_empty(), "{run_id}");
        assert_eq!(world.turn_folders(), 0, "{run_id}");
    }
}

// REX-FR-UREN: edits that are lost with their VM are told one time, and before
// a new VM is made.
#[test]
fn edits_that_are_lost_with_the_vm_are_told() {
    for destroyed_here in [true, false] {
        let mut world = world("pkill -TERM");
        world.held_vm();
        world.leave_edits_on_the_machine();
        let vm = world.vm.clone().expect("a provisioned provider");
        let launch = world.launch("run-1");
        match destroyed_here {
            true => {
                let adapter = vm.clone() as Arc<dyn ComputeProvider>;
                block_on(launch.manager.destroy(HELD_VM, adapter)).expect("destroyed");
                // The timer does not forget what the author did not hear.
                let providers = std::slice::from_ref(&launch.provider);
                block_on(crate::compute::commands::tick(&launch.manager, providers));
            }
            false => vm.machines.lock().unwrap().clear(),
        }

        let error = world.failure("run-1");

        assert_eq!(error.code, ERR_MACHINE_DESTROYED, "{destroyed_here}: {error:?}");
        assert!(error.message.contains("lost"), "{error:?}");
        assert!(world.ledger.read().sessions.is_empty(), "{destroyed_here}");
        assert!(vm.creates.lock().unwrap().is_empty(), "{destroyed_here}");
    }
}

// REX-FR-CJSE: a run that moved away from a machine brings its edits back from
// there. Where the machine does not answer, the author hears it one time, and
// the next turn goes on without them.
#[test]
fn a_run_that_moved_brings_its_edits_from_the_old_machine() {
    for answers in [true, false] {
        let mut world = world("pkill -TERM");
        world.leave_edits_on_the_machine();
        world.local = true;

        if !answers {
            world.connector.refusals.store(1, Ordering::SeqCst);
            let error = world.failure("run-1");
            assert_eq!(error.code, ERR_SSH_UNREACHABLE, "{error:?}");
            assert!(error.message.contains("another machine"), "{error:?}");
            world.connector.refusals.store(1, Ordering::SeqCst);
        }
        world.turn("run-1", CancellationToken::new()).expect("the turn runs here");

        assert_eq!(world.partial_edits().is_some(), answers);
        let left = world.ledger.read().sessions;
        match answers {
            true => assert!(left.is_empty(), "{left:?}"),
            false => assert!(left[0].kill_pending && !left[0].collect_pending, "{left:?}"),
        }
    }
}
