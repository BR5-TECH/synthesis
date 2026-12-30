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
    /// CVL-FR-NMGL: the last reply with an answer beside its tool calls. It answers for an
    /// empty reply alone.
    beside: Option<ModelReply>,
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
        // LVT-FR-EYUC.
        plan.live.set_aside();
        self.sent += 1;
        self.kept = Some(reply.clone());
        // CVL-FR-NMGL: this reply is newer than the one beside a call.
        self.beside = None;
        conversation.exchange.push(assistant_message(reply));
        conversation.exchange.push(rig::completion::Message::user(correction_message(&broken)));
        true
    }

    /// The author sent another message, so a reply from before it is no answer.
    pub(super) fn forget(&mut self) {
        self.kept = None;
        self.beside = None;
    }

    /// CVL-FR-NMGL: keep a reply that asks for tools and holds an answer beside them. Only
    /// an answer has a spoken part, so a note about the work is not kept.
    pub(super) fn keep_beside(&mut self, reply: &ModelReply) {
        if comments::spoken_part(&reply.text).is_some() {
            self.beside = Some(ModelReply { tool_calls: Vec::new(), ..reply.clone() });
        }
    }

    /// CVL-FR-YHZB: keep the answer that a closing call gave beside its contributing call.
    /// The turn reads nothing after it, so it answers for each failure.
    pub(super) fn keep_closing(&mut self, reply: &ModelReply) {
        if comments::spoken_part(&reply.text).is_some() {
            self.kept = Some(ModelReply { tool_calls: Vec::new(), ..reply.clone() });
        }
    }

    /// CVL-FR-NMGL: whether an empty reply has an answer that stands for it.
    pub(super) fn answer_waits(&self) -> bool {
        self.beside.is_some()
    }

    /// CVL-FR-PFIN: the reply that the turn delivers in place of `end`. A
    /// cancelled turn delivers nothing, and neither does one with a steering
    /// message that it did not read: that message then gets a turn of its own.
    pub(super) fn answer_for(
        &mut self,
        turns: &TurnRegistry,
        plan: &TurnPlan,
        end: &TurnEnd,
    ) -> Option<ModelReply> {
        if turns.has_steering(&plan.turn_id) {
            return None;
        }
        self.kept_for(end)
    }

    fn kept_for(&mut self, end: &TurnEnd) -> Option<ModelReply> {
        match end {
            // CVL-FR-NMGL: the model said it all in an earlier reply.
            TurnEnd::Failed(FAIL_EMPTY_REPLY) if self.beside.is_some() => self.beside.take(),
            TurnEnd::Failed(_) | TurnEnd::TimedOut | TurnEnd::TlsUntrusted(_) => self.kept.take(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // CVL-FR-PFIN: a turn that fails or runs out of time delivers the reply that
    // it kept, one time. A cancelled turn, and one that read a later message of
    // the author, deliver nothing.
    #[test]
    fn a_kept_reply_answers_for_a_failure_alone() {
        let keeping = || DiagramCorrections {
            sent: 1,
            kept: Some(ModelReply { text: "kept".into(), ..Default::default() }),
            beside: None,
        };
        for (name, end, delivers) in [
            ("failed", TurnEnd::Failed(FAIL_UNREACHABLE), true),
            ("timed out", TurnEnd::TimedOut, true),
            ("cancelled", TurnEnd::Cancelled, false),
            ("panicked", TurnEnd::Panicked, false),
        ] {
            let mut corrections = keeping();
            assert_eq!(corrections.kept_for(&end).is_some(), delivers, "{name}");
        }
        let mut read = keeping();
        read.forget();
        assert!(read.kept_for(&TurnEnd::TimedOut).is_none());
    }

    // CVL-FR-NMGL: an answer beside a tool call answers for an empty reply alone, also where
    // an older reply was set aside for its diagram. A text with no spoken part is a note
    // about the work, and it is not kept. A later message of the author takes the reply away.
    #[test]
    fn an_answer_beside_a_call_answers_for_an_empty_reply() {
        let reply = |text: &str| ModelReply { text: text.into(), ..Default::default() };
        let answer = "Two relays. <spoken>Two.</spoken>";
        let empty = || TurnEnd::Failed(FAIL_EMPTY_REPLY);
        for (name, older, text, end, delivers) in [
            ("empty", None, answer, empty(), Some(answer)),
            ("unreachable", None, answer, TurnEnd::Failed(FAIL_UNREACHABLE), None),
            ("timed out", None, answer, TurnEnd::TimedOut, None),
            ("a note", None, "I look it up.", empty(), None),
            ("newer than a broken diagram", Some("broken"), answer, empty(), Some(answer)),
            ("a note after one", Some("broken"), "I look it up.", empty(), Some("broken")),
        ] {
            let mut corrections =
                DiagramCorrections { kept: older.map(reply), ..Default::default() };
            corrections.keep_beside(&reply(text));
            let kept = corrections.kept_for(&end).map(|kept| kept.text);
            assert_eq!(kept.as_deref(), delivers, "{name}");
        }
        let mut corrections = DiagramCorrections::default();
        corrections.keep_beside(&reply(answer));
        corrections.forget();
        assert!(!corrections.answer_waits() && corrections.kept_for(&empty()).is_none());
    }
}
