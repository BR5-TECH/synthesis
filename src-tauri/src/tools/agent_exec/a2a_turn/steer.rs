//! Run steering on an A2A turn (`../core/RST-run-steering.md`): a new task in
//! the same context for each steering message (EAA-FR-EJYQ, EAA-FR-RYPM,
//! RST-FR-HQZO, RST-FR-GFPS, RST-FR-ZNEV, RST-FR-SXBO).

use super::super::acp_turn::emit::CHANNEL_EXECUTOR;
use super::super::acp_turn::ProtocolCollaborators;
use super::super::descriptor::ActivityKind;
use super::super::live_turn::{steering_summary, SteeringMessage};
use super::super::TurnKind;
use super::message::{self, Target};
use super::outcome::StreamEnd;
use super::turn::{cancel, start, Follow, Followed, SEND};
use super::view::{self, TaskView};
use crate::log_fields;
use crate::logging::{LogLevel, LogSink};
use crate::protocol_exec::a2a::A2aClient;

/// What a steering task is built from.
pub(super) struct Steering<'a> {
    pub collaborators: &'a ProtocolCollaborators,
    /// EAA-FR-LJAW: the task document, which every task of the turn holds.
    pub document: &'a [u8],
    pub turn_kind: TurnKind,
    pub skill_id: Option<&'a str>,
}

/// EAA-FR-EJYQ, EAA-FR-RYPM: the target of a steering task: the same
/// context, with the task before it as its reference.
pub(super) fn steering_target(view: &TaskView) -> Target {
    Target {
        context_id: view.context_id.clone(),
        task_id: None,
        reference_task_ids: view.task_id.iter().cloned().collect(),
    }
}

/// EAA-FR-EJYQ, EAA-FR-RYPM: follow the turn's tasks until no steering
/// message is left to send. An `interrupt` message cancels the live task. An
/// `after_step` message waits until the task is `TASK_STATE_COMPLETED`; a
/// task that ends any other way leaves it queued. The end of the last task
/// is the turn's end, and its view gives the answer.
pub(super) async fn steered<S: LogSink + Clone + Send + Sync + 'static>(
    client: &mut A2aClient,
    follow: &mut Follow<'_, S>,
    mut followed: Followed,
    steering: Steering<'_>,
) -> StreamEnd {
    loop {
        let message = match followed {
            Followed::Interrupted(message) => {
                cancel(
                    client,
                    &follow.view,
                    follow.emitter,
                    steering.collaborators.a2a_cancel_grace,
                )
                .await;
                message
            }
            Followed::End(StreamEnd::Settled)
                if follow.view.state.as_deref() == Some(view::COMPLETED) =>
            {
                match follow.inbox.and_then(|inbox| inbox.take(true)) {
                    Some(message) => message,
                    None => return StreamEnd::Settled,
                }
            }
            Followed::End(end) => return end,
        };
        follow.emitter.flush_message();
        let target = steering_target(&follow.view);
        let params = message::build(
            &message.text,
            steering.document,
            &target,
            steering.turn_kind,
            steering.skill_id,
        );
        delivered(follow, &message);
        let opened = tokio::select! {
            biased;
            _ = follow.stop.stopped() => return StreamEnd::Stopped,
            opened = start(client, SEND, params) => opened,
        };
        let Ok((stream, first)) = opened else {
            follow.emitter.record(
                LogLevel::Warn,
                "a2a steering task could not start",
                SEND,
                "refused",
                log_fields! { "steering_id" => message.id.as_str() },
            );
            return StreamEnd::Lost;
        };
        // EAA-FR-RYPM: the answer is the envelope of the last task.
        follow.view = TaskView::default();
        followed = follow
            .follow(client, stream, first, &steering.collaborators.a2a_resubscribe_delays)
            .await;
    }
}

/// RST-FR-SXBO: one `steering` activity, and one log record that holds no
/// text (EAA-FR-GVTB).
fn delivered<S: LogSink + Clone + Send + Sync + 'static>(
    follow: &Follow<'_, S>,
    message: &SteeringMessage,
) {
    let summary = steering_summary(message);
    follow.emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Steering, &summary, &summary);
    follow.emitter.record(
        LogLevel::Info,
        "a2a steering message sent",
        SEND,
        "delivered",
        log_fields! { "steering_id" => message.id.as_str(), "mode" => message.mode.as_str() },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAA-FR-EJYQ, EAA-FR-RYPM: a steering task stays in the context and
    // names the task before it.
    #[test]
    fn a_steering_task_names_the_task_before_it() {
        let view = TaskView {
            task_id: Some("task-1".into()),
            context_id: Some("ctx-1".into()),
            ..TaskView::default()
        };
        let target = steering_target(&view);
        assert_eq!(target.context_id.as_deref(), Some("ctx-1"));
        assert_eq!(target.task_id, None);
        assert_eq!(target.reference_task_ids, vec!["task-1".to_string()]);
    }
}
