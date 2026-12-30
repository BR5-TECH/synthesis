//! MNT-FR-RWWD, MNT-FR-JDKX to MNT-FR-EBMO: the wake-up, with a waker that
//! starts no agent.

use std::sync::Mutex;

use super::model::{MaintainerFile, Signal, SignalKind, SignalSubject};
use super::triage::Triage;
use super::wake::{
    look_with, next_turn, on_turn_ended, quiet_reason, send_test_event, take_in, Waker,
};
use super::{load, update};
use crate::agent_conversations::AgentTurnState;
use crate::comments::{DiscussionTarget, FactorySurface};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::store::{home, update as update_factory};
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
use crate::factory::orchestrator::tests_start_due::ready;
use crate::factory::settings::change_record;
use crate::graduation::GraduationRunState;
use crate::logging::BUFFER;

type M = tauri::test::MockRuntime;

fn signal(kind: SignalKind, key: &str, run: Option<(&str, bool)>) -> Signal {
    let subject = run.map_or(SignalSubject::Floor, |(id, stopped)| SignalSubject::Run {
        run_id: id.into(),
        stopped,
    });
    Signal { kind, subject, key: key.into(), text: format!("text {key}"), retried: false }
}

fn floor(key: &str) -> Signal {
    signal(SignalKind::ItemMerged, key, None)
}

fn keys(signals: &[Signal]) -> Vec<&str> {
    signals.iter().map(|s| s.key.as_str()).collect()
}

const NOW: &str = "2026-12-25T10:10:00.000Z";

// MNT-FR-JDKX, MNT-FR-OUGV, MNT-FR-MJXL: the first look wakes for a live turn
// alone, a key wakes one time, and a pending signal that stands no more goes.
#[test]
fn a_key_wakes_one_time_and_the_first_look_wakes_for_a_live_turn_alone() {
    let mut state = MaintainerFile::default();
    let live = signal(SignalKind::NoProgress, "stall", Some(("g1", false)));
    let runs = ["g1".to_string()];
    assert_eq!(take_in(&mut state, &[floor("old"), live.clone()], &[], &runs), 1);
    assert_eq!(keys(&state.pending), ["stall"]);
    assert_eq!(take_in(&mut state, &[floor("old"), floor("new")], &[], &runs), 1);
    assert_eq!(keys(&state.pending), ["new"], "the stall ended");
    state.pending.clear();
    assert_eq!(take_in(&mut state, &[floor("old"), floor("new"), live.clone()], &[], &runs), 1);
    state.pending.clear();
    assert_eq!(take_in(&mut state, &[live], &[], &runs), 0, "it woke the agent");
    // The keys of a run that is closed go; the keys of the floor stay.
    take_in(&mut state, &[], &[], &[]);
    assert!(!state.has_seen("stall") && state.has_seen("old"));
}

// MNT-FR-JDKX: a look with older facts can drop a pending signal of a newer look.
// The signal woke nobody, so the next look finds it again. A quiet key never
// wakes.
#[test]
fn a_dropped_signal_comes_again_and_a_quiet_key_does_not() {
    let mut state = MaintainerFile { started: true, ..MaintainerFile::default() };
    let quiet = ["old".to_string()];
    assert_eq!(take_in(&mut state, &[floor("new")], &quiet, &[]), 1);
    assert_eq!(take_in(&mut state, &[], &[], &[]), 0, "the look with older facts");
    assert!(state.pending.is_empty());
    assert_eq!(take_in(&mut state, &[floor("old"), floor("new")], &[], &[]), 1);
    assert_eq!(keys(&state.pending), ["new"]);
}

// MNT-FR-UAHW, MNT-FR-DSGE: one event turn takes the signals of one subject, the
// oldest first, and waits for the end of the one before and for the rest after
// it.
#[test]
fn one_event_turn_takes_the_signals_of_one_subject() {
    let mut state = MaintainerFile {
        pending: vec![
            signal(SignalKind::NoProgress, "a", Some(("g1", false))),
            floor("b"),
            signal(SignalKind::RunStopped, "c", Some(("g1", true))),
        ],
        ..MaintainerFile::default()
    };
    assert_eq!(keys(&next_turn(&state, NOW, &|_| false)), ["a", "c"]);
    let run_is_busy = |s: &SignalSubject| matches!(s, SignalSubject::Run { .. });
    assert_eq!(keys(&next_turn(&state, NOW, &run_is_busy)), ["b"], "the next free subject");
    state.turn_ended_at = Some("2026-12-25T10:08:00.001Z".into());
    assert!(next_turn(&state, NOW, &|_| false).is_empty(), "the rest");
    state.turn_ended_at = Some("2026-12-25T10:08:00.000Z".into());
    assert_eq!(next_turn(&state, NOW, &|_| false).len(), 2);
    state.turn = Some(super::model::EventTurn {
        turn_id: None,
        comment_id: "c1".into(),
        started_at: NOW.into(),
        signals: vec![],
        taken: vec![],
    });
    assert!(next_turn(&state, NOW, &|_| false).is_empty(), "a turn runs");
}

