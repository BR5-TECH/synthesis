//! One connection: JSON-RPC 2.0 over WebSocket text frames (APS-FR-UXES to
//! APS-FR-DAHR).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{Sink, SinkExt, Stream, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::{Error as SocketError, Message};

use super::super::session::Session;
use super::super::{Desk, DeskEvent, Outcome, Place, SessionEvent};
use super::encode::{Version, SUPPORTED};
use crate::logging::{log_info, log_warn, Domain, Unpublished, BUFFER};

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;
const UNKNOWN_SESSION: i64 = -32002;
const UNSUPPORTED_VERSION: i64 = -32022;

/// How often a connection with a live turn asks for held events.
const NUDGE: Duration = Duration::from_millis(250);

/// A JSON-RPC error.
#[derive(Debug)]
struct Refusal {
    code: i64,
    message: String,
    data: Option<Value>,
}

fn refusal(code: i64, message: impl Into<String>) -> Refusal {
    Refusal { code, message: message.into(), data: None }
}

fn unknown_session(id: &str) -> Refusal {
    Refusal {
        data: Some(json!({ "sessionId": id })),
        ..refusal(UNKNOWN_SESSION, "Unknown session")
    }
}

fn failed(code: &str) -> Refusal {
    Refusal { data: Some(json!({ "failure": code })), ..refusal(INTERNAL_ERROR, "The turn failed") }
}

fn error_message(id: Value, refused: Refusal) -> Value {
    let mut error = json!({ "code": refused.code, "message": refused.message });
    if let Some(data) = refused.data {
        error["data"] = data;
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": error })
}

fn text_param<'a>(params: &'a Value, name: &str) -> Result<&'a str, Refusal> {
    params
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| refusal(INVALID_PARAMS, format!("`{name}` must be a string")))
}

struct Connection {
    id: String,
    desk: Arc<dyn Desk>,
    version: Option<Version>,
    sessions: HashMap<String, Session>,
    /// Version 1: the prompts of each session that have no answer yet.
    prompts: HashMap<String, Vec<Value>>,
    out: Vec<Value>,
}

/// What a request answers. A prompt of version 1 answers later.
enum Reply {
    Now(Value),
    Later,
}

/// Serve one socket until it ends.
pub async fn serve<S>(id: String, desk: Arc<dyn Desk>, mut socket: S)
where
    S: Stream<Item = Result<Message, SocketError>> + Sink<Message, Error = SocketError> + Unpin,
{
    let mut events = desk.subscribe();
    let mut nudge = tokio::time::interval(NUDGE);
    nudge.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut connection = Connection {
        id,
        desk,
        version: None,
        sessions: HashMap::new(),
        prompts: HashMap::new(),
        out: Vec::new(),
    };
    loop {
        tokio::select! {
            frame = socket.next() => match frame {
                Some(Ok(Message::Text(text))) => connection.receive(text.as_str()).await,
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                // APS-FR-UXES: a binary frame says nothing. The library answers a ping.
                Some(Ok(_)) => {}
            },
            Some(event) = events.recv() => connection.happened(event).await,
            _ = nudge.tick(), if connection.has_live_turn() => connection.desk.nudge(),
        }
        for message in std::mem::take(&mut connection.out) {
            if socket.send(Message::text(message.to_string())).await.is_err() {
                connection.close().await;
                return;
            }
        }
    }
    connection.close().await;
}

/// Run a blocking call of the desk off the socket.
async fn blocking<T: Send + 'static>(
    desk: &Arc<dyn Desk>,
    work: impl FnOnce(&dyn Desk) -> T + Send + 'static,
) -> Result<T, Refusal> {
    let desk = Arc::clone(desk);
    tauri::async_runtime::spawn_blocking(move || work(desk.as_ref()))
        .await
        .map_err(|_| refusal(INTERNAL_ERROR, "The operation did not return"))
}

impl Connection {
    fn log(&self, message: &'static str, method: &str, code: i64) {
        // APS-FR-GHOE: a method name of the client is text, so an unknown one is
        // not written.
        let fields = crate::log_fields! {
            "connection" => &self.id, "method" => method, "code" => code
        };
        let domains = &[Domain::Ai, Domain::Backend];
        if code == 0 {
            log_info(&Unpublished, &BUFFER, domains, message, fields);
        } else {
            log_warn(&Unpublished, &BUFFER, domains, message, fields);
        }
    }

