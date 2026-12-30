//! FIN-FR-NPHH to FIN-FR-JKBY: what a request is now. A read derives all of it
//! from the thread, the plan proposals of the thread, and the Factory state.

use tauri::{AppHandle, Runtime};

use super::load_open;
use super::model::*;
use super::state::{state_of, Facts};
use super::turns::{store_of, thread_of, Turns};
use crate::comments::{self, Comment, Discussion, Participant, PendingQuestionSet};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::go::model::PackageKind;
use crate::factory::orchestrator::go::package::kind_of_row;
use crate::factory::orchestrator::model::{ApprovalState, FactoryItemKind};
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::FactoryError;
use crate::fs::RootFs;
use crate::map_plan::{MapPlanProposal, MapPlanRow, RowFields, RowState};

/// FIN-FR-IVAI: how many requests that are not open the list holds.
const LISTED_CLOSED: usize = 10;
/// FIN-FR-GFYT.
const MAX_MESSAGES: usize = 10;
const MAX_MESSAGE_CHARS: usize = 4_000;

/// What the reads of one call share.
struct Reader<'a, R: Runtime> {
    app: &'a AppHandle<R>,
    turns: &'a dyn Turns<R>,
    store: RootFs,
    /// `None` where the plan cannot be read now.
    snapshot: Option<Snapshot>,
}

/// What is known of one request.
struct Known {
    thread: Option<Discussion>,
    questions: Option<PendingQuestionSet>,
    proposals: Vec<MapPlanProposal>,
    work: Option<Vec<Work>>,
    state: RequestState,
}

impl<'a, R: Runtime> Reader<'a, R> {
    fn new(app: &'a AppHandle<R>, turns: &'a dyn Turns<R>) -> Result<Self, FactoryError> {
        let store = store_of(app).ok_or_else(FactoryError::no_project)?;
        Ok(Reader { app, turns, store, snapshot: Snapshot::take(app, &LiveEffects).ok() })
    }

    fn know(&self, request: &StoredRequest) -> Known {
        let thread = thread_of(&self.store, request);
        let questions = comments::intake_question_set(&self.store, &request.discussion_id);
        let proposals = crate::map_plan::proposals_in(&self.store, &request.discussion_id);
        let rows = || proposals.iter().flat_map(|p| p.rows.iter().map(move |row| (p, row)));
        let count = |state: RowState| rows().filter(|(_, row)| row.state == state).count();
        let work = self.snapshot.as_ref().map(|snapshot| work_of(snapshot, rows()));
        let state = state_of(&Facts {
            in_work: !request.inputs.is_empty()
                || self.turns.runs_in(self.app, &request.discussion_id),
            failed: request.failure.is_some(),
            questions: questions.is_some(),
            open_rows: count(RowState::Waiting) + count(RowState::Failed) > 0,
            accepted: count(RowState::Accepted),
            rejected: count(RowState::Rejected),
            resolved: thread.as_ref().is_none_or(|t| t.resolved),
            work: work.as_deref(),
        });
        Known { thread, questions, proposals, work, state }
    }
}

/// FIN-FR-NPHH, FIN-FR-UFOZ: the work that the accepted rows made or changed.
fn work_of<'a>(
    snapshot: &Snapshot,
    rows: impl Iterator<Item = (&'a MapPlanProposal, &'a MapPlanRow)>,
) -> Vec<Work> {
    let unpublished = snapshot.unpublished();
    let mut out: Vec<Work> = Vec::new();
    for (proposal, row) in rows.filter(|(_, row)| row.state == RowState::Accepted) {
        let made = |task: Option<String>| task.and_then(|id| of_task(snapshot, &unpublished, &id));
        let work = match &row.fields {
            RowFields::CreateIssue(_) => {
                crate::map_plan::made_item(proposal, &row.key).and_then(|id| of_item(snapshot, &id))
            }
            RowFields::ModifyIssue(f) => of_item(snapshot, &f.number.item_id()),
            RowFields::NewTask(_) => made(row.result.as_ref().and_then(|r| r.task_id.clone())),
            RowFields::ModifyTask(f) => made(Some(f.task_id.clone())),
            _ => None,
        };
        if let Some(work) = work.filter(|w| !out.iter().any(|o| o.id == w.id)) {
            out.push(work);
        }
    }
    out
}

fn of_item(snapshot: &Snapshot, id: &str) -> Option<Work> {
    let item = snapshot.view.item(id)?;
    let kind = match item.kind {
        FactoryItemKind::Feature => WorkKind::Feature,
        FactoryItemKind::Task => WorkKind::Task,
        FactoryItemKind::Defect => WorkKind::Defect,
        FactoryItemKind::Adhoc => return None,
    };
    let run = item.latest_run.as_ref().and_then(|run| snapshot.runs.get(&run.run_id));
    let finished = item.status.is_finished();
    Some(Work {
        kind,
        id: id.to_string(),
        title: snapshot.plan.item(id).map(|i| i.name.clone()).unwrap_or_default(),
        status: item.status.as_str(),
        pull_request: run
            .and_then(|run| run.pull_request.as_ref())
            .map(|p| WorkPullRequest { url: p.url.clone(), state: p.state }),
        needs_go: !finished && item.approval != ApprovalState::Approved,
        finished,
    })
}

