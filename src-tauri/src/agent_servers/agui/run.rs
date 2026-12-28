//! One run: from its start to the end of the work that it follows.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use hyper::body::Bytes;
use serde_json::json;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use super::super::access::DOMAINS;
use super::super::session::Session;
use super::super::{Desk, DeskEvent, Outcome, SessionEvent, ToolState, Woken};
use super::encode::{Encoder, Said};
use super::input::{RunInput, Start};
use super::threads::{Ground, Threads};
use crate::agent_conversations::{AgentTurnState, ToolCallState};
use crate::agent_memory::model::DreamOutcome;
use crate::agui_events::Event;
use crate::comments::Attachment;
use crate::factory::maintainer::wake::quiet_reason;
use crate::factory::FactoryError;
use crate::logging::{log_info, log_warn, Unpublished, BUFFER};

/// How often a run asks for held events.
const NUDGE: Duration = Duration::from_millis(250);

struct Run {
    desk: Arc<dyn Desk>,
    ground: Ground,
    encoder: Encoder,
    out: UnboundedSender<Bytes>,
    /// The turns that the message of this run started.
    own: HashSet<String>,
    /// The comment of this run.
    comment: Option<String>,
    /// AGS-FR-RQZE: an event with nothing to do was seen.
    quiet: bool,
    /// How the turns ended, where none runs any more.
    idle: Option<Outcome>,
}

/// Start the run on a task of its own. Answers the stream of its events.
pub fn start(
    desk: Arc<dyn Desk>,
    threads: Arc<Threads>,
    input: RunInput,
    ground: Ground,
) -> UnboundedReceiver<Bytes> {
    let (out, stream) = unbounded_channel();
    let encoder = Encoder::new(&input);
    let mut run = Run {
        desk,
        ground,
        encoder,
        out,
        own: HashSet::new(),
        comment: None,
        quiet: false,
        idle: None,
    };
    tauri::async_runtime::spawn(async move {
        let kind = input.start.kind();
        let ended = run.work(&threads, &input).await;
        // AGS-FR-UIEP: the outcome is a code.
        let outcome = match &ended {
            None => "client_gone",
            Some(Outcome::EndTurn) => "ok",
            Some(Outcome::Cancelled) => "cancelled",
            Some(Outcome::Failed(code)) => code,
        };
        let fields = crate::log_fields! { "kind" => kind, "outcome" => outcome };
        match &ended {
            Some(Outcome::Failed(_)) => {
                log_warn(&Unpublished, &BUFFER, DOMAINS, "agui run failed", fields)
            }
            _ => log_info(&Unpublished, &BUFFER, DOMAINS, "agui run ended", fields),
        }
        if let Some(ended) = ended {
            let last = run.encoder.finish(&ended);
            run.send(last);
        }
    });
    stream
}

/// AGS-FR-ZXCG: the client gets the comment and not its panel.
fn warn_unread_panel(surface_id: &str) {
    let fields = crate::log_fields! { "surfaceId" => surface_id };
    log_warn(
        &Unpublished,
        &BUFFER,
        DOMAINS,
        "agui panel left out: its record does not read",
        fields,
    );
}

/// Run a blocking call of the desk off the task.
async fn blocking<T: Send + 'static>(
    desk: &Arc<dyn Desk>,
    work: impl FnOnce(&dyn Desk) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let desk = Arc::clone(desk);
    tauri::async_runtime::spawn_blocking(move || work(desk.as_ref()))
        .await
        .unwrap_or_else(|_| Err("internal_error".to_string()))
}

impl Run {
    fn send(&self, events: impl IntoIterator<Item = Event>) {
        for event in events {
            // The data of an event is one line, because JSON escapes a line end.
            if let Ok(text) = serde_json::to_string(&event) {
                let _ = self.out.send(Bytes::from(format!("data: {text}\n\n")));
            }
        }
    }

    fn tell_discussion(&self, id: &str) {
        self.send([Encoder::custom("discussion", json!({ "id": id }))]);
    }

