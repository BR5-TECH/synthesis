//! The executor of each run (`../../../../specifications/core/EXP-executor-pool.md`).

use std::sync::Arc;

use tauri::Listener as _;

use super::*;
use crate::compute::ledger::{Ledger, MachineRecord, Placement, SessionRecord};
use crate::compute::manager::ComputeManager;
use crate::compute::{
    ComputeError, ERR_EDITS_LEFT, ERR_IMAGE_MISSING, ERR_PROVIDER_MISSING, ERR_SPEND,
    ERR_SSH_APPROVAL, ERR_SSH_UNREACHABLE,
};
use crate::graduation::executors::{
    next_of, note_outcome, place, ExecutorKind, ExecutorState, Next, ERR_EXECUTOR_FULL,
    ERR_EXECUTOR_NOT_ELIGIBLE,
};
use crate::graduation::PrSummaryMode;
use crate::project_settings::executor_pool::{
    load_executor_pool_from, write_executor_pool_to, ExecutorPool, PoolMember,
};
use crate::project_settings::GraduationConcurrency;

/// A project whose loop starts nothing by itself, with a wide limit, one run at
/// a time on `box`, and one on this machine.
fn fleet() -> (Fixture, Arc<Ledger>) {
    let fx = super::scheduler::quiet_fixture();
    super::scheduler::set_limit(&fx, GraduationConcurrency::Unlimited);
    let ledger = Arc::new(Ledger::in_memory());
    fx.compute(ledger.clone());
    let here = PoolMember { provider_id: None, max_runs: Some(1) };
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
    let (fx, _) = fleet();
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
    let limited = crate::graduation::graduation_capacity_of(&fx.app);
    assert_eq!((limited.waiting_for_slot.len(), limited.waiting_for_executor.len()), (2, 0));
    super::scheduler::set_limit(&fx, GraduationConcurrency::Unlimited);
    assert_eq!(super::scheduler::pass(&fx), vec![b1.id.clone()]);
    assert!(changes.load(std::sync::atomic::Ordering::SeqCst) >= 2, "each placement");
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
        // REX-FR-RCON: the host asks for an approval, and the turn is there still.
        (ERR_SSH_APPROVAL, true, true, Next::Rest, "box"),
        // Only the author goes on without the edits.
        (ERR_EDITS_LEFT, false, true, Next::Rest, "box"),
    ] {
        let (fx, ledger) = fleet();
        let (a, b) = (fx.stream("a"), fx.stream("b"));
        let run = fx.enqueue_for(&a, "a1", "d1");
        let other = (!room).then(|| fx.enqueue_for(&b, "b1", "d2"));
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
        assert_eq!(next_of(&fx.app, &stopped.id), next, "{case}");
        let placed = ledger.placement(&fx.project_key(), &run.queue_key()).expect("a placement");
        assert_eq!(placed.provider_id.as_deref().unwrap_or("here"), executor, "{case}");

        // EXP-FR-STAY: another executor has room now.
        if let Some(other) = other.filter(|_| code == ERR_IMAGE_MISSING) {
            super::scheduler::finish(&fx, &other);
            assert_eq!(next_of(&fx.app, &stopped.id), Next::Continue, "{case}: room again");
        }

        // EXP-FR-HFLB: a save of the pool corrects nothing.
        if code == ERR_SSH_APPROVAL {
            manager(&fx).aside.forget_refusals(&fx.project_key());
            assert_eq!(next_of(&fx.app, &stopped.id), Next::Rest, "{case}: the pool is saved");
        }

        // EXP-FR-DOWN: the machine answers again, or the author corrected it.
        manager(&fx).aside.correct("box", None);
        let answered = next == Next::Rest && code == ERR_SSH_UNREACHABLE;
        if answered {
            assert_eq!(next_of(&fx.app, &stopped.id), Next::Continue, "{case}: it answers");
            let paused = rest(&fx, &run, GraduationInterruptionReason::AuthorPause);
            assert_eq!(next_of(&fx.app, &paused.id), Next::Rest, "{case}: the author paused it");
        } else if next == Next::Rest {
            // EXP-FR-OVDN: also where the edits of the run are still there.
            // The run with a missing image has another executor by now.
            let expected = if code == ERR_SSH_APPROVAL { Next::Continue } else { Next::Rest };
            assert_eq!(next_of(&fx.app, &stopped.id), expected, "{case}: corrected");
        }
    }
}