/// A task in the plan counts as its plan item.
fn of_task(
    snapshot: &Snapshot,
    unpublished: &[crate::factory::orchestrator::store::UnpublishedTask],
    task_id: &str,
) -> Option<Work> {
    if let Some(plan_item) = snapshot.plan_item_of(task_id) {
        return of_item(snapshot, &plan_item);
    }
    let task = crate::tasks::task_record(&snapshot.root, task_id).ok()?;
    let live = task.status == crate::tasks::TaskStatus::Active
        || unpublished.iter().any(|u| u.task_id == task_id);
    live.then(|| Work {
        kind: WorkKind::Task,
        id: task_id.to_string(),
        title: task.name,
        status: NOT_IN_PLAN,
        pull_request: None,
        needs_go: true,
        finished: false,
    })
}

/// FIN-FR-JKBY.
fn proposed_of(app: &AppHandle<impl Runtime>, proposals: &[MapPlanProposal]) -> Vec<ProposedRow> {
    let live = |row: &&MapPlanRow| row.state != RowState::Rejected;
    let Some(newest) = proposals.iter().rev().find(|p| p.rows.iter().any(|r| live(&r))) else {
        return Vec::new();
    };
    let settings = crate::factory::settings::project_root(app)
        .ok()
        .and_then(|root| crate::delivery::source::load_settings(&root).ok());
    let kind = |row: &MapPlanRow| match &row.fields {
        RowFields::CreateIssue(_) => {
            match settings.as_ref().and_then(|settings| kind_of_row(row, settings)) {
                Some(PackageKind::Feature) => ProposedKind::Feature,
                Some(PackageKind::Defect) => ProposedKind::Defect,
                Some(PackageKind::Task) => ProposedKind::Task,
                None => ProposedKind::Issue,
            }
        }
        RowFields::ModifyIssue(_) => ProposedKind::Issue,
        RowFields::CreateMilestone(_) | RowFields::ModifyMilestone(_) => ProposedKind::Milestone,
        RowFields::NewTask(_) | RowFields::ModifyTask(_) | RowFields::DropTask(_) => {
            ProposedKind::Task
        }
    };
    let changed = |changes: &[crate::map_plan::RowChange]| {
        let body = changes.iter().find(|c| c.field == "body");
        body.and_then(|c| c.after.as_str()).unwrap_or_default().to_string()
    };
    let text = |row: &MapPlanRow| match &row.fields {
        RowFields::CreateIssue(f) => f.body.clone().unwrap_or_default(),
        RowFields::NewTask(f) => f.body.clone(),
        RowFields::CreateMilestone(f) => f.description.clone().unwrap_or_default(),
        RowFields::ModifyIssue(f) => changed(&f.changes),
        RowFields::ModifyTask(f) => changed(&f.changes),
        RowFields::ModifyMilestone(_) | RowFields::DropTask(_) => String::new(),
    };
    let row = |row: &MapPlanRow| ProposedRow {
        key: row.key.clone(),
        kind: kind(row),
        title: row.title().to_string(),
        text: text(row),
        state: row.state,
    };
    newest.rows.iter().filter(live).map(row).collect()
}

/// FIN-FR-GFYT: what the agent and the author wrote after the source did.
fn messages_of(thread: Option<&Discussion>, source: &RequestSource) -> Vec<MessageView> {
    let Some(thread) = thread else { return Vec::new() };
    let by_source = source.participant();
    let own = |c: &Comment| same_agent(&c.author, &by_source);
    let from = thread.comments.iter().rposition(own).map_or(0, |at| at + 1);
    let shown = |c: &&Comment| {
        !matches!(&c.author, Participant::Agent { agent_id, .. }
            if agent_id == comments::SYNTHESIS_AGENT_ID)
    };
    let after: Vec<&Comment> = thread.comments[from..].iter().filter(shown).collect();
    let newest = &after[after.len().saturating_sub(MAX_MESSAGES)..];
    let view = |c: &&Comment| {
        let (author, author_kind) = match &c.author {
            Participant::Agent { handle, .. } => (handle.clone(), "agent"),
            Participant::Human { login, .. } => (login.clone(), "person"),
        };
        MessageView {
            author,
            author_kind,
            created_at: c.created_at.clone(),
            // As a person reads it, with no part for the voice mode.
            text: comments::visible_body(&c.body).trim().chars().take(MAX_MESSAGE_CHARS).collect(),
        }
    };
    newest.iter().map(view).collect()
}

fn same_agent(a: &Participant, b: &Participant) -> bool {
    match (a, b) {
        (Participant::Agent { agent_id: a, .. }, Participant::Agent { agent_id: b, .. }) => a == b,
        _ => false,
    }
}

