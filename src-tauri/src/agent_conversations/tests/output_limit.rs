//! A reply that the output-token limit of the model ended (CVL-FR-RLOV).
//!
//! One part of `../tests/mod.rs`, which holds the harness these all run
//! against and the rule they are all written under.

use super::*;

/// A provider that answers each call with one reply and counts the calls.
struct FinishedBy {
    text: String,
    finish_reason: Option<&'static str>,
    calls: Arc<AtomicUsize>,
}

impl CompletionSeam for FinishedBy {
    fn complete(
        &self,
        _request: &AgentRequest,
        _exchange: &[rig::completion::Message],
        _endpoint: &AiApiCall,
        _timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(ModelReply {
            text: self.text.clone(),
            finish_reason: self.finish_reason.map(str::to_string),
            ..Default::default()
        })
    }
}

fn run(text: String, finish_reason: Option<&'static str>) -> (Harness, AgentTurn, usize) {
    let calls = Arc::new(AtomicUsize::new(0));
    let h = Harness::with_seam(
        Box::new(FinishedBy { text, finish_reason, calls: Arc::clone(&calls) }),
        DEFAULT_CONCURRENCY,
    );
    h.create_agent("arch", "");
    let thread = h.seed_artifact_thread("spec.md", "Some artifact source here.");
    let turn = h
        .dispatch("arch", ConversationOrigin::of(&thread), &thread.comments[0].id)
        .expect("dispatch");
    let terminal = wait_for_terminal(&h, &turn.id);
    h.turns().join_turn_threads();
    let count = calls.load(Ordering::SeqCst);
    (h, terminal, count)
}

// CVL-FR-RLOV: a reply with text that the output limit cut is delivered with
// the fixed line after it, and a warning records its size.
#[test]
fn a_cut_reply_is_delivered_with_the_output_limit_line() {
    let text = said("The first half of a long answer");
    let (h, terminal, calls) = run(text.clone(), Some("length"));
    assert_eq!(terminal.state, AgentTurnState::Delivered);
    assert_eq!(calls, 1);
    let comments = &h.threads("spec.md")[0].comments;
    assert_eq!(comments[1].body, format!("{}\n\n{OUTPUT_LIMIT_LINE}", text.trim_end()));
    let record = wait_for_record(&terminal.id, "agent reply cut at the output limit");
    assert_eq!(record.level, LogLevel::Warn);
    let fields = serde_json::to_string(&record.fields).expect("fields");
    assert!(!fields.contains("first half"), "the record holds no text of the reply");
}

// CVL-FR-RLOV: a reply that ended for another reason gets no line.
#[test]
fn a_reply_that_the_model_ended_gets_no_line() {
    let text = said("A whole answer");
    let (h, terminal, _) = run(text.clone(), Some("stop"));
    assert_eq!(terminal.state, AgentTurnState::Delivered);
    assert_eq!(h.threads("spec.md")[0].comments[1].body, text);
}

// CVL-FR-RLOV, CVL-FR-18, AGC-FR-15: an empty reply that the output limit
// ended is `output_limit`, which the loop does not repeat and the author can
// retry.
#[test]
fn an_empty_cut_reply_fails_output_limit_and_is_not_repeated() {
    let (h, terminal, calls) = run(String::new(), Some("length"));
    assert_eq!(terminal.state, AgentTurnState::Failed);
    assert_eq!(terminal.failure.as_deref(), Some(FAIL_OUTPUT_LIMIT));
    assert_eq!(calls, 1, "the same budget is not spent again");
    assert!(is_recoverable(FAIL_OUTPUT_LIMIT));
    assert!(!is_repeated_automatically(FAIL_OUTPUT_LIMIT));
    assert_eq!(h.threads("spec.md")[0].comments.len(), 1, "nothing is appended");
}

// CVL-FR-UALC, CVL-FR-RLOV: an empty reply that ended for another reason is
// still `empty_reply`, which the loop repeats.
#[test]
fn an_empty_reply_of_another_reason_is_still_empty_reply() {
    let (_h, terminal, calls) = run(String::new(), Some("stop"));
    assert_eq!(terminal.failure.as_deref(), Some(FAIL_EMPTY_REPLY));
    assert!(calls > 1, "an empty reply is repeated");
}
