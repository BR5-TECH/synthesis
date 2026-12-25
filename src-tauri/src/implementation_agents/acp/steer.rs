//! Run steering on an ACP turn (`../core/RST-run-steering.md`): the prompts
//! of one session, the first prompt and one prompt for each steering message
//! (EAP-FR-VAPX, EAP-FR-IQKG, RST-FR-HQZO, RST-FR-GFPS, RST-FR-ZNEV,
//! RST-FR-SXBO).

use std::time::Duration;

use serde_json::{json, Value};

use super::super::connected::emit::CHANNEL_EXECUTOR;
use super::super::{steering_summary, ActivityKind, SteeringInbox, SteeringMessage};
use super::client::TurnState;
use super::outcome::PromptEnd;
use super::turn::{prompt, Prompted};
use crate::log_fields;
use crate::logging::{LogLevel, LogSink};
use crate::protocol_exec::acp::jsonrpc::JsonRpcConnection;

/// The stop reason of a prompt that ended normally.
const END_TURN: &str = "end_turn";

/// EAP-FR-VAPX: the blocks of a steering prompt: the text as one `text`
/// block.
pub(super) fn steering_blocks(message: &SteeringMessage) -> Value {
    json!([{ "type": "text", "text": message.prompt() }])
}

/// RST-FR-SXBO: one `steering` activity, and one log record that holds no
/// text (EAP-FR-QWOG).
fn delivered<S: LogSink + Clone + Send + Sync + 'static>(
    state: &TurnState<S>,
    message: &SteeringMessage,
) -> Value {
    let summary = steering_summary(message);
    state.emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Steering, &summary, &summary);
    state.emitter.record(
        LogLevel::Info,
        "acp steering message sent",
        "session/prompt",
        "delivered",
        log_fields! { "steering_id" => message.id.as_str(), "mode" => message.mode.as_str() },
    );
    steering_blocks(message)
}

/// EAP-FR-HCSR, EAP-FR-VAPX, EAP-FR-IQKG: send `blocks` as the first prompt,
/// then each steering message as a prompt of the same session. An
/// `interrupt` message stops the live prompt. An `after_step` message waits
/// until a prompt ends with `end_turn`. The end of the last prompt is the
/// turn's end, and its answer is the turn's answer (EAP-FR-FKAI).
pub(super) async fn prompts<S: LogSink + Clone + Send + Sync + 'static>(
    connection: &mut JsonRpcConnection,
    state: &TurnState<S>,
    session_id: &str,
    first: Value,
    grace: Duration,
    inbox: Option<&dyn SteeringInbox>,
) -> PromptEnd {
    let mut blocks = first;
    loop {
        state.begin_prompt();
        let prompted = prompt(connection, &state.stop, session_id, blocks, grace, inbox).await;
        let message = match prompted {
            // RST-FR-HQZO: the interrupted prompt returned, so the message
            // goes next. A prompt that did not return ends the turn.
            Prompted::Interrupted(message, PromptEnd::Returned(_)) => message,
            Prompted::Interrupted(_, end) => return end,
            // RST-FR-GFPS, RST-FR-ZNEV: after a normal end, the next queued
            // message: an `interrupt` one first, then `after_step` ones in
            // submission order.
            Prompted::End(PromptEnd::Returned(reason)) if reason == END_TURN => {
                match inbox.and_then(|inbox| inbox.take(true)) {
                    Some(message) => message,
                    None => return PromptEnd::Returned(reason),
                }
            }
            Prompted::End(end) => return end,
        };
        blocks = delivered(state, &message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::implementation_agents::SteeringMode;

    // EAP-FR-VAPX, RST-FR-GQSE: a steering prompt holds the text as one `text` block.
    #[test]
    fn a_steering_prompt_is_one_text_block() {
        let message = SteeringMessage {
            by: Default::default(),
            id: "s1".into(),
            text: "Use the other API.".into(),
            mode: SteeringMode::Interrupt,
        };
        let blocks = steering_blocks(&message);
        assert_eq!(blocks, json!([{ "type": "text", "text": "Use the other API." }]));
        // RST-FR-GQSE: a text of the Maintainer says that it is no decision of
        // the author.
        let by = crate::implementation_agents::SteeringSender::Maintainer;
        let blocks = steering_blocks(&SteeringMessage { by, ..message });
        let text = blocks[0]["text"].as_str().unwrap();
        assert!(text.contains("no decision of the author"), "{text}");
        assert!(text.ends_with("\n\nUse the other API."), "{text}");
    }

    // RST-FR-SXBO: the summary names the mode and holds the first 200
    // characters of the text.
    #[test]
    fn the_steering_summary_names_the_mode_and_cuts_the_text() {
        let message = SteeringMessage {
            by: Default::default(),
            id: "s1".into(),
            text: "ä".repeat(250),
            mode: SteeringMode::AfterStep,
        };
        let summary = steering_summary(&message);
        assert!(summary.starts_with("after_step: "));
        assert_eq!(summary.chars().count(), "after_step: ".len() + 200);
    }
}