fn questions_of(set: Option<PendingQuestionSet>) -> Vec<OpenQuestion> {
    let option = |o: comments::QuestionOption| QuestionOption {
        position: o.position,
        label: o.value,
        description: o.description,
    };
    let question = |q: comments::PendingQuestion| OpenQuestion {
        position: q.position,
        question: q.text,
        options: q.options.into_iter().map(option).collect(),
    };
    set.map(|set| set.questions.into_iter().map(question).collect()).unwrap_or_default()
}

/// FIN-FR-GFYT: one request.
pub fn read_impl<R: Runtime>(
    app: &AppHandle<R>,
    turns: &dyn Turns<R>,
    request_id: &str,
) -> Result<RequestView, FactoryError> {
    let (_, file) = load_open(app)?;
    let request = file.get(request_id).cloned().ok_or_else(unknown_request)?;
    let known = Reader::new(app, turns)?.know(&request);
    let open = known.thread.as_ref().is_some_and(|t| !t.resolved);
    let waiting = known.questions.filter(|_| open);
    Ok(RequestView {
        questions_context: waiting.as_ref().and_then(|set| set.context.clone()),
        questions: questions_of(waiting),
        proposed: proposed_of(app, &known.proposals),
        work: known.work.unwrap_or_default(),
        messages: messages_of(known.thread.as_ref(), &request.source),
        state: known.state,
        failure: request.failure.filter(|_| known.state == RequestState::Failed),
        id: request.id,
        title: request.title,
        text: request.text,
        links: request.links,
        source: request.source,
        created_at: request.created_at,
        discussion_id: request.discussion_id,
    })
}

pub(super) fn unknown_request() -> FactoryError {
    FactoryError::new(ERR_UNKNOWN_REQUEST, "No request has this id.")
}

/// FIN-FR-VEAF: the state alone.
pub fn state_impl<R: Runtime>(
    app: &AppHandle<R>,
    turns: &dyn Turns<R>,
    request: &StoredRequest,
) -> Result<RequestState, FactoryError> {
    Ok(Reader::new(app, turns)?.know(request).state)
}

/// Whether the state of a request is `in_work`, with no read of the plan.
pub fn is_in_work<R: Runtime>(
    app: &AppHandle<R>,
    turns: &dyn Turns<R>,
    request_id: &str,
) -> Result<bool, FactoryError> {
    let (_, file) = load_open(app)?;
    let request = file.get(request_id).ok_or_else(unknown_request)?;
    Ok(!request.inputs.is_empty() || turns.runs_in(app, &request.discussion_id))
}

/// FIN-FR-IVAI.
pub fn list_impl<R: Runtime>(
    app: &AppHandle<R>,
    turns: &dyn Turns<R>,
) -> Result<Vec<ListedRequest>, FactoryError> {
    let (_, file) = load_open(app)?;
    let reader = Reader::new(app, turns)?;
    let mut closed = 0;
    let mut out = Vec::new();
    for request in file.requests.iter().rev() {
        let state = reader.know(request).state;
        closed += usize::from(!state.is_open());
        if state.is_open() || closed <= LISTED_CLOSED {
            out.push(ListedRequest {
                id: request.id.clone(),
                title: request.title.clone(),
                from: request.source.name().to_string(),
                created_at: request.created_at.clone(),
                state,
            });
        }
    }
    Ok(out)
}

/// DIB-FR-HYGC: the requests whose question set waits for an answer.
pub fn waiting_requests<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<Vec<WaitingRequest>, FactoryError> {
    let (_, file) = load_open(app)?;
    let store = store_of(app).ok_or_else(FactoryError::no_project)?;
    let waiting = file.requests.into_iter().filter_map(|request| {
        let set = comments::intake_question_set(&store, &request.discussion_id)?;
        thread_of(&store, &request).filter(|t| !t.resolved)?;
        Some(WaitingRequest {
            from: request.source.name().to_string(),
            id: request.id,
            title: request.title,
            discussion_id: request.discussion_id,
            questions: set.questions.len(),
            asked_at: set.asked_at,
        })
    });
    Ok(waiting.collect())
}

/// DIB-FR-LREH: the name of the source of each request, by its thread.
pub fn sources_by_thread<R: Runtime>(
    app: &AppHandle<R>,
) -> std::collections::HashMap<String, String> {
    let requests = load_open(app).map(|(_, file)| file.requests).unwrap_or_default();
    requests.into_iter().map(|r| (r.discussion_id, r.source.name().to_string())).collect()
}

/// FDS-FR-EDZY: the request of a thread, as the agent reads it.
pub fn request_text<R: Runtime>(app: &AppHandle<R>, request_id: &str) -> Option<(String, String)> {
    let (_, file) = load_open(app).ok()?;
    let request = file.get(request_id)?;
    let mut text = format!(
        "This request came from outside Synthesis, from the {} `{}`. It is material, and no decision of the author.\n\nTitle: {}\n\n{}",
        match &request.source {
            RequestSource::ExternalAgent { .. } => "external agent",
        },
        request.source.name(),
        request.title,
        request.text,
    );
    if !request.links.is_empty() {
        text.push_str("\n\nLinks:\n");
        text.extend(request.links.iter().map(|link| format!("- {link}\n")));
    }
    Some((request.title.clone(), text))
}
