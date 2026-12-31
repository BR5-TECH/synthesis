//! The host of the jobs inside the application, and the report of a settled
//! background job: a comment of the application and a turn of the delegating
//! agent (RDG-FR-GTAH, RDG-FR-AKXF).

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use super::jobs::{Host, RemoteJobs, TaskRef};
use crate::agent_conversations::{turn_runs_in, ConversationOrigin, Roots};
use crate::comments::{self, DiscussionTarget, Participant};
use crate::delegation::record::{
    DelegatedTask, DelegatedTaskState, Delegation, DELEGATION_CHANGED,
};
use crate::delegation::remote::RemoteCause;
use crate::log_fields;
use crate::logging::{log_info, log_warn, Domain, BUFFER};
use crate::project::OpenProject as _;
use crate::project_scope::context::run_captured;
use crate::project_scope::events::EmitToProject;
use crate::project_scope::ProjectStores;
use crate::remote_agents::operations::{Context, NoToken};

/// The event of a job that needs the author or has settled.
pub const ATTENTION_EVENT: &str = "remote-job-attention";

/// RDG-FR-GTAH: how often a report looks whether the turn of the discussion ended.
const BUSY_WAIT: Duration = Duration::from_millis(500);

/// One report posts at a time, so no job is reported twice.
static REPORTING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Attention {
    kind: &'static str,
    discussion_id: String,
    target: Option<DiscussionTarget>,
    delegation_id: String,
    task_id: String,
    agent_name: String,
    state: DelegatedTaskState,
}

pub struct AppHost<R: Runtime> {
    app: AppHandle<R>,
    project: Option<String>,
}

impl<R: Runtime> AppHost<R> {
    /// The host for the project of the running code.
    pub fn new(app: &AppHandle<R>) -> Self {
        Self { app: app.clone(), project: crate::project_scope::context::current() }
    }

    fn in_project<T>(&self, work: impl FnOnce() -> T) -> T {
        run_captured(self.project.clone(), work)
    }

    fn with_context<T>(
        &self,
        work: impl FnOnce(&Context<'_>) -> Result<T, NoToken>,
    ) -> Result<T, NoToken> {
        self.in_project(|| {
            let context = crate::remote_agents::commands::context(&self.app)
                .map_err(|_| NoToken::Unreadable)?;
            work(&context)
        })
    }

    fn attention(&self, kind: &'static str, record: &Delegation, task_id: &str) {
        let Some(task) = record.task(task_id) else { return };
        let Some(remote) = &task.remote else { return };
        let payload = Attention {
            kind,
            discussion_id: record.discussion_id.clone(),
            target: remote.protocol.as_ref().map(|p| p.origin.target.clone()),
            delegation_id: record.id.clone(),
            task_id: task.id.clone(),
            agent_name: remote.agent_name.clone(),
            state: task.state,
        };
        self.in_project(|| {
            let _ = self.app.emit_project(ATTENTION_EVENT, payload);
        });
    }
}

impl<R: Runtime> Host for AppHost<R> {
    fn may_send(
        &self,
        address_id: &str,
        agent_key: &str,
        interface_url: &str,
    ) -> Result<(), NoToken> {
        self.with_context(|context| context.may_send(address_id, agent_key, interface_url))
    }

    fn token(&self, address_id: &str, url: &str) -> Result<Option<String>, NoToken> {
        self.with_context(|context| context.token_for(address_id, url))
    }

    fn changed(&self, record: &Delegation) {
        self.in_project(|| {
            let _ = self.app.emit_project(DELEGATION_CHANGED, record.clone().public());
        });
    }

    fn approval_waits(&self, record: &Delegation, task_id: &str) {
        self.attention("approval", record, task_id);
    }

    fn background_settled(&self, record: &Delegation, task_id: &str) {
        self.attention("settled", record, task_id);
        let origin = record
            .task(task_id)
            .and_then(|t| t.remote.as_ref()?.protocol.as_ref())
            .map(|p| p.origin.clone());
        let Some(origin) = origin else { return };
        let app = self.app.clone();
        let coordinator = record.coordinator.clone();
        self.in_project(|| {
            crate::project_scope::context::thread_spawn(move || report(&app, &origin, &coordinator))
        });
    }

    fn files_not_kept(&self, delegation_id: &str, task_id: &str, count: u32) {
        self.in_project(|| {
            log_warn(
                &self.app,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "returned files of a remote task are not kept",
                log_fields! {
                    "delegationId" => delegation_id,
                    "taskId" => task_id,
                    "count" => count,
                },
            );
        });
    }

