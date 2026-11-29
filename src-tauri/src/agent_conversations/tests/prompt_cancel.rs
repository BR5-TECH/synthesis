//! A cancel that reaches the call in flight, and the call slot that a cancel
//! frees (AGC-FR-KXTB), and a call that ends at its deadline (CVL-FR-HQZD).
//!
//! One part of `../tests/mod.rs`, which holds the harness these all run
//! against and the rule they are all written under.

use super::*;
use std::sync::mpsc;

/// The longest a test waits for a state before it fails. It is a guard against
/// a hang, not a measure: each wait below ends as soon as its state holds.
const STATE_WAIT: Duration = Duration::from_secs(30);

/// Counts the calls that entered a seam, and lets a test wait for a count.
#[derive(Default)]
struct Entered(Mutex<usize>, Condvar);

impl Entered {
    fn enter(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.1.notify_all();
    }

    fn wait_for(&self, count: usize) {
        let guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (guard, _) = self
            .1
            .wait_timeout_while(guard, STATE_WAIT, |entered| *entered < count)
            .unwrap_or_else(|e| e.into_inner());
        assert!(*guard >= count, "the model call never started");
    }
}

/// Sends on its channel when it drops, which is when the future that holds it
/// is dropped.
struct DropSignal(mpsc::Sender<()>);

