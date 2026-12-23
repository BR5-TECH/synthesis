//! The turns that are over and still matter: the ones that wait for a reply
//! (AGC-FR-28), the ones the author may ask again (AGC-FR-31), and the image
//! notices (AGC-FR-39).

use super::*;

impl TurnRegistry {
    /// AGC-FR-29: retire what this conversation owed `agent_id`, because a fresh
    /// turn for it has just been dispatched here.
    ///
    /// The awaiting turn becomes `delivered` — it did deliver, its contribution
    /// being the question — and stops being outstanding. **No event is
    /// emitted**: a terminal event was already emitted for this turn when it
    /// ended awaiting a reply, and AGC-FR-21 allows exactly one. A consumer
    /// stays in step because it is itself the cause, having issued the dispatch
    /// that retired it.
    pub(in crate::agent_conversations) fn retire_awaiting(
        &self,
        agent_id: &str,
        origin: &ConversationOrigin,
    ) -> usize {
        let mut inner = self.lock();
        let ids: Vec<String> = inner
            .awaiting
            .values()
            .filter(|a| a.turn.agent_id == agent_id && &a.turn.origin == origin)
            .map(|a| a.turn.id.clone())
            .collect();
        for id in &ids {
            if let Some(awaiting) = inner.awaiting.remove(id) {
                let mut turn = awaiting.turn;
                turn.state = AgentTurnState::Delivered;
                inner.remember_terminated(turn);
            }
        }
        ids.len()
    }

    /// AGC-FR-TQLC: retire every registration outstanding on one **thread**,
    /// whichever agent holds it.
    ///
    /// [`retire_awaiting`](Self::retire_awaiting) retires the agent being
    /// dispatched to, which is right for an answer addressed to that agent. A
    /// question-set submission is not that: it may dispatch to a different agent
    /// than the one that asked, or to none at all, and the turn that asked is
    /// retired either way — it ended before there was an answer and is never
    /// resumed, re-entered, or continued.
    ///
    /// Silent for the reason its sibling is: the turn's terminal event has
    /// already been emitted, so this changes what the registry is holding rather
    /// than what any surface has been told.
    pub(in crate::agent_conversations) fn retire_awaiting_on_thread(
        &self,
        thread_id: &str,
    ) -> usize {
        let mut inner = self.lock();
        let ids: Vec<String> = inner
            .awaiting
            .values()
            .filter(|a| a.turn.origin.discussion_id() == thread_id)
            .map(|a| a.turn.id.clone())
            .collect();
        for id in &ids {
            if let Some(awaiting) = inner.awaiting.remove(id) {
                let mut turn = awaiting.turn;
                turn.state = AgentTurnState::Delivered;
                inner.remember_terminated(turn);
            }
        }
        ids.len()
    }

    /// AGC-FR-28: discard the registrations an agent is owed, because the agent
    /// is gone — deleted, or withdrawn from this project (AGR-FR-11, AGR-FR-15).
    ///
    /// An agent that is gone is owed nothing. Silent for the same reason
    /// [`retire_awaiting`](Self::retire_awaiting) is: the turn's terminal event
    /// has already been emitted.
    pub(in crate::agent_conversations) fn discard_awaiting_for_agent(
        &self,
        agent_id: &str,
        project_key: Option<&str>,
    ) -> usize {
        let mut inner = self.lock();
        let before = inner.awaiting.len();
        inner.awaiting.retain(|_, a| {
            a.turn.agent_id != agent_id || project_key.is_some_and(|key| a.project_key != key)
        });
        before - inner.awaiting.len()
    }

    /// AGC-FR-28: discard every registration, because the project is closing and
    /// holds no conversation for one to be owed in.
    pub(in crate::agent_conversations) fn clear_awaiting(&self) -> usize {
        let mut inner = self.lock();
        let count = inner.awaiting.len();
        inner.awaiting.clear();
        count
    }

    /// AGC-FR-31: enter a terminal recoverable failure as its conversation's
    /// current entry, displacing whatever stood there.
    ///
    /// Returns the turn as the registry now holds it — carrying
    /// `retry_permitted` — so the terminal event of AGC-FR-21 publishes the same
    /// thing `list_recoverable_agent_turn_failures` would return, and a consumer
    /// watching events and one reading the query can never disagree.
    pub(in crate::agent_conversations) fn remember_recoverable(
        &self,
        mut turn: AgentTurn,
        project_key: String,
    ) -> AgentTurn {
        turn.retry_permitted = true;
        let mut inner = self.lock();
        let key = turn.origin.discussion_id().to_string();
        // AGC-FR-SEZK: a registry entry holds no tool call and no key input. The
        // turn returned for the terminal event keeps them.
        let mut entry = turn.clone();
        entry.tool_calls.clear();
        // The displaced entry keeps its terminal state; only the offer moves.
        inner.recoverable.insert(key, Recoverable { turn: entry, project_key });
        turn
    }

    /// AGC-FR-31: the entries, most recently failed first.
    ///
    /// An `origin` narrows to that conversation; `None` returns every entry
    /// anywhere. A turn returned here is not outstanding, so `list_agent_turns`
    /// returns it under neither form.
    pub(in crate::agent_conversations) fn recoverable_failures(
        &self,
        origin: Option<&ConversationOrigin>,
    ) -> Vec<AgentTurn> {
        let inner = self.lock();
        let mut turns: Vec<AgentTurn> = inner
            .recoverable
            .values()
            .map(|entry| &entry.turn)
            .filter(|turn| origin.is_none_or(|o| &turn.origin == o))
            .cloned()
            .collect();
        // Registration order, as `in_flight` sorts: `ended_at` has one-second
        // resolution and would tie for two turns that failed together.
        turns.sort_by_key(|turn| std::cmp::Reverse(ordinal(&turn.id)));
        turns
    }

