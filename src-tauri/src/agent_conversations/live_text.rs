//! The live text of a turn (`LVT-live-text.md`): the answer as the model writes it, as
//! AG-UI 1.0 events. It is only a view: nothing here changes a turn.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::*;
use crate::project_scope::events::EmitToProject as _;

pub(super) mod one_piece;
pub(super) mod openrouter;
pub(super) mod stream;
mod visible;

use crate::agui_events::{Event, LiveBatch, Outcome, Role, PROTOCOL_VERSION};

/// LVT contract surface: `"agent live text"`.
pub const LIVE_TEXT: &str = "agent-live-text";

/// LVT-FR-URRF.
const BETWEEN_BATCHES: Duration = Duration::from_millis(80);

type Send_ = Box<dyn Fn(&LiveBatch) + Send + Sync>;

/// LVT-FR-QTHD: the run of one turn. A turn with no preview has one that sends
/// nothing (LVT-FR-ZHLL).
pub(super) struct LiveRun(Option<Arc<Shared>>);

struct Shared {
    turn_id: String,
    discussion_id: String,
    send: Send_,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    number: u64,
    started: bool,
    /// How many messages the run has had.
    messages: usize,
    /// The text of the call that runs now, as the model wrote it.
    raw: String,
    /// The tool calls that have no result yet.
    calls: Vec<String>,
    /// What was sent of the message that is shown, or `None` where none is.
    sent: Option<String>,
    open: bool,
    /// LVT-FR-CYTT: the reasoning that was not sent yet.
    thought: String,
    /// The id of the reasoning message that is open.
    thinking: Option<String>,
    thoughts: usize,
    last: Option<Instant>,
    chars: usize,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn message_id(&self, state: &State) -> String {
        format!("{}-m{}", self.turn_id, state.messages)
    }

    fn thread_id(&self) -> String {
        format!("live:{}", self.turn_id)
    }

    /// LVT-FR-STNQ.
    fn batch(&self, state: &mut State, mut events: Vec<Event>) {
        if events.is_empty() {
            return;
        }
        if !std::mem::replace(&mut state.started, true) {
            let started = Event::RunStarted {
                thread_id: self.thread_id(),
                run_id: self.turn_id.clone(),
                protocol_version: PROTOCOL_VERSION.to_string(),
            };
            events.insert(0, started);
        }
        let batch = LiveBatch {
            turn_id: self.turn_id.clone(),
            discussion_id: self.discussion_id.clone(),
            number: state.number,
            events,
        };
        state.number += 1;
        state.last = Some(Instant::now());
        (self.send)(&batch);
    }

    /// The events that bring the reader from what was sent to what shows now.
    fn grow(&self, state: &mut State, whole: bool) -> Vec<Event> {
        let now = visible::visible(&state.raw, whole);
        let mut events = Vec::new();
        // A later text can only add to an earlier one. Where it does not, as with a
        // sample of a tag in code, the message starts again.
        if state.sent.as_ref().is_some_and(|sent| !now.starts_with(sent.as_str())) {
            events.extend(self.take_away(state));
        }
        let sent = state.sent.as_ref().map_or(0, String::len);
        if now.len() == sent {
            return events;
        }
        if state.sent.is_none() {
            state.messages += 1;
            state.open = true;
            let message_id = self.message_id(state);
            events.push(Event::TextMessageStart { message_id, role: Role::Assistant, name: None });
        }
        let delta = now[sent..].to_string();
        state.chars += delta.chars().count();
        events.push(Event::TextMessageContent { message_id: self.message_id(state), delta });
        state.sent = Some(now);
        events
    }

