//! The executor of each run (`../../../../specifications/core/EXP-executor-pool.md`).

use std::sync::Arc;

use tauri::Listener as _;

use super::*;
use crate::compute::ledger::{Ledger, SessionRecord};
use crate::compute::manager::ComputeManager;
use crate::compute::{
    ComputeError, ERR_CANCELLED, ERR_EDITS_LEFT, ERR_IMAGE_MISSING, ERR_SSH_UNREACHABLE,
};
use crate::graduation::executors::{
    next_of, note_outcome, ExecutorKind, ExecutorState, Next, ERR_EXECUTOR_FULL,
    ERR_EXECUTOR_NOT_ELIGIBLE,
};
use crate::project_settings::executor_pool::{write_executor_pool_to, ExecutorPool, PoolMember};
use crate::project_settings::GraduationConcurrency;

/// A project whose loop starts nothing by itself, with a wide limit, one run at
/// a time on `box`, and `max_here` on this machine.
fn fleet(max_here: Option<u32>) -> (Fixture, Arc<Ledger>) {
    let fx = super::scheduler::quiet_fixture();
    super::scheduler::set_limit(&fx, GraduationConcurrency::Unlimited);
    let ledger = Arc::new(Ledger::in_memory());
    fx.compute(ledger.clone());
    let here = PoolMember { provider_id: None, max_runs: max_here };
    pool(&fx, vec![PoolMember::provider("box"), here]);
    (fx, ledger)
}

fn pool(fx: &Fixture, executors: Vec<PoolMember>) {
    let pool = ExecutorPool { executors, ..Default::default() };
    write_executor_pool_to(&fx.project_fs(), &pool).expect("a pool");
}

fn manager(fx: &Fixture) -> Arc<ComputeManager> {
    crate::compute::commands::manager(&fx.app).expect("a manager")
}

fn executor_of(fx: &Fixture, run: &GraduationRun) -> Option<String> {
    fx.reload(&run.id).executor.map(|executor| executor.id.unwrap_or("here".to_string()))
}

/// The run stops because its executor failed with `code`.
fn stop(fx: &Fixture, run: &GraduationRun, code: &'static str) -> GraduationRun {
    let failure = ComputeError::new(code, "It failed.");
    note_outcome(&fx.app, &fx.project_key(), &run.queue_key(), &run.id, Some(&failure));
    fx.app.state::<GraduationState>().release(&run.queue_key());
    rest(fx, run, GraduationInterruptionReason::RemoteFailed)
}

fn rest(fx: &Fixture, run: &GraduationRun, reason: GraduationInterruptionReason) -> GraduationRun {
    let mut stored = fx.reload(&run.id);
    stored.dispatched = true;
    crate::graduation::interrupt(&fx.app, &mut stored, reason, "It stopped.").expect("a rest");
    stored
}

// EXP-FR-PLAC, EXP-FR-CAPA, EXP-FR-WAIT, EXP-FR-PREF, EXP-FR-RUNV, EXP-FR-PROJ,
// EXP-FR-EVNT, GRD-FR-XCTR, GRD-FR-WXEC: runs fill the pool in its order, a run with no executor waits,
// and the next run of a stream comes back to the executor of the stream.
#[test]
fn runs_fill_the_pool_in_its_order() {
    let (fx, _) = fleet(Some(1));
    let (a, b, c) = (fx.stream("a"), fx.stream("b"), fx.stream("c"));
    let a1 = fx.enqueue_for(&a, "a1", "d1");
    let b1 = fx.enqueue_for(&b, "b1", "d2");
    let c1 = fx.enqueue_for(&c, "c1", "d3");

    let changes = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counted = changes.clone();
    fx.app.listen_any("compute-changed", move |_| {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });

    super::scheduler::set_limit(&fx, GraduationConcurrency::limited(1));
    assert_eq!(super::scheduler::pass(&fx), vec![a1.id.clone()], "the limit of the project");
    super::scheduler::set_limit(&fx, GraduationConcurrency::Unlimited);
    assert_eq!(super::scheduler::pass(&fx), vec![b1.id.clone()]);
    assert_eq!(changes.load(std::sync::atomic::Ordering::SeqCst), 2, "one for each placement");
    assert_eq!(executor_of(&fx, &a1).as_deref(), Some("box"));
    assert_eq!(executor_of(&fx, &b1).as_deref(), Some("here"));
    assert_eq!(executor_of(&fx, &c1), None);
    let capacity = crate::graduation::graduation_capacity_of(&fx.app);
    assert!(capacity.executors_full && capacity.waiting_for_slot.is_empty());
    assert_eq!(capacity.waiting_for_executor, vec![c1.id.clone()]);

    super::scheduler::finish(&fx, &b1);
    let b2 = fx.enqueue_for(&b, "b2", "d4");
    super::scheduler::finish(&fx, &a1);
    // `box` is first in the order and free, and stream b stays here.
    assert_eq!(super::scheduler::pass(&fx), vec![c1.id.clone(), b2.id.clone()]);
    assert_eq!(executor_of(&fx, &c1).as_deref(), Some("box"));
    assert_eq!(executor_of(&fx, &b2).as_deref(), Some("here"));
    assert!(crate::graduation::graduation_capacity_of(&fx.app).executors_full);
}

