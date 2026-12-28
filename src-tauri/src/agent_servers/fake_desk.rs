//! A desk that a test drives, for the tests of each protocol.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use super::*;

/// A desk with one project. A test sets what a post answers, and sends the
/// events of the application itself.
pub(crate) struct FakeDesk {
    pub held: Mutex<Vec<Discussion>>,
    pub surfaces: Mutex<Vec<AgentSurface>>,
    pub posts: Mutex<Vec<(Place, Option<String>, String)>>,
    pub cancelled: Mutex<Vec<String>>,
    pub turns: Mutex<Result<Vec<String>, String>>,
    listeners: Mutex<Vec<UnboundedSender<DeskEvent>>>,
    /// What waits for the author, as `waiting` gives it.
    pub waits: Mutex<String>,
    /// Why a post is refused.
    pub refusal: Mutex<Option<String>>,
    pub on_event: Mutex<OnEvent>,
    pub on_dream: Mutex<OnDream>,
    pub dream_stops: AtomicUsize,
}

type OnEvent = Box<dyn FnMut(&FakeDesk, &str) -> Result<Woken, String> + Send>;
type OnDream = Box<dyn FnMut(&FakeDesk, DreamObserver) -> Result<Dream, String> + Send>;

const AT: &str = "2026-01-01T00:00:00Z";

pub(crate) fn comment(id: &str, author: Value, body: &str) -> Value {
    json!({ "id": id, "author": author, "body": body, "createdAt": AT })
}

pub(crate) fn from_author(id: &str, body: &str) -> Value {
    comment(id, json!({ "kind": "human", "login": "ada" }), body)
}

pub(crate) fn from_agent(id: &str, body: &str) -> Value {
    comment(id, json!({ "kind": "agent", "agentId": "gerald", "handle": "Gerald" }), body)
}

/// A comment of the agent that carries the panel `surface`.
pub(crate) fn with_panel(id: &str, body: &str, surface: &str) -> Value {
    let mut comment = from_agent(id, body);
    comment["attachments"] = json!([{ "kind": "agentSurface", "surfaceId": surface }]);
    comment
}

pub(crate) fn panel(id: &str) -> AgentSurface {
    let report = json!({ "id": "root", "component": "Document", "title": "T", "source": "Text." });
    serde_json::from_value(json!({
        "id": id, "discussionId": "floor", "target": { "kind": "project" }, "commentId": "c",
        "catalogId": "synthesis:a2ui/v1", "createdAt": AT, "state": "open",
        "authoredBy": { "kind": "agent", "agentId": "gerald", "handle": "Gerald" },
        "messages": [crate::agent_surfaces::log::create_surface(id, &[report], &json!({}))],
    }))
    .expect("surface")
}

pub(crate) fn discussion(id: &str, comments: Vec<Value>) -> Discussion {
    serde_json::from_value(json!({
        "id": id, "target": { "kind": "project" }, "comments": comments,
        "resolved": false, "createdAt": AT, "updatedAt": AT,
    }))
    .expect("discussion")
}

pub(crate) fn turn(id: &str, discussion: &str, state: &str, calls: Value) -> AgentTurn {
    serde_json::from_value(json!({
        "id": id, "agentId": "gerald", "nickname": "Gerald",
        "origin": { "discussionId": discussion, "target": { "kind": "project" } },
        "state": state, "failure": (state == "failed").then_some("unreachable"),
        "retryPermitted": false, "startedAt": AT, "activeToolCalls": [], "toolCalls": calls,
    }))
    .expect("turn")
}

