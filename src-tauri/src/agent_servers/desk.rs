//! The production [`Desk`]: the discussions, the turns, and the events of the
//! application (APS-FR-LIDD to APS-FR-LJWZ).

use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Listener, Manager, Runtime};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use super::{Desk, DeskEvent, Place, Posted, Woken};
use crate::agent_conversations::{
    self as conversations, AgentTurn, ConversationOrigin, DreamObserver, Roots, TurnRegistry,
    AGENT_TURN_STATE_CHANGED, LIVE_TEXT,
};
use crate::agent_memory::model::Dream;
use crate::agent_surfaces::AgentSurface;
use crate::agents::{AgentAvailability, DEFAULT_AGENT_NICKNAME, RESERVED_NICKNAME};
use crate::comments::{
    self, CommentParts, Discussion, DiscussionTarget, FactorySurface, Participant, Stamp,
    DISCUSSION_CHANGED,
};
use crate::fs::RootFs;
use crate::global_settings::GlobalSettingsStore;
use crate::project::OpenProject as _;
use crate::project_scope::{context, ProjectScopes, ProjectStores as _};

/// The event that makes Tauri give the events that it holds back.
const HELD_EVENTS: &str = "acp-held-events";
/// How many tasks and notes a session can choose from.
const MAX_PLACES: usize = 50;

/// Opens the project at a path and answers its id.
pub type OpenProject = Box<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

type Subscribers = Arc<Mutex<Vec<UnboundedSender<DeskEvent>>>>;

pub struct AppDesk<R: Runtime> {
    app: AppHandle<R>,
    open: Option<OpenProject>,
    subscribers: Subscribers,
}

/// The roots of the project of the running code.
struct Ground {
    worktree: RootFs,
    store: RootFs,
    synthesis: RootFs,
    key: String,
    by: Participant,
}

impl Ground {
    fn roots(&self) -> Roots<'_> {
        Roots::new(&self.worktree, &self.store).with_synthesis(&self.synthesis)
    }
}

impl<R: Runtime> AppDesk<R> {
    /// `open` is absent where the program shows its projects in windows: a
    /// session then takes a project that is open there.
    pub fn new(app: AppHandle<R>, open: Option<OpenProject>) -> Self {
        let subscribers = Subscribers::default();
        // A listener runs while the registry of the turns holds its lock, so it
        // only passes the event on.
        let told = |subscribers: &Subscribers, event: DeskEvent| {
            let mut held = subscribers.lock().unwrap_or_else(|p| p.into_inner());
            held.retain(|s| s.send(event.clone()).is_ok());
        };
        let to = subscribers.clone();
        app.listen_any(AGENT_TURN_STATE_CHANGED, move |event| {
            if let Ok(turn) = serde_json::from_str::<AgentTurn>(event.payload()) {
                told(&to, DeskEvent::Turn(Box::new(turn)));
            }
        });
        let to = subscribers.clone();
        app.listen_any(DISCUSSION_CHANGED, move |event| {
            if let Ok(discussion) = serde_json::from_str::<Discussion>(event.payload()) {
                told(&to, DeskEvent::Discussion(Box::new(discussion)));
            }
        });
        let to = subscribers.clone();
        app.listen_any(LIVE_TEXT, move |event| {
            if let Ok(batch) = serde_json::from_str(event.payload()) {
                told(&to, DeskEvent::Live(Box::new(batch)));
            }
        });
        app.listen_any(HELD_EVENTS, |_| {});
        Self { app, open, subscribers }
    }

    fn ground(&self) -> Result<Ground, String> {
        let project = self.app.open_project_state().ok_or("no_project_open")?;
        Ok(Ground {
            worktree: project.require_root()?,
            store: project.require_store()?,
            synthesis: project.require_synthesis_root()?,
            key: project.slot_key(),
            by: comments::acting_participant(&self.app.state::<GlobalSettingsStore>(), &project)
                .unwrap_or_else(|_| Participant::local_human()),
        })
    }

