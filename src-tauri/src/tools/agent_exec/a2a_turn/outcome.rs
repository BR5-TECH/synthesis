//! The result of an A2A turn (EAA-FR-FYWE, EAA-FR-MOQK, EAA-FR-BGSI,
//! EAA-FR-PCVY, EAA-FR-IXQA, EAA-FR-DHKT, EAA-FR-ZGLC).

use std::time::Instant;

use serde_json::{json, Value};

use super::super::acp_turn::outcome::{read_answer, retryable_failure, AUTH_REQUIRED_FAILURE};
use super::super::acp_turn::stop::StopCause;
use super::super::protocol::{self, AgentEscalation, EnvelopeInvalid, ResultContract, SessionRef};
use super::super::runtime::CapturedStream;
use super::super::{AgentExecution, ProcessOutcome};
use super::view::{self, data_parts, message_text, TaskView};

/// EAA-FR-ZGLC: the code of a stream that did not settle.
pub(super) const STREAM_LOST: &str = "stream_lost";

/// EAA-FR-BGSI: the prefix of a rejected task's failure.
pub(super) const REJECTED_PREFIX: &str = "agent rejected the task:";

/// How the stream of the turn ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StreamEnd {
    /// A terminal or an interrupted state, or a message with no task.
    Settled,
    /// The stream closed, and neither the resubscriptions nor `GetTask`
    /// settled the task (EAA-FR-ZGLC).
    Lost,
    /// The turn stopped (EAA-FR-UJOB).
    Stopped,
}

/// EAA-FR-DHKT: the session of every result.
pub(super) fn session_of(view: &TaskView, backend_id: &str) -> Option<SessionRef> {
    let session = SessionRef {
        session_id: view.context_id.clone(),
        continuation_token: view.task_id.clone(),
        vendor: Some(super::vendor_of(backend_id)),
    }
    .sanitized();
    (!session.is_empty()).then_some(session)
}

/// EAA-FR-FYWE: the envelope of the last data part that decodes as one.
fn envelope_in_data(
    holders: &[&Value],
    contract: Option<ResultContract>,
) -> Option<protocol::AgentResponseEnvelope> {
    for holder in holders.iter().rev() {
        for data in data_parts(holder).iter().rev() {
            if let Ok(envelope) = read_answer(&data.to_string(), contract) {
                return Some(envelope);
            }
        }
    }
    None
}

/// EAA-FR-IXQA: the escalation of an input-required status.
fn escalation(
    status_message: Option<&Value>,
) -> Result<protocol::AgentResponseEnvelope, EnvelopeInvalid> {
    let message = status_message.cloned().unwrap_or(Value::Null);
    let from_data = data_parts(&message)
        .into_iter()
        .rev()
        .find_map(|data| serde_json::from_value::<AgentEscalation>(data).ok());
    let escalation = match from_data {
        Some(escalation) => serde_json::to_value(escalation).unwrap_or(Value::Null),
        None => {
            let text = message_text(&message);
            let text =
                if text.trim().is_empty() { "The agent asks for input.".to_string() } else { text };
            json!({ "reason": text, "questions": [{ "question": text, "options": [] }] })
        }
    };
    let envelope = json!({
        "protocol_version": protocol::PROTOCOL_VERSION,
        "outcome": "escalation_required",
        "summary": "The remote agent asks for input before it continues.",
        "escalation": escalation,
    });
    protocol::decode_envelope(&envelope.to_string())
}

/// What the result is built from.
pub(super) struct A2aEnd<'a> {
    pub view: &'a TaskView,
    pub end: StreamEnd,
    pub stop: Option<StopCause>,
    pub backend_id: &'a str,
    pub contract: Option<ResultContract>,
    pub started: Instant,
}