    /// Answers how the run ended, or `None` where its client is gone.
    async fn work(&mut self, threads: &Threads, input: &RunInput) -> Option<Outcome> {
        // Before anything is read, so no change is lost between the two.
        let events = self.desk.subscribe();
        self.send([self.encoder.started()]);
        if let Some(discussion) = &self.ground.discussion {
            self.tell_discussion(&discussion.id);
        }
        let ended = match &input.start {
            Start::Message(text) => self.message(threads, input, text.clone(), events).await,
            Start::History => self.history().await,
            Start::Watch => self.follow(self.join(), events, None).await,
            Start::Event(text) => self.event(text.clone(), events).await,
            Start::Dream => self.dream().await,
        };
        match ended.unwrap_or_else(|code| Some(Outcome::Failed(code))) {
            // AGS-FR-VKKQ: a refusal can be the text of a file error, which is no code.
            Some(Outcome::Failed(reason)) => {
                Some(Outcome::Failed(FactoryError::passed_on(&reason).code))
            }
            ended => ended,
        }
    }

    /// The discussion as it stood before the first event of the run. The client gets
    /// none of its comments, and each later one.
    fn join(&self) -> Session {
        let (project, place) = (self.ground.project.clone(), self.ground.place.clone());
        match &self.ground.discussion {
            Some(discussion) => Session::joined(project, place, discussion),
            None => {
                let mut session = Session::new(project);
                session.place = place;
                session
            }
        }
    }

    /// AGS-FR-XMBZ to AGS-FR-SYSJ.
    async fn message(
        &mut self,
        threads: &Threads,
        input: &RunInput,
        text: String,
        events: UnboundedReceiver<DeskEvent>,
    ) -> Result<Option<Outcome>, String> {
        let mut session = self.join();
        let (project, place) = (self.ground.project.clone(), self.ground.place.clone());
        let thread = session.thread().map(str::to_string);
        let is_new = thread.is_none();
        let posted = blocking(&self.desk, move |desk| {
            let own = crate::notes::new_note_id();
            desk.post(&project, &place, thread.as_deref(), &own, &text)
        });
        let posted = posted.await?;
        if is_new {
            threads.keep(&input.thread_id, &self.ground, &posted.discussion.id);
            self.tell_discussion(&posted.discussion.id);
        }
        self.comment = Some(posted.comment_id.clone());
        let told = session.posted(&posted);
        self.tell(told).await;
        self.follow(session, events, None).await
    }

    /// AGS-FR-GTBB.
    async fn history(&mut self) -> Result<Option<Outcome>, String> {
        if let Some(discussion) = &self.ground.discussion {
            let (project, read) = (self.ground.project.clone(), discussion.clone());
            let surfaces = blocking(&self.desk, move |desk| {
                let ids = read.comments.iter().flat_map(|c| &c.attachments);
                let ids = ids.filter_map(|a| match a {
                    Attachment::AgentSurface { surface_id } => Some(surface_id),
                    _ => None,
                });
                Ok(ids
                    .filter_map(|id| {
                        let surface = desk.surface(&project, id);
                        if surface.is_none() {
                            warn_unread_panel(id);
                        }
                        surface
                    })
                    .map(|surface| (surface.id.clone(), surface))
                    .collect::<HashMap<_, _>>())
            });
            let surfaces = surfaces.await?;
            let snapshot = self.encoder.history(discussion, |id| surfaces.get(id).cloned());
            self.send([snapshot]);
        }
        Ok(Some(Outcome::EndTurn))
    }

    /// AGS-FR-NDVT.
    async fn event(
        &mut self,
        text: String,
        events: UnboundedReceiver<DeskEvent>,
    ) -> Result<Option<Outcome>, String> {
        let session = self.join();
        let (desk, project) = (Arc::clone(&self.desk), self.ground.project.clone());
        let woken = tauri::async_runtime::spawn(async move {
            blocking(&desk, move |desk| desk.send_event(&project, &text)).await
        });
        self.follow(session, events, Some(woken)).await
    }