impl FakeDesk {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            held: Mutex::default(),
            surfaces: Mutex::default(),
            posts: Mutex::default(),
            cancelled: Mutex::default(),
            turns: Mutex::new(Ok(vec!["t1".into()])),
            listeners: Mutex::default(),
            waits: Mutex::new("1. Which format?".into()),
            refusal: Mutex::default(),
            on_event: Mutex::new(Box::new(|_, _| Err("busy".into()))),
            on_dream: Mutex::new(Box::new(|_, _| Err("nothing_new".into()))),
            dream_stops: AtomicUsize::new(0),
        })
    }

    pub(crate) fn hold(&self, discussion: Discussion) {
        let mut held = self.held.lock().unwrap();
        held.retain(|d| d.id != discussion.id);
        held.push(discussion);
    }

    /// How many runs and connections follow the desk now.
    pub(crate) fn followers(&self) -> usize {
        self.listeners.lock().unwrap().iter().filter(|l| !l.is_closed()).count()
    }

    pub(crate) fn emit(&self, event: DeskEvent) {
        self.listeners.lock().unwrap().iter().for_each(|l| {
            let _ = l.send(event.clone());
        });
    }

    pub(crate) fn turn(&self, turn: AgentTurn) {
        self.emit(DeskEvent::Turn(Box::new(turn)));
    }
}

impl Desk for FakeDesk {
    fn open_project(&self, path: &str) -> Result<String, String> {
        if path == "/work/demo" {
            Ok("demo".into())
        } else {
            Err("No project is open here.".into())
        }
    }
    fn only_project(&self) -> Result<String, String> {
        Ok("demo".into())
    }
    fn dashboard(&self, project: &str) -> Result<Discussion, String> {
        Ok(self.discussion(project, "floor").unwrap_or_else(|| {
            let made = self::discussion("floor", Vec::new());
            self.hold(made.clone());
            made
        }))
    }
    fn places(&self, _project: &str) -> Vec<(Place, String)> {
        vec![(Place::Project, "The project".into()), (Place::Task("d1".into()), "Export".into())]
    }
    fn post(
        &self,
        _project: &str,
        place: &Place,
        discussion: Option<&str>,
        session: &str,
        text: &str,
    ) -> Result<Posted, String> {
        if let Some(refusal) = self.refusal.lock().unwrap().clone() {
            return Err(refusal);
        }
        let mut posts = self.posts.lock().unwrap();
        posts.push((place.clone(), discussion.map(str::to_string), text.into()));
        let comment_id = format!("c{}", posts.len());
        let id = match place {
            Place::Project => session.to_string(),
            other => other.value(),
        };
        let mut stands: Vec<Value> =
            self.held.lock().unwrap().iter().find(|d| d.id == id).map_or(Vec::new(), |d| {
                d.comments.iter().map(|c| serde_json::to_value(c).unwrap()).collect()
            });
        stands.push(from_author(&comment_id, text));
        let discussion = self::discussion(&id, stands);
        self.hold(discussion.clone());
        Ok(Posted { discussion, comment_id, turns: self.turns.lock().unwrap().clone() })
    }
    fn cancel(&self, _project: &str, turn_id: &str) {
        self.cancelled.lock().unwrap().push(turn_id.into());
        let held = self.held.lock().unwrap().last().map(|d| d.id.clone()).unwrap_or_default();
        self.turn(turn(turn_id, &held, "cancelled", json!([])));
    }
    fn discussion(&self, _project: &str, id: &str) -> Option<Discussion> {
        self.held.lock().unwrap().iter().find(|d| d.id == id).cloned()
    }
    fn sessions(&self) -> Vec<(String, Discussion)> {
        self.held.lock().unwrap().iter().map(|d| ("/work/demo".into(), d.clone())).collect()
    }
    fn surface(&self, _project: &str, id: &str) -> Option<AgentSurface> {
        self.surfaces.lock().unwrap().iter().find(|s| s.id == id).cloned()
    }
    fn waiting(&self, _project: &str, _discussion: &Discussion) -> String {
        self.waits.lock().unwrap().clone()
    }
    fn subscribe(&self) -> UnboundedReceiver<DeskEvent> {
        let (sender, receiver) = unbounded_channel();
        self.listeners.lock().unwrap().push(sender);
        receiver
    }
    fn nudge(&self) {}
    fn send_event(&self, _project: &str, text: &str) -> Result<Woken, String> {
        (self.on_event.lock().unwrap())(self, text)
    }
    fn dream(&self, _project: &str, observer: DreamObserver) -> Result<Dream, String> {
        (self.on_dream.lock().unwrap())(self, observer)
    }
    fn stop_dream(&self, _project: &str) {
        self.dream_stops.fetch_add(1, Ordering::SeqCst);
    }
}