    fn has_live_turn(&self) -> bool {
        self.sessions.values().any(|s| !s.live_turns().is_empty())
    }

    async fn receive(&mut self, text: &str) {
        let Ok(message) = serde_json::from_str::<Value>(text) else {
            let refused = refusal(PARSE_ERROR, "Parse error");
            return self.out.push(error_message(Value::Null, refused));
        };
        let method = message.get("method").and_then(Value::as_str).map(str::to_string);
        let id = message.get("id").cloned();
        let usable = id.as_ref().is_none_or(|id| id.is_string() || id.is_i64() || id.is_u64());
        let Some(method) = method.filter(|_| message.is_object() && usable) else {
            // An answer to a request: the server sends none.
            if !message.is_object()
                || !usable
                || message.get("result").or(message.get("error")).is_none()
            {
                let refused = refusal(INVALID_REQUEST, "Invalid request");
                self.out.push(error_message(Value::Null, refused));
            }
            return;
        };
        let params = message.get("params").cloned().unwrap_or(json!({}));
        let Some(id) = id else {
            if self.version.is_some() && method == "session/cancel" {
                self.cancel(&params).await;
            }
            return;
        };
        match self.request(&method, &params, &id).await {
            Ok(Reply::Now(result)) => {
                self.log("acp request answered", &method, 0);
                self.answer(id, result);
            }
            Ok(Reply::Later) => self.log("acp prompt taken", &method, 0),
            Err(refused) => {
                // Before the version is chosen, each method is refused, and a name
                // that no version has is not told from the others.
                let known = self.version.is_some() && refused.code != METHOD_NOT_FOUND;
                self.log("acp request refused", if known { &method } else { "" }, refused.code);
                self.out.push(error_message(id, refused));
            }
        }
    }