    /// Append the comment, and open the discussion of the place where it has
    /// none yet.
    fn append(
        &self,
        ground: &Ground,
        place: &Place,
        discussion: Option<&str>,
        session: &str,
        text: &str,
    ) -> Result<(Discussion, String), String> {
        let at = crate::notes::now_rfc3339();
        let stamp = || Stamp { by: &ground.by, at: &at };
        let (store, body) = (&ground.store, text.to_string());
        let opening =
            |body| comments::Opening { body, attachments: Vec::new(), spoken_original: None };
        let existing = match (discussion, place) {
            (Some(id), _) => comments::read_discussion_by_id(store, &ground.worktree, id),
            (None, Place::Floor | Place::Planning | Place::Reconcile) => {
                let surface = match place {
                    Place::Floor => FactorySurface::Floor,
                    Place::Planning => FactorySurface::Roadmap,
                    _ => FactorySurface::Reconcile,
                };
                let target = DiscussionTarget::Factory { surface, subject: None };
                let opened = crate::factory::discussions::open_impl(
                    &self.app,
                    &crate::logging::BUFFER,
                    &target,
                );
                Some(opened.map_err(|e| e.code)?)
            }
            (None, Place::Note(id)) => comments::note_discussion_of(store, id),
            _ => None,
        };
        if let Some(found) = existing {
            let parts = CommentParts {
                body,
                quotes: Vec::new(),
                attachments: Vec::new(),
                spoken_original: None,
            };
            let log = found.log_ref();
            return comments::add_comment_with_selection(
                store,
                log,
                &found.id,
                parts,
                None,
                stamp(),
            );
        }
        let opened = match place {
            Place::Project => comments::open_project_discussion_in(store, session, body, stamp()),
            Place::Map => comments::open_map_discussion_in(store, None, opening(body), stamp())
                .map(|write| write.discussion),
            Place::Task(id) => comments::open_discussion_in(
                store,
                &ground.synthesis,
                &DiscussionTarget::Task { task_id: id.clone() },
                None,
                body,
                Vec::new(),
                stamp(),
            ),
            Place::Note(id) => comments::get_or_create_note_discussion_in(
                store,
                &ground.synthesis,
                id,
                body,
                Vec::new(),
                &ground.by,
                &at,
            )
            .map(|(discussion, _)| discussion),
            Place::Floor | Place::Planning | Place::Reconcile => {
                Err(comments::ERR_DISCUSSION_NOT_FOUND.to_string())
            }
        }?;
        let comment = opened.comments.last().map(|c| c.id.clone()).unwrap_or_default();
        Ok((opened, comment))
    }

    /// APS-FR-YYHD: the agents that `text` names, or those that the author named
    /// last in the discussion, or the default agent.
    fn dispatch(
        &self,
        ground: &Ground,
        discussion: &Discussion,
        comment_id: &str,
        text: &str,
    ) -> Result<Vec<String>, String> {
        use crate::factory::discussions::{routing::dispatch_slot_turn, tags::names};
        let settings = self.app.state::<GlobalSettingsStore>();
        let mut roster =
            crate::agents::list_project_agents_impl(&settings, &ground.key, &ground.synthesis)?;
        // RAC-FR-WXWX: a call by name reaches a remote agent here too.
        let remote = crate::remote_agents::conversation_roster::entries(&self.app, &roster);
        roster.extend(remote);
        let named_in = |text: &str| -> Vec<String> {
            let everyone = names(text, RESERVED_NICKNAME);
            let reached = roster.iter().filter(|a| match a.availability {
                AgentAvailability::Shadowed => false,
                AgentAvailability::Ready if everyone => true,
                AgentAvailability::RemoteUnavailable if everyone => false,
                _ => names(text, &a.agent.nickname),
            });
            reached.map(|a| a.agent.nickname.clone()).collect()
        };
        let slot = discussion.target.factory_owner().is_some();
        let mut named = named_in(text);
        if named.is_empty() && !slot {
            // CTA-FR-QNBS: the agents that the author last talked to.
            let said = discussion.comments.iter().rev();
            let said = said.filter(|c| matches!(c.author, Participant::Human { .. }));
            named = said.map(|c| named_in(&c.body)).find(|n| !n.is_empty()).unwrap_or_default();
        }
        let origin = ConversationOrigin::of(discussion);
        let roots = ground.roots();
        if !named.is_empty() {
            let group = conversations::dispatch_group_impl(
                &self.app,
                roots,
                &ground.key,
                &named,
                origin,
                comment_id,
            )?;
            if group.turns.is_empty() {
                return Err(group
                    .refusals
                    .into_iter()
                    .next()
                    .map(|r| r.failure)
                    .unwrap_or_default());
            }
            return Ok(group.turns.into_iter().map(|t| t.id).collect());
        }
        if slot {
            return dispatch_slot_turn(&self.app, discussion, comment_id).map(|id| vec![id]);
        }
        let nickname = DEFAULT_AGENT_NICKNAME;
        conversations::dispatch_impl(&self.app, roots, &ground.key, nickname, origin, comment_id)
            .map(|turn| vec![turn.id])
    }
}

impl<R: Runtime> Desk for AppDesk<R> {
    fn open_project(&self, path: &str) -> Result<String, String> {
        if let Some(open) = &self.open {
            return open(path);
        }
        let wanted = crate::fs::real_path(path);
        let ids = self.app.state::<ProjectScopes>().project_ids();
        let found = ids.into_iter().find(|id| {
            context::run_in(id, || {
                let root = self.app.open_project_state().and_then(|p| p.require_root().ok());
                root.is_some_and(|r| crate::fs::real_path(r.path()) == wanted)
            })
        });
        found.ok_or_else(|| "No project is open at this path. Open it in the application.".into())
    }