    /// LVT-FR-CYTT: the events that send the reasoning that waits.
    fn think(&self, state: &mut State) -> Vec<Event> {
        let delta = std::mem::take(&mut state.thought);
        if delta.is_empty() {
            return Vec::new();
        }
        let mut events = Vec::new();
        let message_id = match &state.thinking {
            Some(id) => id.clone(),
            None => {
                state.thoughts += 1;
                let id = format!("{}-r{}", self.turn_id, state.thoughts);
                state.thinking = Some(id.clone());
                let role = Role::Reasoning;
                events.push(Event::ReasoningMessageStart { message_id: id.clone(), role });
                id
            }
        };
        events.push(Event::ReasoningMessageContent { message_id, delta });
        events
    }

    /// LVT-FR-CYTT: the rest of the reasoning, and its end.
    fn end_thought(&self, state: &mut State) -> Vec<Event> {
        let mut events = self.think(state);
        let open = state.thinking.take();
        events.extend(open.map(|message_id| Event::ReasoningMessageEnd { message_id }));
        events
    }

    /// LVT-FR-CYTT.
    fn activity(&self, text: &str) -> Event {
        Event::ActivitySnapshot {
            message_id: format!("{}-activity", self.turn_id),
            activity_type: "remote-activity".to_string(),
            content: serde_json::json!({ "text": text }),
            replace: true,
        }
    }

    fn close(&self, state: &mut State) -> Option<Event> {
        let open = std::mem::replace(&mut state.open, false);
        open.then(|| Event::TextMessageEnd { message_id: self.message_id(state) })
    }

    /// LVT-FR-XXBK: the tools of the reply before ended.
    fn results(&self, state: &mut State) -> Vec<Event> {
        let calls = std::mem::take(&mut state.calls);
        let result = |tool_call_id: String| Event::ToolCallResult {
            message_id: format!("{tool_call_id}-r"),
            tool_call_id,
            content: String::new(),
        };
        calls.into_iter().map(result).collect()
    }

    /// LVT-FR-EYUC, LVT-FR-EBJJ.
    fn take_away(&self, state: &mut State) -> Vec<Event> {
        let mut events: Vec<Event> = self.close(state).into_iter().collect();
        if state.sent.take().is_some() {
            events.push(Event::MessagesSnapshot { messages: Vec::new() });
        }
        events
    }
}

impl LiveRun {
    pub(super) fn none() -> LiveRun {
        LiveRun(None)
    }

    /// The run of the turn `turn_id`, whose batches go to the windows of its project.
    pub(super) fn of<R: tauri::Runtime>(
        app: &tauri::AppHandle<R>,
        turn_id: &str,
        discussion_id: &str,
    ) -> LiveRun {
        let app = app.clone();
        LiveRun::sending(
            turn_id,
            discussion_id,
            Box::new(move |batch| {
                let _ = app.emit_project(LIVE_TEXT, batch.clone());
            }),
        )
    }

    fn sending(turn_id: &str, discussion_id: &str, send: Send_) -> LiveRun {
        LiveRun(Some(Arc::new(Shared {
            turn_id: turn_id.to_string(),
            discussion_id: discussion_id.to_string(),
            send,
            state: Mutex::default(),
        })))
    }

    /// Before each model call: what an earlier call showed is set aside. Answers where
    /// the text of the call goes, or `None` where `shows` is false or the turn has no
    /// preview.
    pub(super) fn begin_call(&self, shows: bool) -> Option<stream::TextSink> {
        let shared = self.0.as_ref()?;
        self.set_aside();
        shared.state().raw.clear();
        let shared = Arc::clone(shared);
        shows.then(|| {
            let sink: stream::TextSink = Arc::new(move |said| {
                let mut state = shared.state();
                match said {
                    stream::Said::Text(text) => state.raw.push_str(text),
                    stream::Said::Reasoning(text) => state.thought.push_str(text),
                    stream::Said::Activity(text) => {
                        let events = vec![shared.activity(text)];
                        return shared.batch(&mut state, events);
                    }
                    stream::Said::Again => {
                        state.raw.clear();
                        state.thought.clear();
                        let events = shared.take_away(&mut state);
                        return shared.batch(&mut state, events);
                    }
                }
                let due = state.last.is_none_or(|last| last.elapsed() >= BETWEEN_BATCHES);
                if due {
                    let mut events = shared.think(&mut state);
                    events.extend(shared.grow(&mut state, false));
                    shared.batch(&mut state, events);
                }
            });
            sink
        })
    }

