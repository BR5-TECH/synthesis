//! A reply with a diagram that does not draw goes back to the model before the
//! author gets it (`CVL-conversation-loop.md` CVL-FR-KGDP to CVL-FR-CUIB).

use super::*;
use crate::diagram_source::{broken_diagrams, broken_lines, BrokenDiagram};

/// CVL-FR-PFIN: the most correction messages of one turn.
const MAX_CORRECTIONS: usize = 2;

/// CVL-FR-EFYJ: what comes before the broken diagrams.
const BROKEN_PREFACE: &str = "The application did not post your reply, because a diagram in it does not draw. The author does not have the reply.";

/// CVL-FR-EFYJ: what comes after them.
const WRITE_AGAIN: &str = "Write the whole reply again, with each diagram correct and the rest as it was. Read the reference file of the diagram type in its skill when you are not sure of the syntax. Leave out a diagram that you cannot correct. Do not write about this correction.";

/// CVL-FR-EFYJ: the correction message for `broken`.
pub(super) fn correction_message(broken: &[BrokenDiagram]) -> String {
    format!("{BROKEN_PREFACE}\n\n{}\n\n{WRITE_AGAIN}", broken_lines(broken))
}

/// The corrections of one turn.
#[derive(Default)]
pub(super) struct DiagramCorrections {
    sent: usize,
    /// CVL-FR-PFIN: the last reply that was set aside. The turn delivers it when
    /// no later call gives an answer.
    kept: Option<ModelReply>,
}

impl DiagramCorrections {
    /// CVL-FR-KGDP: whether the final `reply` is set aside for a broken diagram.
    /// The reply and its correction are then in the exchange. `can_call` is
    /// false on the last call under the logical bound.
    pub(super) fn set_aside<R: tauri::Runtime>(
        &mut self,
        app: &tauri::AppHandle<R>,
        turns: &TurnRegistry,
        plan: &TurnPlan,
        conversation: &mut compaction::Conversation,
        reply: &ModelReply,
        can_call: bool,
    ) -> bool {
        // CVL-FR-HMDG: the author reads none of these as it stands.
        if plan.sub_agent.is_some()
            || groups::role_of(plan) == Some(GroupRole::Advisor)
            || plan_card::answer_is_discarded(plan)
        {
            return false;
        }
        let broken = broken_diagrams(&reply.text);
        if broken.is_empty() {
            return false;
        }
        let again = can_call && self.sent < MAX_CORRECTIONS;
        // CVL-FR-CUIB: the kinds and the counts, and never a source or a reason,
        // which can quote the source.
        let kinds: Vec<&str> = broken.iter().map(|b| b.kind.as_str()).collect();
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai, Domain::Backend],
            if again {
                "agent reply set aside for a broken diagram"
            } else {
                "agent reply delivered with a broken diagram"
            },
            log_fields! {
                "turnId" => &plan.turn_id,
                "agent" => &plan.agent.nickname,
                "agentId" => &plan.agent.id,
                "provider" => &plan.provider,
                "model" => &plan.agent.model_id,
                "brokenDiagrams" => broken.len(),
                "kinds" => kinds.join(","),
                "corrections" => self.sent,
            },
        );
        if !again {
            return false;
        }
        self.sent += 1;
        self.kept = Some(reply.clone());
        conversation.exchange.push(assistant_message(reply));
        conversation.exchange.push(rig::completion::Message::user(correction_message(&broken)));
        true
    }

    /// The author sent another message, so a reply from before it is no answer.
    pub(super) fn forget(&mut self) {
        self.kept = None;
    }

    /// CVL-FR-PFIN: the reply that the turn delivers in place of `end`. A
    /// cancelled turn delivers nothing.
    pub(super) fn answer_for(&mut self, end: &TurnEnd) -> Option<ModelReply> {
        match end {
            TurnEnd::Failed(_) | TurnEnd::TimedOut | TurnEnd::TlsUntrusted(_) => self.kept.take(),
            _ => None,
        }
    }
}
