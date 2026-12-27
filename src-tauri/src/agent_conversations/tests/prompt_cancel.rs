//! A cancel that reaches the model call or the tool call in flight, and the
//! call slot that a cancel frees (AGC-FR-KXTB), and a call that ends at its
//! deadline (CVL-FR-HQZD).
//!
//! One part of `../tests/mod.rs`, which holds the harness these all run
//! against and the rule they are all written under.

use super::*;
use std::sync::mpsc;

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

/// The name of the tool of [`hanging_tool`]. It has the form of the name of an
/// MCP tool, as a tool that a test adds stands where those stand.
pub(super) const HANGING_TOOL: &str = "mcp__test__hang";

/// A tool whose call never ends. The future of each call holds a
/// [`DropSignal`], and each call reports to `entered` when it begins.
pub(super) fn hanging_tool(
    entered: Arc<Entered>,
    dropped: mpsc::Sender<()>,
) -> rig::tool::DynamicTool {
    let dropped = Mutex::new(dropped);
    rig::tool::DynamicTool::new(
        rig::completion::message::ToolName::new(HANGING_TOOL).expect("a tool name"),
        "Never answers.",
        serde_json::json!({ "type": "object", "properties": {} }),
        move |_arguments: serde_json::Value| {
            let signal = DropSignal(dropped.lock().unwrap_or_else(|e| e.into_inner()).clone());
            let entered = Arc::clone(&entered);
            Box::pin(async move {
                let _signal = signal;
                entered.enter();
                std::future::pending::<Result<rig::tool::ToolOutput, rig::tool::ToolExecutionError>>()
                    .await
            })
        },
    )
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

// AGC-FR-KXTB, AGC-FR-20: a cancel drops the tool call in flight, the turn
// records that it abandoned the call, and the loop makes no further model call.
#[test]
fn a_cancel_abandons_the_tool_call_in_flight() {
    let entered = Arc::new(Entered::default());
    let (tx, rx) = mpsc::channel();
    let h = Harness::scripted(vec![
        Ok(ScriptedReply::calls(HANGING_TOOL, serde_json::json!({}))),
        Ok(ScriptedReply::answer("Never asked for.")),
    ]);
    h.app.manage(TestTools(vec![hanging_tool(Arc::clone(&entered), tx)]));
    h.create_agent("arch", "");
    let thread = h.seed_artifact_thread("spec.md", "Some artifact source here.");
    let turn = h
        .dispatch("arch", ConversationOrigin::of(&thread), &thread.comments[0].id)
        .expect("dispatch");
    entered.wait_for(1);

    let cancelled =
        cancel_impl(&h.app.handle().clone(), &h.turns(), &h.progress(), &turn.id).expect("cancel");
    assert_eq!(cancelled.state, AgentTurnState::Cancelled);

    // A bound on a hang only: the drop ends the wait as soon as it occurs.
    rx.recv_timeout(STATE_WAIT).expect("the tool call was not dropped");
    h.turns().join_turn_threads();
    let record = wait_for_record(&turn.id, "agent tool call abandoned: the turn was cancelled");
    assert_eq!(require(&record, "tool"), HANGING_TOOL);
    assert_eq!(h.seam.call_count(), 1, "no model call follows the cancel");
    assert_eq!(h.threads("spec.md")[0].comments.len(), 1, "a cancelled turn contributes nothing");
}

// AGC-FR-KXTB, AGC-FR-25: a cancel frees the slot of the turn at once, while
// the thread of the turn is still blocked, and the later end of that thread
// frees no slot that another turn holds.
#[test]
fn a_cancel_frees_the_call_slot_at_the_termination() {
    let (call, entered, gate) = BlockingCall::new();
    let h = Harness::build_with(
        Box::new(call),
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

// AGC-FR-KXTB, AGC-FR-HVQD: a cancel of a turn that lent its slot to its
// advisors frees no slot, the turn takes no slot again, and the later end of
// the turn frees no slot that another turn holds.
#[test]
fn a_cancel_of_a_turn_that_lent_its_slot_frees_nothing_and_takes_none_again() {
    let h = Harness::with(vec![], Duration::ZERO, 1);
    let turns = h.turns();
    let slot = turns.take_slot("t1");
    turns.release_slot("t1");
    assert_eq!(turns.permits_available(), 1, "the lent slot is free");
    assert!(!turns.free_slot_of_terminated("t1"), "a lent slot is not freed again");
    assert_eq!(turns.permits_available(), 1);
    assert!(!turns.ensure_slot("t1"), "the cancelled turn takes no slot again");
    assert_eq!(turns.permits_available(), 1);
    let other = turns.take_slot("t2");
    assert_eq!(turns.permits_available(), 0);
    drop(slot);
    assert_eq!(turns.permits_available(), 0, "the end of the turn frees nothing more");
    drop(other);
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

/// A call future that starts a blocking task, which reports on `started` and
/// then blocks until `release` drops, and then never ends. The task stays
/// behind on the runtime of the call.
// Reason: `CallFailure` is the error of the whole completion seam.
#[allow(clippy::result_large_err)]
async fn leaves_blocking_work(
    started: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
) -> Result<(), CallFailure> {
    let _left = tokio::task::spawn_blocking(move || {
        let _ = started.send(());
        let _ = release.recv();
    });
    std::future::pending::<()>().await;
    Ok(())
}

// CVL-FR-HQZD, AGC-FR-KXTB: a call returns at its end also when it left a
// blocking task behind that never ends, such as a name lookup that hangs. The
// cancel comes only after the task has started, so the task is always there.
#[test]
// Reason: `CallFailure` is the error of the whole completion seam.
#[allow(clippy::result_large_err)]
fn a_cancelled_call_does_not_wait_on_work_it_left() {
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let flag = Arc::new(AtomicBool::new(false));
    let runner_flag = Arc::clone(&flag);
    std::thread::spawn(move || {
        let outcome = block_on_cancellable(
            leaves_blocking_work(started_tx, release_rx),
            Duration::from_secs(600),
            Some(runner_flag),
        );
        let _ = done_tx.send(outcome);
    });
    started_rx.recv_timeout(STATE_WAIT).expect("the blocking task never started");
    flag.store(true, Ordering::SeqCst);
    let outcome = done_rx.recv_timeout(STATE_WAIT).expect("the call waited on the work it left");
    assert_eq!(outcome.unwrap_err().class, class::CANCELLED);
    drop(release_tx);
}

// CVL-FR-HQZD, CVL-FR-17: a call ends at its deadline also when it left a
// blocking task behind. The deadline can come before the task starts, so this
// case asserts the outcome alone; the case above always has the task.
#[test]
// Reason: `CallFailure` is the error of the whole completion seam.
#[allow(clippy::result_large_err)]
fn a_call_ends_at_its_deadline_and_does_not_wait_on_work_it_left() {
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let (started_tx, _started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let outcome = block_on_cancellable(
            leaves_blocking_work(started_tx, release_rx),
            Duration::from_millis(20),
            None,
        );
        let _ = done_tx.send(outcome);
    });
    let outcome = done_rx.recv_timeout(STATE_WAIT).expect("the call waited on the work it left");
    assert_eq!(outcome.unwrap_err().failure, FAIL_TIMED_OUT);
    drop(release_tx);
}