/// Records each wake, and answers `turn-<n>` or the refusal.
#[derive(Default)]
struct FakeWaker {
    no_agent: bool,
    busy: bool,
    /// The author starts a turn while the triage runs.
    author_writes: bool,
    wrote: std::sync::atomic::AtomicBool,
    refuse: bool,
    /// What the triage says, where it does not say that the agent must act.
    quiet: Option<&'static str>,
    noted: Mutex<Vec<String>>,
    woken: Mutex<Vec<(DiscussionTarget, String, String)>>,
}

impl Waker<M> for FakeWaker {
    fn has_agent(&self, _app: &tauri::AppHandle<M>) -> bool {
        !self.no_agent
    }

    fn is_busy(&self, _app: &tauri::AppHandle<M>, _target: &DiscussionTarget) -> bool {
        self.busy || self.wrote.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn wake(
        &self,
        _app: &tauri::AppHandle<M>,
        target: &DiscussionTarget,
        comment_id: &str,
        body: &str,
    ) -> Result<String, String> {
        let mut woken = self.woken.lock().unwrap();
        woken.push((target.clone(), comment_id.into(), body.into()));
        if self.refuse {
            return Err("dispatch_refused".into());
        }
        Ok(format!("turn-{}", woken.len()))
    }

    fn triage(
        &self,
        _app: &tauri::AppHandle<M>,
        _target: &DiscussionTarget,
        _signals: &[Signal],
    ) -> Triage {
        self.wrote.store(self.author_writes, std::sync::atomic::Ordering::SeqCst);
        self.quiet.map_or(Triage::Act, |reason| Triage::Nothing(reason.into()))
    }

    fn note(
        &self,
        _app: &tauri::AppHandle<M>,
        _target: &DiscussionTarget,
        _comment_id: &str,
        body: &str,
    ) -> Result<(), String> {
        self.noted.lock().unwrap().push(body.into());
        Ok(())
    }

    fn beside(&self, work: Box<dyn FnOnce(&dyn Waker<M>) + Send>) {
        work(self);
    }
}

/// A project with approved work, the setting `acts`, and a first look done.
fn project(acts: bool) -> (Harness, FakeEffects, FakeWaker) {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    change_record(&h.root(), |r| {
        r.maintainer_acts = acts;
        Ok(())
    })
    .unwrap();
    let waker = FakeWaker::default();
    look(&h, &fx, &waker);
    (h, fx, waker)
}

fn look(h: &Harness, fx: &FakeEffects, waker: &FakeWaker) {
    let snapshot = Snapshot::take(&h.handle(), fx).unwrap();
    // After the rest of an event turn that ends in this test.
    look_with(&h.handle(), &BUFFER, &snapshot, waker, "2999-01-01T00:00:00.000Z");
}

/// `t1` merged with a run of the Factory, while `t2` and `d1` are left.
fn merge_t1(h: &Harness, fx: &FakeEffects) {
    fx.set_run("run-1", GraduationRunState::Completed);
    update_factory(&home(&h.handle()).unwrap(), |s| {
        let record = s.task_mut("t1");
        record.runs.push("run-1".into());
        record.merged = true;
        Ok(())
    })
    .unwrap();
}

fn stored(h: &Harness) -> MaintainerFile {
    load(&home(&h.handle()).unwrap()).unwrap()
}

// MNT-FR-CDWI, MNT-FR-RXLH, MNT-FR-DSGE: a merge with work left starts one turn
// on the floor, whose comment says that no author waits. A second look starts
// none, and the end of the turn is kept.
#[test]
fn a_new_signal_starts_one_event_turn() {
    let (h, fx, waker) = project(true);
    assert!(waker.woken.lock().unwrap().is_empty(), "nothing happened yet");
    merge_t1(&h, &fx);
    look(&h, &fx, &waker);
    look(&h, &fx, &waker);
    let woken = waker.woken.lock().unwrap().clone();
    assert_eq!(woken.len(), 1);
    let (target, comment_id, body) = &woken[0];
    assert_eq!(
        *target,
        DiscussionTarget::Factory { surface: FactorySurface::Floor, subject: None }
    );
    assert!(
        body.contains("does not wait for an answer")
            && body.contains("t1 merged")
            && !body.contains("T1")
    );
    let turn = stored(&h).turn.expect("the turn");
    assert_eq!((turn.turn_id.as_deref(), &turn.comment_id), (Some("turn-1"), comment_id));
    on_turn_ended(&h.handle(), "another", None, AgentTurnState::Delivered, None);
    assert!(stored(&h).turn.is_some());
    on_turn_ended(&h.handle(), "turn-1", None, AgentTurnState::Delivered, None);
    let state = stored(&h);
    assert!(state.turn.is_none() && state.turn_ended_at.is_some());
}

// MNT-FR-RXLH, FFL-FR-LJHT, DCC-FR-BFIX, DSH-FR-CCGI, MPR-FR-VVSF: the frontend finds the lines of
// the application by these words, so both sides read them from one file.
#[test]
fn the_comment_of_an_event_starts_with_the_words_of_the_contract() {
    const CONTRACT: &str = include_str!("../../../../src/test/contracts/factoryEvent.json");
    let contract: serde_json::Value = serde_json::from_str(CONTRACT).unwrap();
    assert_eq!(super::wake::EVENT_LEAD, contract["lead"].as_str().unwrap());
    assert_eq!(super::wake::QUIET_LEAD, contract["quiet"].as_str().unwrap());
    let decided = crate::conversation::answering::DECIDED_LEAD;
    assert_eq!(decided, contract["decided"].as_str().unwrap());
    let ended = crate::conversation::answering::DRIFT_LEAD;
    assert_eq!(ended, contract["driftEnded"].as_str().unwrap());
    let follow_up = crate::conversation::answering::FOLLOW_UP_LEAD;
    assert_eq!(follow_up, contract["followUp"].as_str().unwrap());
    let ends = crate::conversation::answering::REPREPARE_ENDS;
    assert_eq!(serde_json::json!(ends), contract["reprepareEnds"]);
    let floor = crate::comments::FactorySurface::Floor;
    let opening = crate::factory::discussions::opening_line(floor, None);
    assert!(opening.starts_with(contract["opening"].as_str().unwrap()), "{opening}");
}

// MNT-FR-DSGE: a turn of the agent that runs on the same subject is found, and a
// turn on another one is not.
#[test]
fn a_turn_of_the_agent_on_the_same_subject_is_found() {
    use crate::agent_conversations::{agent_turn_runs_on, authority_for_test, ConversationOrigin};
    let h = flow_harness();
    let on = |surface| DiscussionTarget::Factory { surface, subject: None };
    let origin = ConversationOrigin {
        discussion_id: "d1".into(),
        target: on(FactorySurface::Floor),
        fragment_target: None,
    };
    authority_for_test::register_turn(&h.handle(), origin, None, None);
    let nickname = crate::agents::Agent::default().nickname;
    assert!(agent_turn_runs_on(&h.handle(), &on(FactorySurface::Floor), &nickname));
    assert!(!agent_turn_runs_on(&h.handle(), &on(FactorySurface::Roadmap), &nickname));
    assert!(!agent_turn_runs_on(&h.handle(), &on(FactorySurface::Floor), "another"));
}

// MNT-FR-RWWD, MNT-FR-OUGV: with the setting off nothing wakes. What stands when
// it is switched on wakes nothing either.
#[test]
fn nothing_wakes_while_the_setting_is_off_or_for_what_stood_before() {
    let (h, fx, waker) = project(false);
    merge_t1(&h, &fx);
    look(&h, &fx, &waker);
    assert_eq!(stored(&h), MaintainerFile::default(), "nothing is kept");
    change_record(&h.root(), |r| {
        r.maintainer_acts = true;
        Ok(())
    })
    .unwrap();
    look(&h, &fx, &waker);
    look(&h, &fx, &waker);
    assert!(waker.woken.lock().unwrap().is_empty());
    assert!(stored(&h).has_seen("merged:t1"));
}

// MNT-FR-AFGG, MNT-FR-DSGE, MNT-FR-EBMO: with no agent in the slot, or while a
// turn of the agent runs in the discussion, the signal stays pending
// and nothing is posted. A refused dispatch drops it.
#[test]
fn a_signal_waits_for_an_agent_and_a_refused_turn_drops_it() {
    let (h, fx, _) = project(true);
    merge_t1(&h, &fx);
    let absent = FakeWaker { no_agent: true, ..FakeWaker::default() };
    look(&h, &fx, &absent);
    assert!(absent.woken.lock().unwrap().is_empty());
    assert_eq!(keys(&stored(&h).pending), ["merged:t1"]);
    let busy = FakeWaker { busy: true, ..FakeWaker::default() };
    look(&h, &fx, &busy);
    assert!(busy.woken.lock().unwrap().is_empty(), "a turn of the agent runs there");
    let refusing = FakeWaker { refuse: true, ..FakeWaker::default() };
    look(&h, &fx, &refusing);
    look(&h, &fx, &refusing);
    assert_eq!(refusing.woken.lock().unwrap().len(), 1, "it is not started again");
    let state = stored(&h);
    assert!(state.turn.is_none() && state.pending.is_empty());
}

// MNT-FR-DSGE: where the author writes during the triage, the event waits for the end of
// that turn, and nothing of it is lost.
#[test]
fn an_event_waits_where_the_author_writes_during_the_triage() {
    let (h, fx, _) = project(true);
    merge_t1(&h, &fx);
    let waker = FakeWaker { author_writes: true, ..FakeWaker::default() };
    look(&h, &fx, &waker);
    assert!(waker.woken.lock().unwrap().is_empty() && waker.noted.lock().unwrap().is_empty());
    let state = stored(&h);
    assert_eq!(keys(&state.pending), ["merged:t1"]);
    assert!(state.turn.is_none());
}

// MNT-FR-GIMW, MNT-FR-LRLD, MEM-FR-POCI: a look keeps the result of each action. Only an
// action of the agent itself is an observation of its memory.
#[test]
fn a_look_keeps_the_results_and_the_agent_remembers_its_own() {
    use super::model::{ActionCause, ActionKind, ActionOutcome, MaintainerAction, ResultKind};
    use crate::agent_memory::{default_identity, memory_of, MemoryHost, StoreChoice};
    use tauri::Manager as _;
    let (h, fx, waker) = project(true);
    let author = tempfile::tempdir().unwrap();
    h.handle().manage(crate::global_settings::GlobalSettingsStore::in_memory());
    h.handle().manage(MemoryHost::for_test(StoreChoice::InMemory, author.path()));
    let action = |id: &str, cause| MaintainerAction {
        id: id.into(),
        at: "2998-12-31T23:00:00Z".into(),
        kind: ActionKind::Message,
        run_id: Some("run-1".into()),
        item_id: Some("t1".into()),
        cause,
        signals: Vec::new(),
        reason: "Run the tests of one crate.".into(),
        until: Vec::new(),
        outcome: ActionOutcome::Done,
        result: None,
    };
    update(&home(&h.handle()).unwrap(), |state| {
        state.actions =
            vec![action("a1", ActionCause::Author), action("a2", ActionCause::External)];
        Ok(())
    })
    .unwrap();
    merge_t1(&h, &fx);
    look(&h, &fx, &waker);
    let results: Vec<_> = stored(&h).actions.into_iter().map(|a| a.result.unwrap().kind).collect();
    assert_eq!(results, [ResultKind::Merged, ResultKind::Merged]);
    let roots = crate::conversation::notices::roots_of(&h.handle()).unwrap();
    let owner = default_identity(&h.handle()).unwrap();
    let memory = memory_of(&h.handle(), &owner, Some(&roots));
    let kept = memory.list(crate::agent_memory::model::Scope::Project, None, None).unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].entry.title, "A message to the run of t1");
}