// EXP-FR-MANY: a run that stops again and again rests for the author, also
// where its executor answers between the stops.
#[test]
fn a_run_that_stops_five_times_rests_for_the_author() {
    let (fx, ledger) = fleet();
    pool(&fx, vec![PoolMember::provider("box")]);
    let run = fx.enqueue_for(&fx.stream("a"), "a1", "d1");
    super::scheduler::pass(&fx);

    for stops in 1..=5 {
        let stopped = stop(&fx, &run, ERR_SSH_UNREACHABLE);
        manager(&fx).aside.correct("box", None);
        let next = if stops < 5 { Next::Continue } else { Next::Rest };
        assert_eq!(next_of(&fx.app, &stopped.id), next, "stop {stops}");
    }

    // The author continues it, so the count starts again.
    crate::graduation::continue_graduation_run(fx.app.clone(), run.id.clone(), Default::default())
        .expect("continued");
    super::scheduler::pass(&fx);
    let placed = ledger.placement(&fx.project_key(), &run.queue_key()).expect("a placement");
    assert_eq!(placed.stopped, None);
}

// EXP-FR-ASID, EXP-FR-NEXT, EXP-FR-KEEP: the outcome of a real dispatch reaches
// the pool, and the end of the loop gives the run its next executor.
#[test]
fn a_failed_dispatch_moves_the_run_to_the_next_executor() {
    let (fx, ledger) = fleet();
    fx.allow_execution();
    fx.app.manage(crate::graduation::driver::drive::SpawnTripwire::default());
    let run = fx.enqueue_for(&fx.stream("a"), "a1", "d1");
    // The provider of the placement is gone from the settings.
    ledger
        .place(Placement {
            project_key: fx.project_key(),
            queue_key: run.queue_key(),
            provider_id: Some("gone".to_string()),
            stopped: None,
        })
        .expect("a placement");
    pool(&fx, vec![PoolMember::provider("gone"), PoolMember::default()]);
    fx.app.state::<GraduationState>().set_loop_enabled(true);

    crate::graduation::driver::drive::drive_for_test(
        &fx.app,
        &run.id,
        &run.queue_key(),
        Arc::new(crate::graduation::driver::seams::ProjectAgents),
    );

    let placed = ledger.placement(&fx.project_key(), &run.queue_key()).expect("a placement");
    assert_eq!(placed.provider_id, None, "{:?}", fx.reload(&run.id).interruption);
    super::remote::within_the_deadline(
        || fx.reload(&run.id).state == GraduationRunState::Queued,
        "the run did not continue",
    );
}

// EXP-FR-SAVE, EXP-FR-EDIT, EXP-FR-REFS: a refused save stores nothing, and a
// save ends a refusal and leaves a run on the executor that left the pool.
#[test]
fn a_save_of_the_pool_moves_no_run() {
    let (fx, ledger) = fleet();
    let run = fx.enqueue_for(&fx.stream("a"), "a1", "d1");
    super::scheduler::pass(&fx);
    let stopped = stop(&fx, &run, ERR_IMAGE_MISSING);
    let save = |executors: Vec<PoolMember>| {
        crate::graduation::save_executor_pool(
            ExecutorPool { executors, ..Default::default() },
            fx.app.clone(),
            fx.app.state::<crate::project::ProjectState>().into(),
        )
    };

    let refused = save(vec![PoolMember::provider("elsewhere")]).expect_err("refused");
    assert!(refused.starts_with("provider_missing"), "{refused}");
    assert_eq!(load_executor_pool_from(&fx.project_fs()).executors.len(), 2);
    assert!(manager(&fx).aside.of("box", &fx.project_key()).is_some());

    save(vec![PoolMember::provider("cloud")]).expect("saved");
    assert_eq!(manager(&fx).aside.of("box", &fx.project_key()), None);
    let kept = ledger.placement(&fx.project_key(), &stopped.queue_key()).expect("a placement");
    assert_eq!(kept.provider_id.as_deref(), Some("box"));
}

