//! The steering log stays true to the record and to its turn
//! (`RST-run-steering.md` RST-FR-MWAE, RST-FR-VYNG, RST-FR-TIYN, RST-FR-WQFY,
//! RST-FR-KCPL; `GXD-graduation-execution.md` GXD-FR-LTVQ): a command whose
//! save fails records nothing, and a dispatch that a later one replaced
//! changes nothing of the later turn.

use futures_util::FutureExt;
use tauri::Listener;

use super::live_permissions::protocol_run;
use super::permission_lifecycle::{permission_ask, Hook, HookDispatch};
use super::steering_log::{steer, withdraw};
use super::*;
use crate::implementation_agents::SteeringMode;

/// The steering events, as (entry id, state).
fn steering_events(fx: &Fixture) -> Arc<Mutex<Vec<(String, String)>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    fx.app.listen(GRADUATION_STEERING_CHANGED, move |event| {
        let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
        let field = |name: &str| payload[name].as_str().unwrap_or_default().to_string();
        sink.lock().unwrap().push((field("steeringId"), field("state")));
    });
    seen
}

/// What the hooks saw.
#[derive(Default)]
struct Observed {
    refused_steer: bool,
    log_after_refused_steer: Vec<SteeringEntry>,
    taken_after_refused_steer: Option<String>,
    queued: Option<SteeringEntry>,
    refused_withdraw: bool,
    log_after_refused_withdraw: Vec<SteeringEntry>,
    taken: Option<String>,
    refusals: Vec<String>,
    stale_ask: Option<Option<String>>,
    pending_after_stale_ask: usize,
}

// RST-FR-MWAE, RST-FR-VYNG, RST-FR-TIYN, RST-FR-NUZP: a steer or a withdraw
// whose save fails returns the error and records nothing: the log does not
// hold the new entry, the executor cannot take it, and no event goes out. A
// withdrawn entry whose save failed stays `queued`, and the executor takes
// it. The delivery is written with its sequence.
#[test]
fn a_command_whose_save_fails_records_nothing() {
    let fx = Fixture::new();
    let run = protocol_run(&fx);
    let events = steering_events(&fx);
    let order =
        crate::graduation::store_base(&fx.app).expect("a store root").queue_path(&fx.project_key());
    let observed = Arc::new(Mutex::new(Observed::default()));
    let (seen, run_id) = (observed.clone(), run.id.clone());
    let work: Hook = Box::new(move |app, request| {
        let inbox = request.author.steering.clone().expect("GXD-FR-GBBC: the steering inbox");
        let good = std::fs::read(&order).expect("the run order");
        // An order that cannot be read refuses every save (GRD-FR-KYFJ).
        let corrupt = || std::fs::write(&order, b"runs = [").expect("a corrupt order");
        let mut o = seen.lock().unwrap();

        corrupt();
        o.refused_steer = steer(app, &run_id, "Use the cache.", SteeringMode::Interrupt).is_err();
        o.log_after_refused_steer = crate::graduation::load_run(app, &run_id).unwrap().steering;
        o.taken_after_refused_steer = inbox.take(true).map(|m| m.id);
        std::fs::write(&order, &good).expect("the order back");

        let entry = steer(app, &run_id, "Use the cache.", SteeringMode::Interrupt).unwrap();
        corrupt();
        o.refused_withdraw = withdraw(app, &run_id, &entry.id).is_err();
        std::fs::write(&order, &good).expect("the order back");
        o.log_after_refused_withdraw = crate::graduation::load_run(app, &run_id).unwrap().steering;
        o.taken = inbox.take(false).map(|m| m.id);
        o.queued = Some(entry);
    });
    let inner =
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]);
    let done = HookDispatch::new(Some(inner), vec![work]).drive(&fx, &run);
    assert_eq!(done.state, GraduationRunState::Completed);
    let o = observed.lock().unwrap();

    assert!(o.refused_steer, "the failed save is the answer");
    assert!(o.log_after_refused_steer.is_empty(), "RST-FR-MWAE: nothing recorded");
    assert_eq!(o.taken_after_refused_steer, None, "the executor cannot take it");

    let entry = o.queued.clone().expect("the queued entry");
    assert!(o.refused_withdraw, "the failed save is the answer");
    let states: Vec<&str> = o.log_after_refused_withdraw.iter().map(|e| e.state.as_str()).collect();
    assert_eq!(states, ["queued"], "RST-FR-VYNG: the entry is not withdrawn");
    assert_eq!(o.taken.as_deref(), Some(entry.id.as_str()), "the executor takes it");

    assert_eq!(done.steering.len(), 1);
    assert_eq!(done.steering[0].state, "delivered");
    assert_eq!(done.steering[0].delivery_seq, Some(1), "RST-FR-ADRQ");
    let events = events.lock().unwrap().clone();
    assert_eq!(
        events,
        [(entry.id.clone(), "queued".to_string()), (entry.id.clone(), "delivered".to_string())],
        "RST-FR-NUZP: no event for a refused command"
    );
}