// MNT-FR-YOAL, MNT-FR-OLPG: an event with nothing to do is one comment with the
// reason. No turn starts, no rest follows, and the key does not wake the agent again.
#[test]
fn an_event_with_nothing_to_do_is_noted_and_starts_no_turn() {
    let (h, fx, _) = project(true);
    merge_t1(&h, &fx);
    let quiet = FakeWaker { quiet: Some("The queue goes on."), ..FakeWaker::default() };
    look(&h, &fx, &quiet);
    look(&h, &fx, &quiet);
    assert!(quiet.woken.lock().unwrap().is_empty());
    let noted = quiet.noted.lock().unwrap().clone();
    assert_eq!(noted.len(), 1);
    assert!(noted[0].starts_with(super::wake::EVENT_LEAD));
    assert!(noted[0].ends_with("\n\nNothing to do: The queue goes on."), "{}", noted[0]);
    let state = stored(&h);
    assert!(state.turn.is_none() && state.turn_ended_at.is_none() && state.pending.is_empty());
}

// MNT-FR-EBMO: a turn that a lost connection ended gives its signals back one time.
// Another failure drops them.
#[test]
fn a_lost_turn_gives_its_signals_back_one_time() {
    let (h, fx, waker) = project(true);
    merge_t1(&h, &fx);
    let ends = |turn: &str, failure: &str| {
        look(&h, &fx, &waker);
        assert_eq!(stored(&h).turn.expect("a turn").turn_id.as_deref(), Some(turn));
        let failed = AgentTurnState::Failed;
        on_turn_ended(&h.handle(), turn, None, failed, Some(failure));
        keys(&stored(&h).pending).len()
    };
    assert_eq!(ends("turn-1", "unreachable"), 1);
    assert_eq!(ends("turn-2", "unreachable"), 0, "the second time");

    let (h, fx, waker) = project(true);
    merge_t1(&h, &fx);
    look(&h, &fx, &waker);
    on_turn_ended(&h.handle(), "turn-1", None, AgentTurnState::Failed, Some("unauthorized"));
    assert!(stored(&h).pending.is_empty());
}