// EXP-FR-HERE, EXP-FR-WAIT, EXP-FR-USED: a PR summary run and a drift run need no executor, and
// a VM that no run uses counts for its provider.
#[test]
fn only_a_run_of_work_needs_room_in_the_pool() {
    let (fx, ledger) = fleet();
    pool(&fx, vec![PoolMember::provider("cloud")]);
    let vm = |id: &str| MachineRecord {
        id: id.to_string(),
        provider_id: "cloud".to_string(),
        project_key: "/another/project".to_string(),
        stream_key: id.to_string(),
        ..Default::default()
    };
    ledger.change(|data| data.machines.extend([vm("vm-1"), vm("vm-2")])).expect("two VMs");
    let run = fx.enqueue_for(&fx.stream("a"), "a1", "d1");
    let summary = super::pr_summary_turn::pr_summary_run("topic", PrSummaryMode::Diff);

    assert!(place(&fx.app, &run).is_none());
    assert!(place(&fx.app, &summary).is_some());
    let drift = crate::graduation::new_drift_run(&fx.app, "dc1", "Q").expect("a drift run");
    assert!(place(&fx.app, &drift).is_some());
    assert_eq!(ledger.read().placements, []);

    ledger.change(|data| data.machines.pop()).expect("one VM ended");
    assert!(place(&fx.app, &run).is_some());
}

// EXP-FR-BACK, GRD-FR-RMRS: a run that waited for its executor continues at the
// first read of the queue after a start.
#[test]
fn a_waiting_run_continues_after_a_start() {
    let (fx, _) = fleet();
    let stream = fx.stream("a");
    let run = fx.enqueue_for(&stream, "a1", "d1");
    super::scheduler::pass(&fx);
    pool(&fx, vec![PoolMember::provider("box")]);
    stop(&fx, &run, ERR_SSH_UNREACHABLE);
    // A start keeps the ledger and forgets what is set aside.
    manager(&fx).aside.correct("box", None);
    fx.app.state::<GraduationState>().relaunch_for_test();
    crate::graduation::executors::forget_shown_for_test();
    assert_eq!(executor_of(&fx, &run).as_deref(), Some("box"), "the record holds it");

    crate::graduation::list_graduation_queue(fx.app.clone(), Default::default()).expect("a queue");

    super::remote::within_the_deadline(
        || fx.reload(&run.id).state == GraduationRunState::Queued,
        "the run still waits",
    );
}

// EXP-FR-MOVE, EXP-FR-LOAD, CLH-FR-EHCZ: the author moves a run that rests to an executor
// that can take it, and the pool shows the use and the state of each one.
#[test]
fn the_author_moves_a_run_that_rests() {
    let (fx, ledger) = fleet();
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
    let seen: Vec<_> =
        view.executors.iter().map(|e| (e.kind, e.in_use, e.max_runs, e.state, e.code)).collect();
    assert_eq!(
        seen,
        [
            (ExecutorKind::SshHost, 1, Some(1), ExecutorState::NoAnswer, Some(ERR_SSH_UNREACHABLE)),
            (ExecutorKind::ThisMachine, 1, Some(1), ExecutorState::Full, None),
            (
                ExecutorKind::SshHost,
                0,
                None,
                ExecutorState::NotEligible,
                Some(ERR_PROVIDER_MISSING)
            ),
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

// EXP-FR-OVDN, CPV-FR-SPND: the act of the author that ends a refusal is a
// correction, and not only a change of the record.
#[tokio::test]
async fn a_confirmed_price_corrects_the_executor() {
    let (fx, _) = fleet();
    let manager = manager(&fx);
    let settings = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
    let provider = manager.registry.get(&settings, "cloud").expect("a provider");
    let refusal = ComputeError::new(ERR_SPEND, "Not confirmed.");
    manager.aside.note(&provider, &fx.project_key(), &refusal, 1, 0);
    let price = crate::compute::provider::PriceQuote { hourly: 0.01, currency: "EUR".into() };
    crate::compute::commands::confirm_compute_spend(
        "cloud".to_string(),
        price,
        fx.app.clone(),
        fx.app.state(),
    )
    .await
    .expect("confirmed");
    assert!(manager.aside.is_corrected("cloud", &fx.project_key()));
}