impl Drop for DropSignal {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

/// A provider that never answers, through the real `block_on_with_timeout`.
/// The future of each call holds a [`DropSignal`].
struct HangingCall {
    entered: Arc<Entered>,
    dropped: Mutex<mpsc::Sender<()>>,
}

impl CompletionSeam for HangingCall {
    fn complete(
        &self,
        _request: &AgentRequest,
        _exchange: &[rig::completion::Message],
        _endpoint: &AiApiCall,
        timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        let signal = DropSignal(self.dropped.lock().unwrap_or_else(|e| e.into_inner()).clone());
        self.entered.enter();
        block_on_with_timeout(
            async move {
                let _signal = signal;
                std::future::pending::<()>().await;
                Ok(ModelReply::default())
            },
            timeout,
        )
    }
}

/// A call that blocks its thread until the test opens the gate, and reads no
/// cancel: the thread of its turn goes on after the cancel.
struct BlockingCall {
    entered: Arc<Entered>,
    gate: Arc<(Mutex<bool>, Condvar)>,
}

impl CompletionSeam for BlockingCall {
    fn complete(
        &self,
        _request: &AgentRequest,
        _exchange: &[rig::completion::Message],
        _endpoint: &AiApiCall,
        _timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        self.entered.enter();
        let (lock, cvar) = &*self.gate;
        let mut open = lock.lock().unwrap_or_else(|e| e.into_inner());
        while !*open {
            open = cvar.wait(open).unwrap_or_else(|e| e.into_inner());
        }
        Ok(ModelReply { text: said("too late"), ..Default::default() })
    }
}

fn open(gate: &(Mutex<bool>, Condvar)) {
    *gate.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
    gate.1.notify_all();
}

// AGC-FR-KXTB, AGC-FR-20: a cancel drops the model call in flight, long before
// any deadline of the call, and the turn records that it abandoned the call.
#[test]
fn a_cancel_abandons_the_model_call_in_flight() {
    let entered = Arc::new(Entered::default());
    let (tx, rx) = mpsc::channel();
    let h = Harness::build_with(
        Box::new(HangingCall { entered: Arc::clone(&entered), dropped: Mutex::new(tx) }),
        Arc::new(ScriptedCompletion::new(vec![])),
        1,
        Box::new(FixedSecrets),
        // Far above `STATE_WAIT`, so only the cancel can end the call in time.
        Duration::from_secs(600),
    );
    h.create_agent("arch", "");
    let thread = h.seed_artifact_thread("spec.md", "Some artifact source here.");
    let turn = h
        .dispatch("arch", ConversationOrigin::of(&thread), &thread.comments[0].id)
        .expect("dispatch");
    entered.wait_for(1);

    let cancelled =
        cancel_impl(&h.app.handle().clone(), &h.turns(), &h.progress(), &turn.id).expect("cancel");
    assert_eq!(cancelled.state, AgentTurnState::Cancelled);

    rx.recv_timeout(STATE_WAIT).expect("the model call was not dropped");
    h.turns().join_turn_threads();
    wait_for_record(&turn.id, "model call abandoned: the turn was cancelled");
    assert_eq!(h.threads("spec.md")[0].comments.len(), 1, "a cancelled turn contributes nothing");
}

// AGC-FR-KXTB, AGC-FR-25: a cancel frees the slot of the turn at once, while
// the thread of the turn is still blocked, and the later end of that thread
// frees no slot that another turn holds.
#[test]
fn a_cancel_frees_the_call_slot_at_the_termination() {
    let entered = Arc::new(Entered::default());
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let h = Harness::build_with(
        Box::new(BlockingCall { entered: Arc::clone(&entered), gate: Arc::clone(&gate) }),
        Arc::new(ScriptedCompletion::new(vec![])),
        1,
        Box::new(FixedSecrets),
        Duration::from_secs(600),
    );
    h.create_agent("arch", "");
    let thread = h.seed_artifact_thread("spec.md", "Some artifact source here.");
    let turn = h
        .dispatch("arch", ConversationOrigin::of(&thread), &thread.comments[0].id)
        .expect("dispatch");
    entered.wait_for(1);
    let turns = h.turns();
    assert_eq!(turns.permits_available(), 0, "the running turn holds the one slot");

    cancel_impl(&h.app.handle().clone(), &turns, &h.progress(), &turn.id).expect("cancel");
    assert_eq!(turns.permits_available(), 1, "the cancel frees the slot of the turn");
    // A cancel of a turn that is already terminated frees nothing more.
    cancel_impl(&h.app.handle().clone(), &turns, &h.progress(), &turn.id).expect("again");
    assert_eq!(turns.permits_available(), 1);

    // Another turn takes the freed slot.
    let other = turns.take_slot("other-turn");
    assert_eq!(turns.permits_available(), 0);

    // The thread of the cancelled turn ends now, and frees nothing of it.
    open(&gate);
    turns.join_turn_threads();
    assert_eq!(turns.permits_available(), 0, "a late thread end frees no other turn's slot");
    drop(other);
    assert_eq!(turns.permits_available(), 1);
}

// AGC-FR-KXTB, AGC-FR-HVQD: a turn whose slot a cancel freed takes no slot
// again, and a turn that holds none is not changed.
#[test]
fn a_freed_slot_is_not_taken_again_by_its_turn() {
    let h = Harness::with(vec![], Duration::ZERO, 1);
    let turns = h.turns();
    let slot = turns.take_slot("t1");
    assert!(turns.free_slot_of_terminated("t1"));
    assert_eq!(turns.permits_available(), 1);
    assert!(!turns.ensure_slot("t1"), "the turn takes no slot again");
    assert_eq!(turns.permits_available(), 1);
    assert!(!turns.free_slot_of_terminated("t1"), "a slot is freed one time only");
    drop(slot);
    assert_eq!(turns.permits_available(), 1);
}

// AGC-FR-KXTB: the call runner reads the cancel flag while the call is in
// flight, drops the future, and returns the cancelled outcome.
#[test]
// Reason: `CallFailure` is the error of the whole completion seam.
#[allow(clippy::result_large_err)]
fn the_call_runner_ends_a_call_on_a_cancel() {
    let flag = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let (started_tx, started_rx) = mpsc::channel();
    let runner_flag = Arc::clone(&flag);
    let runner = std::thread::spawn(move || {
        block_on_cancellable(
            async move {
                let _signal = DropSignal(tx);
                let _ = started_tx.send(());
                std::future::pending::<()>().await;
                Ok::<(), CallFailure>(())
            },
            Duration::from_secs(600),
            Some(runner_flag),
        )
    });
    started_rx.recv_timeout(STATE_WAIT).expect("the call never started");
    flag.store(true, Ordering::SeqCst);
    rx.recv_timeout(STATE_WAIT).expect("the call future was not dropped");
    let outcome = runner.join().expect("the runner thread");
    assert_eq!(outcome.unwrap_err().class, class::CANCELLED);
}

// AGC-FR-KXTB: a flag that is set before the call starts ends it before it
// does any work.
#[test]
// Reason: `CallFailure` is the error of the whole completion seam.
#[allow(clippy::result_large_err)]
fn a_call_of_a_cancelled_turn_does_not_start() {
    let flag = Arc::new(AtomicBool::new(true));
    let outcome = with_call_cancel(&flag, || {
        block_on_with_timeout(async { Ok::<u8, CallFailure>(7) }, Duration::from_secs(600))
    });
    assert_eq!(outcome.unwrap_err().class, class::CANCELLED);
    // The scope ends with the closure, so a later call reads no flag.
    let after = block_on_with_timeout(async { Ok::<u8, CallFailure>(7) }, Duration::from_secs(1));
    assert_eq!(after.expect("no flag is set"), 7);
}

// CVL-FR-HQZD, CVL-FR-17: a call ends at its deadline also when it left a
// blocking task behind that never ends, such as a name lookup that hangs.
#[test]
// Reason: `CallFailure` is the error of the whole completion seam.
#[allow(clippy::result_large_err)]
fn a_call_ends_at_its_deadline_and_does_not_wait_on_work_it_left() {
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let (done_tx, done_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let outcome = block_on_cancellable(
            async move {
                // A blocking task that ends only when the test releases it.
                let _left = tokio::task::spawn_blocking(move || {
                    let _ = release_rx.recv();
                });
                std::future::pending::<()>().await;
                Ok::<(), CallFailure>(())
            },
            Duration::from_millis(20),
            None,
        );
        let _ = done_tx.send(outcome);
    });
    let outcome = done_rx.recv_timeout(STATE_WAIT).expect("the call waited on the work it left");
    assert_eq!(outcome.unwrap_err().failure, FAIL_TIMED_OUT);
    drop(release_tx);
}