    fn answer(&mut self, id: Value, result: Value) {
        self.out.push(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    async fn request(
        &mut self,
        method: &str,
        params: &Value,
        id: &Value,
    ) -> Result<Reply, Refusal> {
        if method == "initialize" {
            return self.initialize(params).map(Reply::Now);
        }
        let Some(version) = self.version else {
            return Err(refusal(INVALID_REQUEST, "The connection is not initialized"));
        };
        match (method, version) {
            ("session/new", _) => self.new_session(params, version).await.map(Reply::Now),
            ("session/list", _) => self.list(params).await.map(Reply::Now),
            ("session/load", Version::V1) => {
                self.resume(params, version, true).await.map(Reply::Now)
            }
            ("session/resume", _) => {
                let replay = match params.get("replayFrom").filter(|r| !r.is_null()) {
                    None => false,
                    Some(from) if from.get("type").and_then(Value::as_str) == Some("start") => true,
                    Some(_) => return Err(refusal(INVALID_PARAMS, "Unknown `replayFrom`")),
                };
                self.resume(params, version, replay).await.map(Reply::Now)
            }
            ("session/set_config_option", _) => {
                self.set_config(params, version).await.map(Reply::Now)
            }
            ("session/prompt", _) => self.prompt(params, version, id).await,
            ("session/close", _) => {
                self.cancel(params).await;
                let session = text_param(params, "sessionId")?;
                self.sessions.remove(session).ok_or_else(|| unknown_session(session))?;
                for id in self.prompts.remove(session).unwrap_or_default() {
                    self.answer(id, json!({ "stopReason": "cancelled" }));
                }
                Ok(Reply::Now(json!({})))
            }
            _ => Err(refusal(METHOD_NOT_FOUND, "Method not found")),
        }
    }

    /// APS-FR-XUSG.
    fn initialize(&mut self, params: &Value) -> Result<Value, Refusal> {
        let requested = params
            .get("protocolVersion")
            .and_then(Value::as_i64)
            .ok_or_else(|| refusal(INVALID_PARAMS, "`protocolVersion` must be an integer"))?;
        let version = Version::select(requested).ok_or_else(|| Refusal {
            data: Some(json!({ "requested": requested, "supported": SUPPORTED })),
            ..refusal(UNSUPPORTED_VERSION, "Unsupported protocol version")
        })?;
        self.version = Some(version);
        Ok(version.initialized())
    }

    /// The answer that a new, a loaded, and a changed session share.
    async fn configured(&self, session: &str, version: Version) -> Result<Value, Refusal> {
        let session = &self.sessions[session];
        let project = session.project.clone();
        let places = blocking(&self.desk, move |desk| desk.places(&project)).await?;
        Ok(json!({ "configOptions": version.config(session, &places) }))
    }

    /// APS-FR-LIDD: the project at `cwd`.
    async fn open(&self, params: &Value) -> Result<String, Refusal> {
        let cwd = text_param(params, "cwd")?.to_string();
        if !std::path::Path::new(&cwd).is_absolute() {
            return Err(refusal(INVALID_PARAMS, "`cwd` must be an absolute path"));
        }
        blocking(&self.desk, move |desk| desk.open_project(&cwd))
            .await?
            .map_err(|reason| refusal(INVALID_PARAMS, reason))
    }

    async fn new_session(&mut self, params: &Value, version: Version) -> Result<Value, Refusal> {
        let project = self.open(params).await?;
        let id = crate::notes::new_note_id();
        self.sessions.insert(id.clone(), Session::new(project));
        let mut answer = self.configured(&id, version).await?;
        answer["sessionId"] = json!(id);
        Ok(answer)
    }

    async fn list(&self, params: &Value) -> Result<Value, Refusal> {
        let wanted = params.get("cwd").and_then(Value::as_str).map(str::to_string);
        let found = blocking(&self.desk, |desk| desk.sessions()).await?;
        let sessions: Vec<Value> = found
            .into_iter()
            .filter(|(cwd, _)| wanted.as_ref().is_none_or(|w| w == cwd))
            .map(|(cwd, discussion)| {
                let title: String = discussion
                    .comments
                    .first()
                    .map(|c| c.body.chars().take(80).collect())
                    .unwrap_or_default();
                json!({
                    "sessionId": discussion.id, "cwd": cwd, "title": title,
                    "updatedAt": discussion.updated_at,
                })
            })
            .collect();
        Ok(json!({ "sessions": sessions }))
    }

    /// APS-FR-GXAI.
    async fn resume(
        &mut self,
        params: &Value,
        version: Version,
        replay: bool,
    ) -> Result<Value, Refusal> {
        let id = text_param(params, "sessionId")?.to_string();
        let project = self.open(params).await?;
        let (wanted, within) = (id.clone(), project.clone());
        let found = blocking(&self.desk, move |desk| desk.discussion(&within, &wanted)).await?;
        let Some(discussion) = found else { return Err(unknown_session(&id)) };
        let (session, history) = Session::resumed(project, &discussion);
        self.sessions.insert(id.clone(), session);
        if replay {
            self.tell(&id, history);
            if version == Version::V2 {
                self.update(&id, json!({ "sessionUpdate": "replay_complete" }));
            }
        }
        if version == Version::V2 {
            self.update(&id, json!({ "sessionUpdate": "state_update", "state": "idle" }));
        }
        self.configured(&id, version).await
    }

    /// APS-FR-URSX.
    async fn set_config(&mut self, params: &Value, version: Version) -> Result<Value, Refusal> {
        let id = text_param(params, "sessionId")?.to_string();
        let Some(session) = self.sessions.get(&id) else { return Err(unknown_session(&id)) };
        if text_param(params, "configId")? != "surface" {
            return Err(refusal(INVALID_PARAMS, "Unknown `configId`"));
        }
        let value = text_param(params, "value")?.to_string();
        let project = session.project.clone();
        let places = blocking(&self.desk, move |desk| desk.places(&project)).await?;
        let place = places.into_iter().map(|(p, _)| p).find(|p: &Place| p.value() == value);
        let place = place.ok_or_else(|| refusal(INVALID_PARAMS, "Unknown value of `surface`"))?;
        if let Some(session) = self.sessions.get_mut(&id) {
            session.place = place;
        }
        self.configured(&id, version).await
    }

    /// APS-FR-YYHD, APS-FR-MJFX.
    async fn prompt(
        &mut self,
        params: &Value,
        version: Version,
        id: &Value,
    ) -> Result<Reply, Refusal> {
        let session_id = text_param(params, "sessionId")?.to_string();
        let Some(session) = self.sessions.get(&session_id) else {
            return Err(unknown_session(&session_id));
        };
        let text = prompt_text(params)?;
        let (project, place) = (session.project.clone(), session.place.clone());
        let thread = session.thread().map(str::to_string);
        let own = session_id.clone();
        let posted = blocking(&self.desk, move |desk| {
            desk.post(&project, &place, thread.as_deref(), &own, &text)
        })
        .await?
        .map_err(|code| failed(&code))?;
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return Err(unknown_session(&session_id));
        };
        let events = session.posted(&posted);
        if version == Version::V2 {
            self.answer(id.clone(), json!({ "messageId": posted.comment_id }));
            self.tell(&session_id, events);
            return Ok(Reply::Later);
        }
        self.prompts.entry(session_id.clone()).or_default().push(id.clone());
        self.tell(&session_id, events);
        Ok(Reply::Later)
    }

    /// APS-FR-MFBM.
    async fn cancel(&mut self, params: &Value) {
        let Some(session) =
            params.get("sessionId").and_then(Value::as_str).and_then(|id| self.sessions.get(id))
        else {
            return;
        };
        let (project, turns) = (session.project.clone(), session.live_turns());
        let _ = blocking(&self.desk, move |desk| {
            turns.iter().for_each(|turn| desk.cancel(&project, turn));
        })
        .await;
    }

    /// APS-FR-KSTL.
    async fn close(&mut self) {
        let ids: Vec<String> = self.sessions.keys().cloned().collect();
        for id in ids {
            self.cancel(&json!({ "sessionId": id })).await;
        }
        self.log("acp connection ended", "", 0);
    }

    async fn happened(&mut self, event: DeskEvent) {
        let ids: Vec<String> = self.sessions.keys().cloned().collect();
        for id in ids {
            let desk = Arc::clone(&self.desk);
            let Some(session) = self.sessions.get_mut(&id) else { continue };
            let told = match &event {
                DeskEvent::Discussion(discussion) => session.on_discussion(discussion),
                DeskEvent::Live(_) => continue,
                DeskEvent::Turn(turn) => {
                    let project = session.project.clone();
                    // Only the end of a turn reads, from the log of one discussion.
                    session.on_turn(
                        turn,
                        || desk.discussion(&project, turn.origin.discussion_id()),
                        |discussion| desk.waiting(&project, discussion),
                    )
                }
            };
            self.tell(&id, told);
        }
    }

    fn update(&mut self, session: &str, update: Value) {
        self.out.push(json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": { "sessionId": session, "update": update },
        }));
    }

    /// Send the events, and on version 1 the answers of the prompts that they end.
    fn tell(&mut self, session: &str, events: Vec<SessionEvent>) {
        let Some(version) = self.version else { return };
        for event in events {
            for update in version.updates(&event) {
                self.update(session, update);
            }
            let SessionEvent::Idle(outcome) = event else { continue };
            for id in self.prompts.remove(session).unwrap_or_default() {
                match &outcome {
                    Outcome::EndTurn => self.answer(id, json!({ "stopReason": "end_turn" })),
                    Outcome::Cancelled => self.answer(id, json!({ "stopReason": "cancelled" })),
                    Outcome::Failed(code) => self.out.push(error_message(id, failed(code))),
                }
            }
        }
    }
}

/// APS-FR-YYHD: the text of a prompt.
fn prompt_text(params: &Value) -> Result<String, Refusal> {
    let blocks = params.get("prompt").and_then(Value::as_array);
    let blocks = blocks.ok_or_else(|| refusal(INVALID_PARAMS, "`prompt` must be a list"))?;
    let mut parts = Vec::new();
    for block in blocks {
        let field = match block.get("type").and_then(Value::as_str) {
            Some("text") => "text",
            Some("resource_link") => "uri",
            _ => return Err(refusal(INVALID_PARAMS, "A prompt takes text and resource links")),
        };
        parts.push(text_param(block, field)?);
    }
    let text = parts.join("\n\n");
    if text.trim().is_empty() {
        return Err(refusal(INVALID_PARAMS, "The prompt is empty"));
    }
    Ok(text)
}