    fn only_project(&self) -> Result<String, String> {
        let mut ids = self.app.state::<ProjectScopes>().project_ids();
        // A command can name a project that is not open, and it then has a scope.
        ids.retain(|id| {
            context::run_in(id, || {
                self.app.open_project_state().is_some_and(|p| p.require_root().is_ok())
            })
        });
        match ids.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err("No project is open. Name one in `state.project`.".into()),
            _ => Err("More than one project is open. Name one in `state.project`.".into()),
        }
    }

    fn dashboard(&self, project: &str) -> Result<Discussion, String> {
        context::run_in(project, || {
            let floor = DiscussionTarget::floor();
            crate::factory::discussions::open_impl(&self.app, &crate::logging::BUFFER, &floor)
                .map_err(|e| e.code)
        })
    }

    fn places(&self, project: &str) -> Vec<(Place, String)> {
        context::run_in(project, || {
            let mut out = vec![
                (Place::Project, "The project".to_string()),
                (Place::Map, "The Map".into()),
                (Place::Floor, "The Dashboard conversation".into()),
                (Place::Planning, "Factory planning".into()),
                (Place::Reconcile, "Reconcile".into()),
            ];
            let Ok(ground) = self.ground() else { return out };
            let tasks = crate::tasks::list_tasks_impl(&ground.synthesis).tasks;
            let open = tasks.into_iter().filter(|d| d.status == crate::tasks::TaskStatus::Active);
            out.extend(open.take(MAX_PLACES).map(|d| (Place::Task(d.id), d.name)));
            let notes = crate::notes::list_all_notes_in(&ground.synthesis, &ground.store);
            out.extend(notes.into_iter().take(MAX_PLACES).map(|item| {
                let name = item.note.body.chars().take(60).collect();
                (Place::Note(item.note.id), name)
            }));
            out
        })
    }

    fn post(
        &self,
        project: &str,
        place: &Place,
        discussion: Option<&str>,
        session: &str,
        text: &str,
    ) -> Result<Posted, String> {
        context::run_in(project, || {
            let ground = self.ground()?;
            let (discussion, comment_id) =
                self.append(&ground, place, discussion, session, text)?;
            // The steps of `add_comment` after its append.
            conversations::note_author_comment(&self.app, &comment_id);
            conversations::retire_recoverable_for_human_comment(&self.app, &discussion.id);
            comments::emit_discussion_changed(&self.app, &discussion);
            let turns = self.dispatch(&ground, &discussion, &comment_id, text);
            Ok(Posted { discussion, comment_id, turns })
        })
    }

    fn cancel(&self, project: &str, turn_id: &str) {
        context::run_in(project, || {
            let turns = self.app.project_store::<TurnRegistry>();
            let progress = self.app.project_store::<crate::progress::ProgressRegistry>();
            // A turn that ended already is no failure.
            let _ = conversations::cancel_impl(&self.app, &turns, &progress, turn_id);
        });
    }

    fn discussion(&self, project: &str, id: &str) -> Option<Discussion> {
        context::run_in(project, || {
            let ground = self.ground().ok()?;
            comments::read_discussion_by_id(&ground.store, &ground.worktree, id)
        })
    }

    fn sessions(&self) -> Vec<(String, Discussion)> {
        let mut out = Vec::new();
        crate::project_scope::for_each_project(&self.app, || {
            let Ok(ground) = self.ground() else { return };
            let path = ground.worktree.path().to_string_lossy().into_owned();
            let found = comments::fold_project_discussions(&ground.store);
            out.extend(found.into_iter().map(|d| (path.clone(), d)));
        });
        out
    }

    fn surface(&self, project: &str, id: &str) -> Option<AgentSurface> {
        context::run_in(project, || {
            crate::agent_surfaces::store::get_impl(&self.ground().ok()?.store, id).ok()
        })
    }

    fn waiting(&self, project: &str, discussion: &Discussion) -> String {
        context::run_in(project, || match self.ground() {
            Ok(ground) => conversations::waiting_text(ground.roots(), discussion),
            Err(_) => String::new(),
        })
    }

    fn subscribe(&self) -> UnboundedReceiver<DeskEvent> {
        let (sender, receiver) = unbounded_channel();
        self.subscribers.lock().unwrap_or_else(|p| p.into_inner()).push(sender);
        receiver
    }

    fn nudge(&self) {
        let _ = self.app.emit(HELD_EVENTS, ());
    }

    fn send_event(&self, project: &str, text: &str) -> Result<Woken, String> {
        use crate::factory::maintainer::wake::{send_test_event, LiveWaker};
        context::run_in(project, || {
            let started = send_test_event(&self.app, &LiveWaker, text)?;
            Ok(started.map_or(Woken::Nobody, Woken::Turn))
        })
    }

    fn dream(&self, project: &str, observer: DreamObserver) -> Result<Dream, String> {
        context::run_in(project, || {
            conversations::dreaming::dream_now(&self.app, &observer)
                .map_err(|refused| refused.code().to_string())?
                .ok_or_else(|| "dream_failed".to_string())
        })
    }

    fn stop_dream(&self, project: &str) {
        context::run_in(project, || conversations::dreaming::stop_dream(&self.app));
    }
}