// EXP-FR-NEXT, EXP-FR-BACK, EXP-FR-STAY, EXP-FR-AUTH, REX-FR-RCON: what a run
// does after its executor failed.
#[test]
fn a_run_goes_on_by_itself_only_where_nothing_is_lost() {
    // The code, whether the machine holds a result, whether another executor
    // has room, and what comes next, with the executor then.
    for (code, unread, room, next, executor) in [
        (ERR_SSH_UNREACHABLE, false, true, Next::Continue, "here"),
        (ERR_IMAGE_MISSING, false, true, Next::Continue, "here"),
        (ERR_SSH_UNREACHABLE, true, true, Next::Rest, "box"),
        (ERR_SSH_UNREACHABLE, false, false, Next::Rest, "box"),
        (ERR_IMAGE_MISSING, false, false, Next::Rest, "box"),
        // Only the author goes on without the edits.
        (ERR_EDITS_LEFT, false, true, Next::Rest, "box"),
        (ERR_CANCELLED, false, true, Next::Rest, "box"),
    ] {
        let (fx, ledger) = fleet(Some(1));
        let (a, b) = (fx.stream("a"), fx.stream("b"));
        let run = fx.enqueue_for(&a, "a1", "d1");
        if !room {
            fx.enqueue_for(&b, "b1", "d2");
        }
        super::scheduler::pass(&fx);
        if unread {
            let session = SessionRecord {
                project_key: fx.project_key(),
                run_id: run.id.clone(),
                provider_id: "box".to_string(),
                session: "synth-1".to_string(),
                started: true,
                work: true,
                ..Default::default()
            };
            ledger.put_session(session).expect("a session");
        }
        let stopped = stop(&fx, &run, code);

        let case = format!("{code} unread={unread} room={room}");
        assert_eq!(next_of(&fx.app, &stopped), next, "{case}");
        let placed = ledger.placement(&fx.project_key(), &run.queue_key()).expect("a placement");
        assert_eq!(placed.provider_id.as_deref().unwrap_or("here"), executor, "{case}");

        // EXP-FR-DOWN: the machine answers again.
        manager(&fx).aside.forget_provider("box");
        let answered = next == Next::Rest && code == ERR_SSH_UNREACHABLE;
        if answered {
            assert_eq!(next_of(&fx.app, &stopped), Next::Continue, "{case}: it answers");
            let paused = rest(&fx, &run, GraduationInterruptionReason::AuthorPause);
            assert_eq!(next_of(&fx.app, &paused), Next::Rest, "{case}: the author paused it");
        }
    }
}

// EXP-FR-BACK, GRD-FR-RMRS: a run that waited for its executor continues at the
// first read of the queue after a start.
#[test]
fn a_waiting_run_continues_after_a_start() {
    let (fx, _) = fleet(Some(1));
    let stream = fx.stream("a");
    let run = fx.enqueue_for(&stream, "a1", "d1");
    super::scheduler::pass(&fx);
    pool(&fx, vec![PoolMember::provider("box")]);
    stop(&fx, &run, ERR_SSH_UNREACHABLE);
    // A start keeps the ledger and forgets what is set aside.
    manager(&fx).aside.forget_provider("box");
    fx.app.state::<GraduationState>().relaunch_for_test();

    crate::graduation::list_graduation_queue(fx.app.clone(), Default::default()).expect("a queue");

    super::remote::within_the_deadline(
        || fx.reload(&run.id).state == GraduationRunState::Queued,
        "the run still waits",
    );
}

// EXP-FR-MOVE, EXP-FR-LOAD: the author moves a run that rests to an executor
// that can take it, and the pool shows the use and the state of each one.
#[test]
fn the_author_moves_a_run_that_rests() {
    let (fx, ledger) = fleet(Some(1));
    pool(
        &fx,
        vec![
            PoolMember::provider("box"),
            PoolMember { provider_id: None, max_runs: Some(1) },
            PoolMember::provider("gone"),
        ],
    );
    let (a, b) = (fx.stream("a"), fx.stream("b"));
    let run = fx.enqueue_for(&a, "a1", "d1");
    let other = fx.enqueue_for(&b, "b1", "d2");
    super::scheduler::pass(&fx);
    let shift = |to: Option<&str>| {
        let to = to.map(str::to_string);
        crate::graduation::move_graduation_run(
            fx.app.clone(),
            run.id.clone(),
            to,
            Default::default(),
        )
    };
    let code = |answer: Result<GraduationRun, String>| {
        answer.map(|run| run.state).map_err(|e| e.split(':').next().unwrap_or_default().to_string())
    };
    assert_eq!(code(shift(None)), Err(ERR_RUN_STATE_NOT_PERMITTED.to_string()), "not dispatched");
    stop(&fx, &run, ERR_SSH_UNREACHABLE);

    let view = crate::graduation::load_executor_pool(
        fx.app.clone(),
        fx.app.state::<crate::project::ProjectState>().into(),
    )
    .expect("the pool");
    let seen: Vec<_> = view
        .executors
        .iter()
        .map(|e| (e.kind, e.in_use, e.max_runs, e.state, e.message.is_some()))
        .collect();
    assert_eq!(
        seen,
        [
            (ExecutorKind::SshHost, 1, Some(1), ExecutorState::NoAnswer, true),
            (ExecutorKind::ThisMachine, 1, Some(1), ExecutorState::Full, false),
            (ExecutorKind::SshHost, 0, None, ExecutorState::NotEligible, true),
        ]
    );
    assert_eq!(view.available.iter().map(|p| &p.record.id).collect::<Vec<_>>(), ["cloud"]);

    assert_eq!(code(shift(None)), Err(ERR_EXECUTOR_FULL.to_string()));
    for id in ["gone", "cloud"] {
        assert_eq!(code(shift(Some(id))), Err(ERR_EXECUTOR_NOT_ELIGIBLE.to_string()), "{id}");
    }
    super::scheduler::finish(&fx, &other);
    assert_eq!(code(shift(None)), Ok(GraduationRunState::Queued), "it continues at once");
    let placed = ledger.placement(&fx.project_key(), &run.queue_key()).expect("a placement");
    assert_eq!((placed.provider_id, placed.stopped), (None, None));
}
