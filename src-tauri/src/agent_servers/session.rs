//! One session: what it shows of the discussions that its prompts went to
//! (APS-FR-LKLX, APS-FR-URSX, APS-FR-WFGW). It holds no socket and no protocol.

use std::collections::{HashMap, HashSet};

use super::{Outcome, Place, Posted, SessionEvent, ToolState};
use crate::agent_conversations::{AgentTurn, AgentTurnState, GroupRole, ToolCallState};
use crate::comments::{visible_body, Attachment, Discussion, Participant};

pub struct Session {
    pub project: String,
    pub place: Place,
    threads: HashMap<Place, String>,
    /// The comments that the client has.
    seen: HashSet<String>,
    /// The calls of each turn that runs.
    live: HashMap<String, HashMap<String, ToolState>>,
    ended: HashSet<String>,
    outcome: Outcome,
}

fn state_of(state: ToolCallState) -> ToolState {
    match state {
        ToolCallState::Running => ToolState::Running,
        ToolCallState::Done => ToolState::Done,
        ToolCallState::Failed => ToolState::Failed,
    }
}

impl Session {
    pub fn new(project: String) -> Self {
        Self {
            project,
            place: Place::Project,
            threads: HashMap::new(),
            seen: HashSet::new(),
            live: HashMap::new(),
            ended: HashSet::new(),
            outcome: Outcome::EndTurn,
        }
    }

    /// APS-FR-GXAI: a session on a discussion that exists, with what a load
    /// gives of it.
    pub fn resumed(project: String, discussion: &Discussion) -> (Self, Vec<SessionEvent>) {
        let mut session = Self::new(project);
        session.threads.insert(Place::Project, discussion.id.clone());
        let history = session.comments_of(discussion);
        (session, history)
    }

    /// A session on the discussion as it stands, whose comments the client does
    /// not get.
    pub fn joined(project: String, place: Place, discussion: &Discussion) -> Self {
        let mut session = Self::new(project);
        session.threads.insert(place.clone(), discussion.id.clone());
        session.place = place;
        session.comments_of(discussion);
        session
    }

    /// The discussion of the place where the prompts go now.
    pub fn thread(&self) -> Option<&str> {
        self.threads.get(&self.place).map(String::as_str)
    }

    fn holds(&self, discussion_id: &str) -> bool {
        self.threads.values().any(|id| id == discussion_id)
    }

    /// The comments of `discussion` that the client does not have yet. Text goes
    /// without its spoken part (APS-FR-QVWX).
    fn comments_of(&mut self, discussion: &Discussion) -> Vec<SessionEvent> {
        let mut out = Vec::new();
        for comment in &discussion.comments {
            if !self.seen.insert(comment.id.clone()) {
                continue;
            }
            let id = comment.id.clone();
            let text = visible_body(&comment.body).trim().to_string();
            out.push(match &comment.author {
                Participant::Human { .. } => SessionEvent::UserMessage { id, text },
                Participant::Agent { handle, model, .. } => SessionEvent::AgentMessage {
                    id,
                    agent: handle.clone(),
                    model: model.clone(),
                    text,
                    usage: comment.facts.usage,
                },
            });
            out.extend(comment.attachments.iter().filter_map(|attachment| match attachment {
                Attachment::AgentSurface { surface_id } => {
                    Some(SessionEvent::Panel { surface_id: surface_id.clone() })
                }
                _ => None,
            }));
        }
        out
    }

    /// The prompt became a comment. Where the session comes to a discussion that
    /// existed before, the client gets none of its earlier comments (APS-FR-DECV,
    /// AGS-FR-PDUM).
    pub fn posted(&mut self, posted: &Posted) -> Vec<SessionEvent> {
        if self.live.is_empty() {
            self.outcome = Outcome::EndTurn;
        }
        if !self.holds(&posted.discussion.id) {
            let comments = posted.discussion.comments.iter();
            let earlier = comments.take_while(|c| c.id != posted.comment_id);
            self.seen.extend(earlier.map(|c| c.id.clone()));
        }
        self.threads.insert(self.place.clone(), posted.discussion.id.clone());
        let mut out = self.comments_of(&posted.discussion);
        let was_idle = self.live.is_empty();
        for id in posted.turns.iter().flatten() {
            if !self.ended.contains(id) {
                self.live.entry(id.clone()).or_default();
            }
        }
        match (&posted.turns, self.live.is_empty()) {
            (Err(code), true) => out.push(SessionEvent::Idle(Outcome::Failed(code.clone()))),
            (_, true) => out.push(SessionEvent::Idle(self.outcome.clone())),
            (_, false) if was_idle => out.push(SessionEvent::TurnStarted),
            _ => {}
        }
        out
    }

    pub fn on_discussion(&mut self, discussion: &Discussion) -> Vec<SessionEvent> {
        if self.holds(&discussion.id) {
            self.comments_of(discussion)
        } else {
            Vec::new()
        }
    }