/// The result of a turn that ended. `secrets` are masked from every
/// failure text.
pub(super) fn execution(end: A2aEnd<'_>, secrets: &[&str]) -> AgentExecution {
    let view = end.view;
    let answer = view.agent_text.clone().unwrap_or_default();
    let base = AgentExecution {
        process_outcome: ProcessOutcome::Terminated,
        exit_code: None,
        response: None,
        stdout: CapturedStream { bytes: answer.clone().into_bytes(), truncated: view.truncated },
        stderr: CapturedStream::default(),
        duration_ms: end.started.elapsed().as_millis() as u64,
        resume_unavailable: false,
        session: session_of(view, end.backend_id),
        refusal: None,
        vendor_failure: None,
        container_removed: true,
    };
    let with = |process_outcome: ProcessOutcome| AgentExecution { process_outcome, ..base.clone() };
    let stopped = |cause: Option<StopCause>| match cause {
        Some(StopCause::TimedOut) => with(ProcessOutcome::Timeout),
        _ => with(ProcessOutcome::Cancelled),
    };
    let non_zero = |message: &str| AgentExecution {
        exit_code: Some(1),
        vendor_failure: protocol::vendor_failure_line(message, secrets),
        ..with(ProcessOutcome::NonZeroExit)
    };
    let read = |result: Result<protocol::AgentResponseEnvelope, EnvelopeInvalid>| match result {
        Ok(envelope) => {
            AgentExecution { response: Some(envelope), ..with(ProcessOutcome::Completed) }
        }
        Err(reason) => AgentExecution {
            refusal: Some(reason),
            ..with(ProcessOutcome::InvalidStructuredOutput)
        },
    };
    let status_text = view.status_message.as_ref().map(message_text).unwrap_or_default();

    match end.end {
        StreamEnd::Stopped => return stopped(end.stop),
        StreamEnd::Lost if end.stop.is_some() => return stopped(end.stop),
        StreamEnd::Lost => {
            return AgentExecution {
                response: Some(retryable_failure(STREAM_LOST)),
                ..with(ProcessOutcome::Completed)
            }
        }
        StreamEnd::Settled => {}
    }
    // EAA-FR-FYWE: the answer of a completed task or of a bare message.
    let completed = || {
        let mut holders: Vec<&Value> = view.artifacts.iter().map(|(_, a)| a).collect();
        if let Some(direct) = &view.direct {
            holders.push(direct);
        }
        if let Some(envelope) = envelope_in_data(&holders, end.contract) {
            return read(Ok(envelope));
        }
        if view.truncated {
            return read(Err(EnvelopeInvalid::OutputTruncated));
        }
        read(read_answer(&answer, end.contract))
    };
    if view.direct.is_some() {
        return completed();
    }
    match view.state.as_deref().unwrap_or_default() {
        view::COMPLETED => completed(),
        view::FAILED => {
            let text = if status_text.is_empty() { "the agent task failed" } else { &status_text };
            non_zero(text)
        }
        view::REJECTED => non_zero(&format!("{REJECTED_PREFIX} {status_text}")),
        view::AUTH_REQUIRED => non_zero(AUTH_REQUIRED_FAILURE),
        // EAA-FR-PCVY: a cancellation the executor asked for is `cancelled`.
        view::CANCELED if end.stop.is_some() => stopped(end.stop),
        view::CANCELED => with(ProcessOutcome::Terminated),
        view::INPUT_REQUIRED => read(escalation(view.status_message.as_ref())),
        _ => with(ProcessOutcome::Terminated),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::agent_exec::protocol::AgentOutcome;

    const ENVELOPE: &str =
        r#"{"protocol_version":1,"outcome":"success","summary":"done","result":{}}"#;

    fn view_with(state: &str, message: Option<Value>) -> TaskView {
        TaskView {
            task_id: Some("t1".into()),
            context_id: Some("ctx".into()),
            state: Some(state.into()),
            status_message: message,
            ..TaskView::default()
        }
    }

    fn agent_message(parts: Value) -> Value {
        json!({ "messageId": "m", "role": "ROLE_AGENT", "parts": parts })
    }

    fn run(view: &TaskView, end: StreamEnd, stop: Option<StopCause>) -> AgentExecution {
        execution(
            A2aEnd { view, end, stop, backend_id: "b1", contract: None, started: Instant::now() },
            &["sekrit-bearer-value"],
        )
    }

    // EAA-FR-FYWE, EAA-FR-DHKT: a completed task reads the last artifact data
    // part that decodes as an envelope, and the session holds the context, the
    // task, and the vendor.
    #[test]
    fn a_completed_task_reads_the_last_envelope_artifact() {
        let mut view = view_with(view::COMPLETED, None);
        let envelope: Value = serde_json::from_str(ENVELOPE).unwrap();
        let mut later = envelope.clone();
        later["summary"] = json!("later");
        view.artifacts = vec![
            ("a1".into(), json!({ "artifactId": "a1", "parts": [{ "data": envelope }] })),
            (
                "a2".into(),
                json!({ "artifactId": "a2", "parts": [{ "data": later }, { "data": { "x": 1 } }] }),
            ),
        ];
        let done = run(&view, StreamEnd::Settled, None);
        assert_eq!(done.process_outcome, ProcessOutcome::Completed);
        assert_eq!(done.response.unwrap().summary, "later");
        let session = done.session.unwrap();
        assert_eq!(session.session_id.as_deref(), Some("ctx"));
        assert_eq!(session.continuation_token.as_deref(), Some("t1"));
        assert_eq!(session.vendor.as_deref(), Some("a2a:b1"));
    }

    // EAA-FR-FYWE: with no envelope artifact, the last agent text is read on
    // the Codex terms; an answer that does not decode is refused.
    #[test]
    fn a_completed_task_falls_back_to_the_agent_text() {
        let mut view = view_with(view::COMPLETED, None);
        view.agent_text = Some(format!("Done.\n{ENVELOPE}"));
        assert_eq!(run(&view, StreamEnd::Settled, None).process_outcome, ProcessOutcome::Completed);
        view.agent_text = Some("I did it.".into());
        let refused = run(&view, StreamEnd::Settled, None);
        assert_eq!(refused.process_outcome, ProcessOutcome::InvalidStructuredOutput);
        assert_eq!(refused.refusal, Some(EnvelopeInvalid::Malformed));
    }

    // EAA-FR-MOQK, EAA-FR-BGSI: failed, rejected, and auth-required tasks
    // are non-zero exits with their failure lines, masked. The secret is on
    // the line that is kept, so the mask is what removes it.
    #[test]
    fn failed_rejected_and_auth_required_tasks_are_non_zero_exits() {
        let failed = run(
            &view_with(
                view::FAILED,
                Some(agent_message(json!([{ "text": "boom sekrit-bearer-value\nmore" }]))),
            ),
            StreamEnd::Settled,
            None,
        );
        assert_eq!(failed.process_outcome, ProcessOutcome::NonZeroExit);
        assert_eq!(failed.exit_code, Some(1));
        let line = failed.vendor_failure.unwrap();
        assert!(!line.contains('\n'));
        // The secret is on the first line, which is kept: it is masked.
        assert!(line.starts_with("boom "), "{line}");
        assert!(!line.contains("sekrit-bearer-value"), "{line}");
        let rejected = run(
            &view_with(view::REJECTED, Some(agent_message(json!([{ "text": "out of scope" }])))),
            StreamEnd::Settled,
            None,
        );
        assert!(rejected.vendor_failure.unwrap().starts_with(REJECTED_PREFIX));
        let auth = run(&view_with(view::AUTH_REQUIRED, None), StreamEnd::Settled, None);
        assert_eq!(auth.process_outcome, ProcessOutcome::NonZeroExit);
        assert_eq!(auth.vendor_failure.as_deref(), Some(AUTH_REQUIRED_FAILURE));
    }

    // EAA-FR-PCVY, EAA-FR-UJOB: a cancellation the executor did not ask for
    // is `terminated`; one it asked for is `cancelled`, and the time limit is
    // `timeout`.
    #[test]
    fn cancellations_follow_who_asked() {
        let view = view_with(view::CANCELED, None);
        assert_eq!(
            run(&view, StreamEnd::Settled, None).process_outcome,
            ProcessOutcome::Terminated
        );
        assert_eq!(
            run(&view, StreamEnd::Settled, Some(StopCause::Cancelled)).process_outcome,
            ProcessOutcome::Cancelled
        );
        assert_eq!(
            run(&view, StreamEnd::Stopped, Some(StopCause::TimedOut)).process_outcome,
            ProcessOutcome::Timeout
        );
    }

    // EAA-FR-IXQA, ESU-FR-GGKI: input required is a completed escalation;
    // a data part that decodes as an escalation gives its questions, and
    // otherwise the text is the reason and one question with no options.
    #[test]
    fn input_required_is_an_escalation() {
        let data = json!({ "reason": "Which database?", "questions": [
            { "question": "Postgres or MySQL?", "options": [
                { "answer": "Postgres", "summary": "Use Postgres", "description": "The default." }
            ] }
        ]});
        let view = view_with(
            view::INPUT_REQUIRED,
            Some(agent_message(json!([{ "text": "I need input" }, { "data": data }]))),
        );
        let asked = run(&view, StreamEnd::Settled, None);
        assert_eq!(asked.process_outcome, ProcessOutcome::Completed);
        let envelope = asked.response.unwrap();
        assert_eq!(envelope.outcome, AgentOutcome::EscalationRequired);
        let escalation = envelope.escalation.unwrap();
        assert_eq!(escalation.reason, "Which database?");
        assert_eq!(escalation.questions[0].options.len(), 1);
        assert_eq!(asked.session.unwrap().continuation_token.as_deref(), Some("t1"));

        let plain = view_with(
            view::INPUT_REQUIRED,
            Some(agent_message(json!([{ "text": "Which branch should I use?" }]))),
        );
        let escalation =
            run(&plain, StreamEnd::Settled, None).response.unwrap().escalation.unwrap();
        assert_eq!(escalation.reason, "Which branch should I use?");
        assert_eq!(escalation.questions.len(), 1);
        assert!(escalation.questions[0].options.is_empty());
    }

    // EAA-FR-ZGLC: a stream that did not settle is a retryable failure.
    #[test]
    fn a_lost_stream_is_a_retryable_failure() {
        let lost = run(&view_with(view::WORKING, None), StreamEnd::Lost, None);
        assert_eq!(lost.process_outcome, ProcessOutcome::Completed);
        let failure = lost.response.unwrap().failure.unwrap();
        assert_eq!(failure.code, STREAM_LOST);
        assert!(failure.retryable);
    }

    // EAA-FR-XNRD: a bare message answers the turn.
    #[test]
    fn a_bare_message_is_the_answer() {
        let view = TaskView {
            context_id: Some("c".into()),
            direct: Some(agent_message(json!([{ "text": ENVELOPE }]))),
            agent_text: Some(ENVELOPE.into()),
            ..TaskView::default()
        };
        let done = run(&view, StreamEnd::Settled, None);
        assert_eq!(done.process_outcome, ProcessOutcome::Completed);
        let session = done.session.unwrap();
        assert_eq!(session.session_id.as_deref(), Some("c"));
        assert_eq!(session.continuation_token, None);
    }
}