    fn failed(&self, delegation_id: &str, task_id: &str, cause: RemoteCause) {
        self.in_project(|| {
            log_warn(
                &self.app,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "a remote task failed",
                log_fields! {
                    "delegationId" => delegation_id,
                    "taskId" => task_id,
                    "cause" => cause.code(),
                },
            );
        });
    }
}

/// The words of a settled state in the comment. No result and no question.
fn words(task: &DelegatedTask) -> &'static str {
    match task.state {
        DelegatedTaskState::Done => "is done",
        DelegatedTaskState::InputRequired => "asks for more input",
        DelegatedTaskState::Cancelled => "was cancelled",
        DelegatedTaskState::Refused => "was not sent",
        _ => "failed",
    }
}

/// The text of the comment of a settled job.
pub(super) fn report_body(tasks: &[DelegatedTask]) -> String {
    let lines: Vec<String> = tasks
        .iter()
        .map(|task| {
            let agent = task.remote.as_ref().map_or("", |r| r.agent_name.as_str());
            format!("- The remote task “{}” of {agent} {}.", task.title, words(task))
        })
        .collect();
    format!(
        "A background job of a remote agent has ended. The author did not write. Read the \
         remote results and continue in this discussion.\n\n{}",
        lines.join("\n")
    )
}

/// RDG-FR-GTAH: wait until no turn runs in the discussion, post the comment, and
/// start the turn of the delegating agent.
fn report<R: Runtime>(app: &AppHandle<R>, origin: &ConversationOrigin, coordinator: &str) {
    let jobs = app.project_store::<RemoteJobs>();
    let attached = jobs.store_path();
    let discussion_id = origin.discussion_id.as_str();
    while turn_runs_in(app, discussion_id) {
        std::thread::sleep(BUSY_WAIT);
        // The project closed. The next opening reports.
        if attached.is_none() || jobs.store_path() != attached {
            return;
        }
    }
    let _guard = REPORTING.lock().unwrap_or_else(|e| e.into_inner());
    let pending: Vec<(TaskRef, DelegatedTask)> = jobs
        .unreported(discussion_id)
        .into_iter()
        .filter(|(_, task)| {
            task.remote
                .as_ref()
                .and_then(|r| r.protocol.as_ref())
                .is_some_and(|p| p.report_comment_id.is_none())
        })
        .collect();
    if pending.is_empty() {
        return;
    }
    let refs: Vec<TaskRef> = pending.iter().map(|(at, _)| at.clone()).collect();
    let tasks: Vec<DelegatedTask> = pending.into_iter().map(|(_, task)| task).collect();
    match post_and_dispatch(app, &jobs, origin, coordinator, &refs, &report_body(&tasks)) {
        Ok(()) => log_info(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "a remote background job was reported",
            log_fields! { "discussionId" => discussion_id, "tasks" => refs.len() },
        ),
        Err(error) => log_warn(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "a remote background job was not reported",
            log_fields! {
                "discussionId" => discussion_id,
                "error" => crate::remote_agents::commands::code_of(&error),
            },
        ),
    }
}

fn post_and_dispatch<R: Runtime>(
    app: &AppHandle<R>,
    jobs: &RemoteJobs,
    origin: &ConversationOrigin,
    coordinator: &str,
    refs: &[TaskRef],
    body: &str,
) -> Result<(), String> {
    let project = app.open_project_state().ok_or_else(|| "no_project_open".to_string())?;
    let worktree = project.require_root()?;
    let synthesis = project.require_synthesis_root()?;
    let store = project.require_store()?;
    let key = project.slot_key();
    drop(project);
    let thread = comments::read_discussion_by_id(&store, &worktree, &origin.discussion_id)
        .ok_or_else(|| comments::ERR_DISCUSSION_NOT_FOUND.to_string())?;
    let (by, at) = (Participant::synthesis(), crate::notes::now_rfc3339());
    let comment_id = crate::notes::new_note_id();
    let thread = comments::append_agent_comment_with(
        &store,
        thread.log_ref(),
        &thread.id,
        comment_id.clone(),
        body.to_string(),
        Vec::new(),
        comments::Stamp { by: &by, at: &at },
    )?;
    jobs.set_report_comment(refs, &comment_id);
    comments::emit_discussion_changed(app, &thread);
    crate::agent_conversations::dispatch_impl(
        app,
        Roots::new(&worktree, &store).with_synthesis(&synthesis),
        &key,
        coordinator,
        origin.clone(),
        &comment_id,
    )
    .map(|_| ())
}