    /// AGC-FR-39: enter, replace, or retire this conversation's notice entry.
    ///
    /// A turn that omitted images **replaces** whatever stood there; one that
    /// carried its images successfully or carried none at all **retires** the
    /// entry. Either way this emits nothing of its own, on the same terms the
    /// recovery registry's own transitions emit nothing (AGC-FR-21).
    pub(in crate::agent_conversations) fn record_image_notice(
        &self,
        turn: &AgentTurn,
        project_key: &str,
    ) {
        let mut inner = self.lock();
        let key = turn.origin.discussion_id().to_string();
        if turn.images_omitted {
            // AGC-FR-SEZK: an entry holds no tool call and no key input.
            let mut entry = turn.clone();
            entry.tool_calls.clear();
            inner
                .image_notices
                .insert(key, Recoverable { turn: entry, project_key: project_key.to_string() });
        } else {
            inner.image_notices.remove(&key);
        }
    }

    /// AGC-FR-39: the notice entries, most recent first.
    ///
    /// An `origin` narrows to that conversation; `None` returns every entry
    /// anywhere. What a surface reads is the **current state** of a conversation
    /// rather than a history of it: at most one entry per conversation.
    pub(in crate::agent_conversations) fn image_notices(
        &self,
        origin: Option<&ConversationOrigin>,
    ) -> Vec<AgentTurn> {
        let inner = self.lock();
        let mut turns: Vec<AgentTurn> = inner
            .image_notices
            .values()
            .map(|entry| &entry.turn)
            .filter(|turn| origin.is_none_or(|o| &turn.origin == o))
            .cloned()
            .collect();
        turns.sort_by_key(|turn| std::cmp::Reverse(ordinal(&turn.id)));
        turns
    }

    /// AGC-FR-32: take the entry this turn id names, but **only** where it is
    /// still its conversation's current one.
    ///
    /// The check and the removal happen under one lock, so two retries issued
    /// together leave exactly one new turn: the loser finds nothing to take and
    /// is refused, exactly as a retry of a displaced turn is.
    pub(in crate::agent_conversations) fn take_recoverable(
        &self,
        turn_id: &str,
    ) -> Option<(AgentTurn, String)> {
        let mut inner = self.lock();
        let key = inner
            .recoverable
            .iter()
            .find(|(_, entry)| entry.turn.id == turn_id)
            .map(|(key, _)| key.clone())?;
        inner.recoverable.remove(&key).map(|entry| (entry.turn, entry.project_key))
    }

    /// AGC-FR-31: retire the entry a conversation holds, because a later
    /// **human** comment was appended to it.
    ///
    /// An agent-authored comment retires nothing, which is why this is called
    /// from the human write path alone: an agent answering elsewhere in the
    /// thread does not mean the author has stopped wanting the answer that
    /// failed.
    pub(in crate::agent_conversations) fn retire_recoverable(
        &self,
        thread_id: &str,
    ) -> Option<AgentTurn> {
        let mut inner = self.lock();
        inner.recoverable.remove(thread_id).map(|entry| entry.turn)
    }

    /// AGC-FR-31: discard the entries belonging to an agent that is gone, on the
    /// terms its awaiting registrations are discarded (AGR-FR-11, AGR-FR-15).
    pub(in crate::agent_conversations) fn discard_recoverable_for_agent(
        &self,
        agent_id: &str,
        project_key: Option<&str>,
    ) -> usize {
        let mut inner = self.lock();
        let before = inner.recoverable.len();
        inner.recoverable.retain(|_, entry| {
            entry.turn.agent_id != agent_id
                || project_key.is_some_and(|key| entry.project_key != key)
        });
        before - inner.recoverable.len()
    }

    /// AGC-FR-31: an offer to retry in a conversation that is gone with its note
    /// is an offer nothing could take (AGC-FR-30).
    pub(in crate::agent_conversations) fn discard_recoverable_for_note(
        &self,
        note_id: &str,
    ) -> usize {
        let mut inner = self.lock();
        let before = inner.recoverable.len();
        inner.recoverable.retain(|_, entry| origin_note_id(&entry.turn.origin) != Some(note_id));
        before - inner.recoverable.len()
    }

    /// AGC-FR-31: every entry, because the project is closing and holds no
    /// conversation for one to be offered in.
    pub(in crate::agent_conversations) fn clear_recoverable(&self) -> usize {
        let mut inner = self.lock();
        let count = inner.recoverable.len();
        inner.recoverable.clear();
        // AGC-FR-23 / AGC-FR-39: the notice registry is memory of the running
        // session on the same terms, and a project closing holds no conversation
        // for a notice to be read in.
        inner.image_notices.clear();
        count
    }

    /// AGC-FR-30: an author who deleted the note owes no answer, so what was
    /// parked for that conversation goes with it.
    pub(in crate::agent_conversations) fn discard_awaiting_for_note(&self, note_id: &str) -> usize {
        let mut inner = self.lock();
        let before = inner.awaiting.len();
        inner.awaiting.retain(|_, a| origin_note_id(&a.turn.origin) != Some(note_id));
        before - inner.awaiting.len()
    }
}