    /// Send what the session tells, up to the end of its turns.
    async fn tell(&mut self, told: Vec<SessionEvent>) {
        for event in told {
            let events = match &event {
                SessionEvent::UserMessage { .. } | SessionEvent::TurnStarted => Vec::new(),
                SessionEvent::AgentMessage { id, agent, model, text, usage } => {
                    let said = Said { id, agent, model: model.as_deref(), text, usage: *usage };
                    let mut events = self.encoder.comment(said);
                    if let Some(reason) = quiet_reason(text) {
                        self.quiet = true;
                        events.push(Encoder::custom("quiet", json!({ "reason": reason })));
                    }
                    events
                }
                SessionEvent::Panel { surface_id } => {
                    let (project, id) = (self.ground.project.clone(), surface_id.clone());
                    let read = blocking(&self.desk, move |desk| Ok(desk.surface(&project, &id)));
                    let surface = read.await.ok().flatten();
                    if surface.is_none() {
                        warn_unread_panel(surface_id);
                    }
                    surface.map(|surface| self.encoder.panel(&surface)).into_iter().collect()
                }
                SessionEvent::Waiting { id, text, .. } => {
                    self.encoder.waits(id, text);
                    Vec::new()
                }
                SessionEvent::ToolCall { id, name, input, state, .. } => {
                    self.encoder.tool(id, name, input.as_deref(), *state)
                }
                SessionEvent::Idle(outcome) => {
                    self.idle = Some(outcome.clone());
                    Vec::new()
                }
            };
            self.send(events);
        }
    }

    async fn happened(&mut self, session: &mut Session, event: DeskEvent) {
        match event {
            DeskEvent::Live(batch) => {
                if session.thread() == Some(batch.discussion_id.as_str()) {
                    let events = self.encoder.live(&batch);
                    self.send(events);
                }
            }
            DeskEvent::Discussion(discussion) => {
                let told = session.on_discussion(&discussion);
                self.tell(told).await;
            }
            DeskEvent::Turn(turn) => {
                self.encoder.name_turn(&turn.id, &turn.nickname);
                if self.comment.is_some() && turn.trigger_comment_id == self.comment {
                    self.own.insert(turn.id.clone());
                }
                // Only the end of a turn reads, and a read must not hold the task.
                let mut read = None;
                if turn.state != AgentTurnState::Running
                    && session.thread() == Some(turn.origin.discussion_id())
                {
                    let project = session.project.clone();
                    let id = turn.origin.discussion_id().to_string();
                    let waits = turn.state == AgentTurnState::AwaitingReply;
                    let found = blocking(&self.desk, move |desk| {
                        let Some(discussion) = desk.discussion(&project, &id) else {
                            return Ok(None);
                        };
                        let text = match waits {
                            true => desk.waiting(&project, &discussion),
                            false => String::new(),
                        };
                        Ok(Some((discussion, text)))
                    });
                    read = found.await.ok().flatten();
                }
                let (discussion, waiting) = read.unzip();
                let told = session.on_turn(&turn, || discussion, |_| waiting.unwrap_or_default());
                if !told.is_empty() {
                    // A turn that runs again is not idle.
                    self.idle = None;
                }
                self.tell(told).await;
                if turn.state != AgentTurnState::Running {
                    let events = self.encoder.end_preview(&turn.id);
                    self.send(events);
                }
            }
        }
    }