// GXD-FR-LTVQ, GXD-FR-HWRK, RST-FR-KCPL: a dispatch whose run began a later
// dispatch while it ran (a pause, then Continue) ends only its own turn. Its
// end leaves the later live turn and its queued message as they are, and its
// permission desk records no request on the later turn.
#[test]
fn a_replaced_dispatch_leaves_the_later_turn_alone() {
    let fx = Fixture::new();
    let run = protocol_run(&fx);
    let later = Arc::new(Mutex::new(0u64));
    let observed = Arc::new(Mutex::new(Observed::default()));
    let (seen, run_id, generation) = (observed.clone(), run.id.clone(), later.clone());
    let work: Hook = Box::new(move |app, request| {
        let live = crate::graduation::load_run(app, &run_id).unwrap().live_turn.expect("live");
        // The later dispatch of the run begins its own turn.
        let token = crate::graduation::live_turn::next_generation();
        crate::graduation::live_turn::begin(&run_id, token, live);
        *generation.lock().unwrap() = token;
        let mut o = seen.lock().unwrap();
        o.queued = steer(app, &run_id, "After this step.", SteeringMode::AfterStep).ok();
        let stale = request.author.permissions.clone().expect("the earlier dispatch's desk");
        o.stale_ask = stale.ask(permission_ask("perm-1")).now_or_never();
        o.pending_after_stale_ask =
            crate::graduation::load_run(app, &run_id).unwrap().pending_permissions.len();
    });
    // The earlier dispatch's turn fails, so the run rests after it.
    let rested = HookDispatch::new(None, vec![work]).drive(&fx, &run);
    let o = observed.lock().unwrap();
    assert_eq!(rested.state, GraduationRunState::Interrupted);
    assert_eq!(o.stale_ask, Some(None), "the earlier desk records nothing");
    assert_eq!(o.pending_after_stale_ask, 0);
    let entry = o.queued.clone().expect("the queued entry");
    assert_eq!(rested.steering.len(), 1);
    assert_eq!(rested.steering[0].id, entry.id);
    assert_eq!(rested.steering[0].state, "queued", "the earlier end undelivers nothing");
    let token = *later.lock().unwrap();
    assert!(
        crate::graduation::live_turn::end(&run.id, token),
        "the later live turn is still there"
    );
    crate::graduation::undeliver_queued(&fx.app, &run.id);
}

// RST-FR-TIYN, RST-FR-WQFY, RST-FR-KCPL: an `interrupt` entry withdrawn
// before the executor takes it is not taken. An entry that a pause left
// `undelivered` cannot be withdrawn: `not_queued`, and it does not change.
#[test]
fn a_withdrawn_entry_is_not_taken_and_an_undelivered_one_is_not_withdrawn() {
    let fx = Fixture::new();
    let run = protocol_run(&fx);
    let observed = Arc::new(Mutex::new(Observed::default()));
    let (seen, run_id) = (observed.clone(), run.id.clone());
    let work: Hook = Box::new(move |app, request| {
        let inbox = request.author.steering.clone().expect("GXD-FR-GBBC: the steering inbox");
        let mut o = seen.lock().unwrap();
        let interrupt = steer(app, &run_id, "Stop.", SteeringMode::Interrupt).unwrap();
        withdraw(app, &run_id, &interrupt.id).expect("withdrawn");
        o.taken = inbox.take(true).map(|m| m.id);
        let after = steer(app, &run_id, "After this step.", SteeringMode::AfterStep).unwrap();
        crate::graduation::pause_graduation_run(app.clone(), run_id.clone(), Default::default())
            .expect("paused");
        o.refusals.extend(withdraw(app, &run_id, &after.id).err());
    });
    let inner = ScriptedDispatch::new(vec![Turn::work()]);
    let rested = HookDispatch::new(Some(inner), vec![work]).drive(&fx, &run);
    let o = observed.lock().unwrap();
    assert_eq!(o.taken, None, "the withdrawn entry is not taken");
    assert_eq!(o.refusals, ["not_queued"]);
    let states: Vec<&str> = rested.steering.iter().map(|e| e.state.as_str()).collect();
    assert_eq!(states, ["withdrawn", "undelivered"]);
}

// RST-FR-VYNG, RST-FR-MWAE: a save of the executor that runs while a
// command's change is staged writes that change to the record. Where the
// command's own save then fails, the change is dropped and the record is
// written again without it, so no entry that the command refused stays on
// the record.
#[test]
fn a_dropped_change_leaves_no_entry_on_the_record() {
    let fx = Fixture::new();
    let run = protocol_run(&fx);
    let record = crate::graduation::store_base(&fx.app).expect("a store root").record(&run.id);
    let observed = Arc::new(Mutex::new((false, false, Vec::<SteeringEntry>::new())));
    let (seen, run_id) = (observed.clone(), run.id.clone());
    let work: Hook = Box::new(move |app, _| {
        let current = crate::graduation::load_run(app, &run_id).unwrap();
        let change = SteeringEntry {
            id: "staged-1".into(),
            text: "Use the cache.".into(),
            mode: "interrupt".into(),
            by: Default::default(),
            state: "queued".into(),
            turn_kind: "work".into(),
            pass: 1,
            submitted_at: "2026-12-18T10:00:00.000Z".into(),
            delivered_at: None,
            delivery_seq: None,
        };
        crate::graduation::steering::stage(&current, change);
        // A delivery of the executor writes the live fields meanwhile.
        crate::graduation::runs::save_live_fields(app, &run_id, "deliver_steering").unwrap();
        let written = std::fs::read_to_string(&record).expect("the record").contains("staged-1");
        // The command's own save failed.
        crate::graduation::steering::discard(app, &run_id, "staged-1");
        let mut o = seen.lock().unwrap();
        o.0 = written;
        o.1 = std::fs::read_to_string(&record).expect("the record").contains("staged-1");
        o.2 = crate::graduation::load_run(app, &run_id).unwrap().steering;
    });
    // The turn then fails, so the run rests after it.
    HookDispatch::new(None, vec![work]).drive(&fx, &run);
    let (written, still_written, log) = observed.lock().unwrap().clone();
    assert!(written, "the executor's save wrote the staged change");
    assert!(!still_written, "the record holds no dropped change");
    assert!(log.is_empty(), "the log holds no dropped change");
}