    /// After a call that answered: the rest of its text.
    pub(super) fn end_call(&self) {
        let Some(shared) = &self.0 else { return };
        let mut state = shared.state();
        let mut events = shared.end_thought(&mut state);
        if state.raw.is_empty() {
            return shared.batch(&mut state, events);
        }
        events.extend(shared.grow(&mut state, true));
        events.extend(shared.close(&mut state));
        shared.batch(&mut state, events);
    }

    /// LVT-FR-EYUC.
    pub(super) fn set_aside(&self) {
        let Some(shared) = &self.0 else { return };
        let mut state = shared.state();
        let mut events = shared.end_thought(&mut state);
        events.extend(shared.results(&mut state));
        events.extend(shared.take_away(&mut state));
        shared.batch(&mut state, events);
    }

    /// The tools that a reply asked for. The text beside them is set aside.
    pub(super) fn tool_calls(&self, calls: &[rig::completion::message::ToolCall]) {
        let Some(shared) = &self.0 else { return };
        let mut state = shared.state();
        let mut events = shared.end_thought(&mut state);
        events.extend(shared.take_away(&mut state));
        for (at, call) in calls.iter().enumerate() {
            // Two replies of one turn can use one id.
            let id = format!("{}-b{}-{at}", shared.turn_id, state.number);
            let tool_call_name = call.function.name.to_string();
            events.push(Event::ToolCallStart { tool_call_id: id.clone(), tool_call_name });
            events.push(Event::ToolCallEnd { tool_call_id: id.clone() });
            state.calls.push(id);
        }
        shared.batch(&mut state, events);
    }