    /// APS-FR-GZQB, APS-FR-JVSG. At the end of a turn, `read` gives the
    /// discussion as it stands, because the event of its last comment can come
    /// later, and `waiting` what then waits for the author.
    pub fn on_turn(
        &mut self,
        turn: &AgentTurn,
        read: impl FnOnce() -> Option<Discussion>,
        waiting: impl FnOnce(&Discussion) -> String,
    ) -> Vec<SessionEvent> {
        // The calls of an advisor show on the turn that asked it.
        let advises = turn.group.as_ref().is_some_and(|g| g.role == GroupRole::Advisor);
        if advises || !self.holds(turn.origin.discussion_id()) || self.ended.contains(&turn.id) {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.live.is_empty() {
            self.outcome = Outcome::EndTurn;
            out.push(SessionEvent::TurnStarted);
        }
        let calls = self.live.entry(turn.id.clone()).or_default();
        for call in &turn.tool_calls {
            let state = state_of(call.state);
            let before = calls.insert(call.id.clone(), state);
            if before != Some(state) {
                out.push(SessionEvent::ToolCall {
                    id: format!("{}:{}", turn.id, call.id),
                    name: call.tool.clone(),
                    input: call.key_input.clone(),
                    state,
                    new: before.is_none(),
                });
            }
        }
        if turn.state == AgentTurnState::Running {
            return out;
        }
        if let Some(discussion) = read() {
            out.extend(self.comments_of(&discussion));
            if turn.state == AgentTurnState::AwaitingReply {
                let id = format!("{}:waiting", turn.id);
                let text = waiting(&discussion);
                // One question alone is a comment, and nothing else waits.
                let told = text.trim().is_empty();
                let last = discussion.comments.last().map(|c| visible_body(&c.body));
                let text = if told { last.unwrap_or_default().trim().to_string() } else { text };
                out.push(SessionEvent::Waiting { id, text, told });
            }
        }
        match turn.state {
            AgentTurnState::Failed => {
                let code = turn.failure.clone().unwrap_or_else(|| "failed".into());
                self.outcome = Outcome::Failed(code);
            }
            AgentTurnState::Cancelled if self.outcome == Outcome::EndTurn => {
                self.outcome = Outcome::Cancelled;
            }
            _ => {}
        }
        self.live.remove(&turn.id);
        self.ended.insert(turn.id.clone());
        if self.live.is_empty() {
            out.push(SessionEvent::Idle(self.outcome.clone()));
        }
        out
    }

    /// Whether the turn ran here and ended.
    pub fn has_ended(&self, turn_id: &str) -> bool {
        self.ended.contains(turn_id)
    }

    pub fn live_turns(&self) -> Vec<String> {
        self.live.keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_servers::fake_desk::{discussion, from_agent, from_author, turn};

    // APS-FR-DECV, AGS-FR-PDUM: the first prompt to a discussion that existed before tells
    // no comment from before its own. What comes in after it is told, also where it is there
    // already, and so is what comes in before a later prompt of the same session.
    #[test]
    fn a_session_gets_no_comment_from_before_it() {
        let old = [from_author("a1", "Before"), from_agent("a2", "Yes")];
        let ids = |events: &[SessionEvent]| -> Vec<String> {
            let id = |event: &SessionEvent| match event {
                SessionEvent::UserMessage { id, .. } | SessionEvent::AgentMessage { id, .. } => {
                    Some(id.clone())
                }
                _ => None,
            };
            events.iter().filter_map(id).collect()
        };
        let mut session = Session::new("p".into());
        session.place = Place::Floor;
        let with = |more: &[serde_json::Value]| discussion("floor", [&old[..], more].concat());
        let prompt = from_author("c1", "And now?");
        let posted = |thread: Discussion, id: &str| Posted {
            discussion: thread,
            comment_id: id.into(),
            turns: Ok(vec!["t1".into()]),
        };
        let quick = from_agent("b0", "I look.");
        let told = session.posted(&posted(with(&[prompt.clone(), quick.clone()]), "c1"));
        assert_eq!(ids(&told), ["c1", "b0"]);
        // Another client writes before the second prompt of this session.
        let later = [prompt, quick, from_agent("b1", "One waits."), from_author("c2", "Go on")];
        assert_eq!(ids(&session.posted(&posted(with(&later), "c2"))), ["b1", "c2"]);
    }

    // APS-FR-JVSG, AGS-FR-OKNG: one turn that failed is the outcome of all of them, in
    // each order, and it stands before a cancel.
    #[test]
    fn a_failure_is_the_outcome_of_all_turns() {
        let failed = || Outcome::Failed("unreachable".into());
        for (first, second, expected) in [
            ("delivered", "delivered", Outcome::EndTurn),
            ("failed", "delivered", failed()),
            ("delivered", "failed", failed()),
            ("cancelled", "failed", failed()),
            ("failed", "cancelled", failed()),
            ("cancelled", "delivered", Outcome::Cancelled),
        ] {
            let thread = discussion("d", Vec::new());
            let mut session = Session::joined("p".into(), Place::Project, &thread);
            session.posted(&Posted {
                discussion: thread,
                comment_id: "c1".into(),
                turns: Ok(vec!["t1".into(), "t2".into()]),
            });
            let mut end = |id, state| {
                let turn = turn(id, "d", state, serde_json::json!([]));
                session.on_turn(&turn, || None, |_| String::new())
            };
            assert_eq!(end("t1", first), [], "{first}, {second}: one turn runs");
            assert_eq!(end("t2", second), [SessionEvent::Idle(expected)], "{first}, {second}");
        }
    }

    // APS-FR-QVWX, AGS-FR-THFK: a question that is a comment waits too, with the text that
    // the client has.
    #[test]
    fn each_question_waits_for_the_author() {
        for (name, waiting, text, told) in [
            ("a question set", "1. Which day?", "1. Which day?", false),
            ("a question as a comment", " ", "CSV or JSON?", true),
        ] {
            let mut session =
                Session::joined("p".into(), Place::Project, &discussion("d", Vec::new()));
            let asked = "CSV or JSON? <spoken>Which one?</spoken>";
            let stands = discussion("d", vec![from_agent("c2", asked)]);
            let turn = turn("t1", "d", "awaiting_reply", serde_json::json!([]));
            let events = session.on_turn(&turn, || Some(stands), |_| waiting.into());
            let id = "t1:waiting".to_string();
            assert_eq!(
                events[2..],
                [
                    SessionEvent::Waiting { id, text: text.into(), told },
                    SessionEvent::Idle(Outcome::EndTurn)
                ],
                "{name}"
            );
        }
    }
}