    /// Follow the discussion until no turn of it runs. A run on an event also waits
    /// for what `woken` answers.
    async fn follow(
        &mut self,
        mut session: Session,
        mut events: UnboundedReceiver<DeskEvent>,
        mut woken: Option<tauri::async_runtime::JoinHandle<Result<Woken, String>>>,
    ) -> Result<Option<Outcome>, String> {
        let mut nudge = tokio::time::interval(NUDGE);
        nudge.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // The turn that an event started.
        let mut turn: Option<String> = None;
        loop {
            if woken.is_none() {
                let quiet = self.quiet && session.live_turns().is_empty();
                let over = match &turn {
                    Some(turn) => session.has_ended(turn) && self.idle.is_some(),
                    None => self.idle.is_some() || quiet,
                };
                if over {
                    return Ok(Some(self.idle.take().unwrap_or(Outcome::EndTurn)));
                }
            }
            tokio::select! {
                Some(event) = events.recv() => self.happened(&mut session, event).await,
                () = self.out.closed() => {
                    // The start of its own turn can still be held back.
                    self.desk.nudge();
                    while let Ok(event) = events.try_recv() {
                        self.happened(&mut session, event).await;
                    }
                    self.leave(&session).await;
                    return Ok(None);
                }
                answer = async { woken.as_mut().expect("the guard").await }, if woken.is_some() => {
                    woken = None;
                    match answer.unwrap_or_else(|_| Err("internal_error".to_string()))? {
                        Woken::Turn(id) => turn = Some(id),
                        Woken::Nobody => {
                            // The event of its comment can come later.
                            let after = self.join_again(&mut session).await?;
                            self.tell(after).await;
                            self.quiet = true;
                        }
                    }
                }
                _ = nudge.tick() => self.desk.nudge(),
            }
        }
    }

    /// The comments that the client does not have yet.
    async fn join_again(&self, session: &mut Session) -> Result<Vec<SessionEvent>, String> {
        let (project, id) = (session.project.clone(), session.thread().unwrap_or_default());
        let id = id.to_string();
        let found = blocking(&self.desk, move |desk| {
            desk.discussion(&project, &id).ok_or_else(|| "discussion_not_found".to_string())
        });
        Ok(session.on_discussion(&found.await?))
    }

    /// AGS-FR-YIZT.
    async fn leave(&self, session: &Session) {
        let turns: Vec<String> =
            session.live_turns().into_iter().filter(|turn| self.own.contains(turn)).collect();
        let project = session.project.clone();
        let _ = blocking(&self.desk, move |desk| {
            turns.iter().for_each(|turn| desk.cancel(&project, turn));
            Ok(())
        })
        .await;
    }

    /// AGS-FR-ZXLT.
    async fn dream(&mut self) -> Result<Option<Outcome>, String> {
        let (sender, mut calls) = unbounded_channel();
        let (desk, project) = (Arc::clone(&self.desk), self.ground.project.clone());
        let mut dream = tauri::async_runtime::spawn(async move {
            let observer = Box::new(move |call| {
                let _ = sender.send(call);
            });
            blocking(&desk, move |desk| desk.dream(&project, observer)).await
        });
        let ended = loop {
            tokio::select! {
                // The calls first, so each one is told before the end.
                biased;
                Some(call) = calls.recv() => {
                    let state = match call.state {
                        ToolCallState::Running => ToolState::Running,
                        ToolCallState::Done => ToolState::Done,
                        ToolCallState::Failed => ToolState::Failed,
                    };
                    let input = call.key_input.as_deref();
                    let events = self.encoder.tool(&call.id, &call.tool, input, state);
                    self.send(events);
                }
                () = self.out.closed() => {
                    let project = self.ground.project.clone();
                    let _ = blocking(&self.desk, move |desk| {
                        desk.stop_dream(&project);
                        Ok(())
                    })
                    .await;
                    return Ok(None);
                }
                ended = &mut dream => break ended,
            }
        };
        let dream = ended.unwrap_or_else(|_| Err("dream_failed".to_string()))?;
        let value = serde_json::to_value(&dream).unwrap_or_default();
        self.send([Encoder::custom("dream", value)]);
        Ok(Some(match dream.record.outcome {
            DreamOutcome::Done => Outcome::EndTurn,
            DreamOutcome::Stopped => Outcome::Cancelled,
            DreamOutcome::Failed => Outcome::Failed("dream_failed".to_string()),
        }))
    }
}