    /// LVT-FR-ORKF, LVT-FR-WBFL. A run that sent nothing ends with no event.
    pub(super) fn finish<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        ended: AgentTurnState,
        failure: Option<&str>,
    ) {
        let Some(shared) = &self.0 else { return };
        let mut state = shared.state();
        if !state.started {
            return;
        }
        let finished = |outcome| Event::RunFinished {
            thread_id: shared.thread_id(),
            run_id: shared.turn_id.clone(),
            outcome,
            usage: Vec::new(),
        };
        let mut events = shared.end_thought(&mut state);
        events.extend(shared.results(&mut state));
        events.extend(shared.close(&mut state));
        events.push(match ended {
            AgentTurnState::Cancelled => finished(Outcome::Cancelled),
            AgentTurnState::Failed => Event::RunError {
                message: "The agent could not answer.".to_string(),
                code: failure.unwrap_or("failed").to_string(),
            },
            _ => finished(Outcome::Success),
        });
        shared.batch(&mut state, events);
        logging::log_debug(
            app,
            app.project_store::<TurnRegistry>().buffer(),
            &[Domain::Ai],
            "live text of a turn ended",
            log_fields! {
                "turnId" => &shared.turn_id, "batches" => state.number,
                "messages" => state.messages, "chars" => state.chars, "ended" => ended.as_str(),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::stream::Said;
    use super::*;

    fn run() -> (LiveRun, Arc<Mutex<Vec<LiveBatch>>>) {
        let sent = Arc::<Mutex<Vec<LiveBatch>>>::default();
        let kept = Arc::clone(&sent);
        let send = Box::new(move |batch: &LiveBatch| kept.lock().unwrap().push(batch.clone()));
        (LiveRun::sending("turn-1", "d1", send), sent)
    }

    /// The text that a reader shows after these batches.
    fn shown(sent: &Mutex<Vec<LiveBatch>>) -> String {
        let mut text = String::new();
        for (at, batch) in sent.lock().unwrap().iter().enumerate() {
            assert_eq!(batch.number, at as u64, "LVT-FR-STNQ");
            for event in &batch.events {
                match event {
                    Event::TextMessageStart { .. } | Event::MessagesSnapshot { .. } => text.clear(),
                    Event::TextMessageContent { delta, .. } => text.push_str(delta),
                    _ => {}
                }
            }
        }
        text
    }

    fn names(sent: &Mutex<Vec<LiveBatch>>) -> Vec<String> {
        let batches = sent.lock().unwrap();
        let events = batches.iter().flat_map(|batch| &batch.events);
        events
            .map(|e| serde_json::to_value(e).unwrap()["type"].as_str().unwrap().to_string())
            .collect()
    }

    // LVT-FR-EYUC, LVT-FR-EBJJ, LVT-FR-QTHD, LVT-FR-ORKF.
    #[test]
    fn a_text_that_is_set_aside_leaves_the_preview() {
        let (run, sent) = run();
        run.begin_call(true).unwrap()(Said::Text("I look it up. <spoken>x"));
        run.end_call();
        assert_eq!(shown(&sent), "I look it up. <spoken>x", "a tag with no end is text");
        run.tool_calls(&[]);
        assert_eq!(shown(&sent), "");
        let sink = run.begin_call(true).unwrap();
        sink(Said::Text("Yes, do "));
        sink(Said::Text("it. <spoken>Yes.</spoken>"));
        run.end_call();
        assert_eq!(shown(&sent), "Yes, do it.");
        // A final reply that goes back to the model.
        run.set_aside();
        assert_eq!(shown(&sent), "");
        let expected = [
            "RUN_STARTED",
            "TEXT_MESSAGE_START",
            "TEXT_MESSAGE_CONTENT",
            "TEXT_MESSAGE_CONTENT",
            "TEXT_MESSAGE_END",
            "MESSAGES_SNAPSHOT",
        ];
        assert_eq!(names(&sent)[..6], expected);
        use tauri::Manager as _;
        let app = tauri::test::mock_app();
        app.manage(TurnRegistry::default());
        run.finish(app.handle(), AgentTurnState::Cancelled, None);
        let last = sent.lock().unwrap().last().unwrap().events.clone();
        assert!(matches!(last[..], [Event::RunFinished { outcome: Outcome::Cancelled, .. }]));
    }

    // LVT-FR-EYUC, LVT-FR-PLBB.
    #[test]
    fn a_call_that_is_made_again_takes_its_text_away_at_once() {
        let (run, sent) = run();
        let sink = run.begin_call(true).unwrap();
        sink(Said::Text("Sixty "));
        assert_eq!(shown(&sent), "Sixty");
        sink(Said::Again);
        assert_eq!(shown(&sent), "");
        run.end_call();
        assert_eq!(shown(&sent), "");
        assert_eq!(names(&sent).last().unwrap(), "MESSAGES_SNAPSHOT");
    }

    // LVT-FR-URRF, LVT-FR-ZHLL.
    #[test]
    fn text_is_grouped_and_a_hidden_call_sends_nothing() {
        let (run, sent) = run();
        assert!(run.begin_call(false).is_none());
        run.end_call();
        run.set_aside();
        assert!(sent.lock().unwrap().is_empty());
        let sink = run.begin_call(true).unwrap();
        // The clock of the first batch is far enough away for a slow machine.
        sink(Said::Text("a"));
        run.0.as_ref().unwrap().state().last = Some(Instant::now() + Duration::from_secs(60));
        (0..100).for_each(|_| sink(Said::Text("b")));
        assert_eq!(sent.lock().unwrap().len(), 1);
        run.end_call();
        assert_eq!(shown(&sent).len(), 101);
        assert_eq!(sent.lock().unwrap().len(), 2);
        assert!(LiveRun::none().begin_call(true).is_none());
    }
}