// MNT-FR-EBMO: an event turn of an earlier process can never end, so the next look
// ends it. Its signals wait again, except the ones that were lost before.
#[test]
fn a_turn_of_an_earlier_process_gives_its_signals_back() {
    let (h, fx, waker) = project(true);
    update(&home(&h.handle()).unwrap(), |s| {
        s.turn = Some(super::model::EventTurn {
            turn_id: Some("old".into()),
            comment_id: "c0".into(),
            started_at: "2020-01-01T00:00:00.000Z".into(),
            signals: vec!["x".into(), "y".into()],
            taken: vec![floor("x"), Signal { retried: true, ..floor("y") }],
        });
        Ok(())
    })
    .unwrap();
    merge_t1(&h, &fx);
    let busy = FakeWaker { busy: true, ..FakeWaker::default() };
    let mut state = stored(&h);
    let old = state.turn.clone().unwrap();
    assert_eq!((state.give_back(&old), keys(&state.pending)), (1, vec!["x"]));
    look(&h, &fx, &busy);
    assert!(stored(&h).turn.is_none());
    look(&h, &fx, &waker);
    assert_eq!(stored(&h).turn.unwrap().turn_id.as_deref(), Some("turn-1"));
}

// MNT-FR-XHNT, MNT-FR-QUKN, AGS-FR-RQZE: a test event takes the way of a real one, also
// where the setting is off, and the Factory state stays as it was.
#[test]
fn a_test_event_goes_the_real_way_and_leaves_no_trace() {
    let waker = FakeWaker::default;
    for (name, waker, expected, noted) in [
        ("a turn", waker(), Ok(Some("turn-1")), 0),
        ("nothing to do", FakeWaker { quiet: Some("It goes on."), ..waker() }, Ok(None), 1),
        ("no agent", FakeWaker { no_agent: true, ..waker() }, Err("slot_agent_unavailable"), 0),
        ("the agent works", FakeWaker { busy: true, ..waker() }, Err("busy"), 0),
        ("the author writes", FakeWaker { author_writes: true, ..waker() }, Err("busy"), 0),
    ] {
        let (h, _, _) = project(false);
        let before = stored(&h);
        let started = send_test_event(&h.handle(), &waker, "Item t-1 merged.");
        let started = started.as_ref().map(Option::as_deref).map_err(String::as_str);
        assert_eq!(started, expected, "{name}");
        let notes = waker.noted.lock().unwrap();
        assert_eq!(notes.len(), noted, "{name}");
        assert!(notes.iter().all(|n| quiet_reason(n) == Some("It goes on.")), "{name}: {notes:?}");
        let woken = waker.woken.lock().unwrap();
        assert!(woken.iter().all(|w| w.0 == DiscussionTarget::floor()), "{name}");
        assert!(woken.iter().all(|w| w.2.ends_with("- Item t-1 merged.")), "{name}: {woken:?}");
        assert_eq!(stored(&h), before, "{name}");
    }
}
