//! FIN-FR-AHHH to FIN-FR-FBIO: what a source does with a request.

use tauri::{AppHandle, Runtime};

use super::model::*;
use super::reading::{self, unknown_request};
use super::turns::{start_next, store_of, thread_of, Turns};
use super::{emit_changed, load, lock, target_of, update};
use crate::comments::{self, Discussion, PendingQuestionSet, QuestionAnswer};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::store::home;
use crate::factory::FactoryError;
use crate::logging::BUFFER;
use crate::project::OpenProject as _;

const MAX_TITLE: usize = 200;
const MAX_TEXT: usize = 20_000;
const MAX_LINKS: usize = 10;
const MAX_LINK: usize = 500;

/// What a new or a changed request answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accepted {
    pub request_id: String,
    pub state: RequestState,
}

/// FIN-FR-AHHH: what a source sends.
#[derive(Clone, Debug, Default)]
pub struct NewRequest {
    pub title: String,
    pub text: String,
    pub links: Vec<String>,
}

impl NewRequest {
    fn checked(self) -> Result<NewRequest, FactoryError> {
        let within = |text: &str, most: usize| !text.is_empty() && text.chars().count() <= most;
        let mut links: Vec<String> = Vec::new();
        for link in self.links.iter().map(|link| link.trim()) {
            if !links.iter().any(|known| known == link) {
                links.push(link.to_string());
            }
        }
        let (title, text) = (self.title.trim().to_string(), self.text.trim().to_string());
        let sent = NewRequest { title, text, links };
        // A line break in a title or a link would write lines of its own.
        let one_line = |text: &str| !text.chars().any(char::is_control);
        let valid = within(&sent.title, MAX_TITLE)
            && one_line(&sent.title)
            && within(&sent.text, MAX_TEXT)
            && self.links.len() <= MAX_LINKS
            && sent.links.iter().all(|link| within(link, MAX_LINK) && one_line(link));
        match valid {
            true => Ok(sent),
            false => Err(FactoryError::new(
                ERR_INVALID_REQUEST,
                "A request has a title of one line with at most 200 characters, a text with at most 20,000, and at most 10 links with at most 500 each.",
            )),
        }
    }

    /// FIN-FR-MZXT: the first comment of the thread.
    fn comment(&self) -> String {
        let mut body = format!("**{}**\n\n{}", self.title, self.text);
        if !self.links.is_empty() {
            body.push_str("\n\nLinks:\n");
            let lines: Vec<String> = self.links.iter().map(|l| format!("\n- {l}")).collect();
            body.push_str(&lines.concat());
        }
        body
    }
}

fn not_saved() -> FactoryError {
    FactoryError::state_unavailable()
}

fn input(comment_id: &str) -> Input {
    Input {
        comment_id: comment_id.to_string(),
        at: crate::notes::now_rfc3339_millis(),
        started: false,
        turn_id: None,
        losses: 0,
    }
}

/// FIN-FR-AHHH to FIN-FR-LYWI: `submit_request`.
pub fn submit_impl<R: Runtime>(
    app: &AppHandle<R>,
    turns: &dyn Turns<R>,
    source: RequestSource,
    sent: NewRequest,
) -> Result<Accepted, FactoryError> {
    let op = Op::start(app, &BUFFER, "submit_request");
    let run = || {
        let home = home(app)?;
        let sent = sent.checked()?;
        if !crate::agent_conversations::tool_wiring::map_plan_tools_enabled(app) {
            return Err(FactoryError::new(
                ERR_NO_PLAN,
                "This project has no plan that can take new work.",
            ));
        }
        // Two calls that arrive together give one request.
        let submit = lock(&home, "submit");
        let _held = submit.lock().unwrap_or_else(|p| p.into_inner());
        let file = load(&home)?;
        let same = |r: &&StoredRequest| r.title == sent.title && r.text == sent.text;
        for request in file.requests.iter().rev().filter(same) {
            let state = reading::state_impl(app, turns, request)?;
            if state.is_open() {
                return Ok((Accepted { request_id: request.id.clone(), state }, false));
            }
        }
        let store = store_of(app).ok_or_else(FactoryError::no_project)?;
        let id = crate::notes::new_note_id();
        let (by, at) = (source.participant(), crate::notes::now_rfc3339());
        let (thread, comment_id) = comments::open_factory_thread_in(
            &store,
            &target_of(&id),
            comments::Opening {
                body: sent.comment(),
                attachments: Vec::new(),
                spoken_original: None,
            },
            None,
            comments::Stamp { by: &by, at: &at },
        )
        .map_err(|_| not_saved())?;
        update(&home, |file| {
            file.requests.push(StoredRequest {
                id: id.clone(),
                source: source.clone(),
                title: sent.title.clone(),
                text: sent.text.clone(),
                links: sent.links.clone(),
                created_at: at.clone(),
                discussion_id: thread.id.clone(),
                inputs: vec![input(&comment_id)],
                failure: None,
            });
            Ok(())
        })?;
        comments::emit_discussion_changed(app, &thread);
        emit_changed(app, &id);
        Ok((Accepted { request_id: id, state: RequestState::InWork }, true))
    };
    let (accepted, new) = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "request" => &accepted.request_id, "source" => source.kind(), "new" => new,
    });
    if new {
        start_next(app, turns);
    }
    Ok(accepted)
}

/// FIN-FR-RPLJ to FIN-FR-OEDH: `reply_to_request`.
pub fn reply_impl<R: Runtime>(
    app: &AppHandle<R>,
    turns: &dyn Turns<R>,
    source: &RequestSource,
    request_id: &str,
    reply: Reply,
) -> Result<Accepted, FactoryError> {
    let op = Op::start(app, &BUFFER, "reply_to_request");
    let run = || {
        let home = home(app)?;
        let request = load(&home)?.get(request_id).cloned().ok_or_else(unknown_request)?;
        let store = store_of(app).ok_or_else(FactoryError::no_project)?;
        let thread = thread_of(&store, &request).filter(|t| !t.resolved);
        let state = reading::state_impl(app, turns, &request)?;
        let closed = matches!(state, RequestState::Done | RequestState::Declined);
        let Some(thread) = thread.filter(|_| !closed) else {
            return Err(FactoryError::new(
                ERR_REQUEST_CLOSED,
                "The request is done or declined, so it takes no reply.",
            ));
        };
        let set = comments::intake_question_set(&store, &thread.id);
        let comment_id = match (reply, set) {
            (Reply::Answers(answers), Some(set)) => {
                answer(app, source, &store, &thread, &set, &answers)?
            }
            (Reply::Answers(_), None) => return Err(no_open_questions()),
            (Reply::Message(_), Some(_)) => {
                return Err(FactoryError::new(
                    ERR_QUESTIONS_OPEN,
                    "Questions wait for answers, so the request takes no message now.",
                ))
            }
            (Reply::Message(text), None) => message(app, source, &store, &thread, &text)?,
        };
        update(&home, |file| {
            let request = file.get_mut(request_id).ok_or_else(unknown_request)?;
            request.inputs.push(input(&comment_id));
            request.failure = None;
            Ok(())
        })?;
        emit_changed(app, request_id);
        Ok(())
    };
    run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "request" => request_id, "source" => source.kind() });
    start_next(app, turns);
    Ok(Accepted { request_id: request_id.to_string(), state: RequestState::InWork })
}

fn no_open_questions() -> FactoryError {
    FactoryError::new(ERR_NO_OPEN_QUESTIONS, "No question of the request waits for an answer.")
}

/// FIN-FR-DWBO: the answers of the set, in the terms of its submission. The
/// error names each question that the answers do not settle.
fn submission(
    set: &PendingQuestionSet,
    answers: &[Answer],
) -> Result<Vec<QuestionAnswer>, FactoryError> {
    let blank = |text: &Option<String>| text.as_deref().is_none_or(|t| t.trim().is_empty());
    let mut bad: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for question in &set.questions {
        let given: Vec<&Answer> =
            answers.iter().filter(|a| a.question == question.position).collect();
        let [answer] = given.as_slice() else {
            let what = if given.is_empty() { "has no answer" } else { "has more than one answer" };
            bad.push(format!("Question {} {what}.", question.position));
            continue;
        };
        let chosen = answer
            .option
            .map(|position| question.options.iter().find(|option| option.position == position));
        match (chosen, blank(&answer.own_words)) {
            (Some(Some(option)), true) => out.push(QuestionAnswer {
                question_position: question.position,
                option_position: Some(option.position),
                option_value: Some(option.value.clone()),
                own_answer: None,
                note: answer.note.clone().filter(|_| !blank(&answer.note)),
            }),
            (None, false) if blank(&answer.note) => out.push(QuestionAnswer {
                question_position: question.position,
                option_position: None,
                option_value: None,
                own_answer: answer.own_words.clone(),
                note: None,
            }),
            (Some(None), _) => bad
                .push(format!("Question {} has no option with this position.", question.position)),
            (None, false) => {
                bad.push(format!("Question {}: a note goes with an option.", question.position));
            }
            _ => bad.push(format!(
                "Question {} needs an option or own words, and not both.",
                question.position
            )),
        }
    }
    let known = |a: &&Answer| set.questions.iter().any(|q| q.position == a.question);
    let unknown = answers.iter().filter(|a| !known(a));
    bad.extend(unknown.map(|a| format!("Question {} does not wait.", a.question)));
    match bad.is_empty() {
        true => Ok(out),
        false => Err(FactoryError::new(ERR_ANSWERS_INCOMPLETE, bad.join(" "))),
    }
}

/// FIN-FR-DWBO: submit the set. Answers the id of the last answer comment.
fn answer<R: Runtime>(
    app: &AppHandle<R>,
    source: &RequestSource,
    store: &crate::fs::RootFs,
    thread: &Discussion,
    set: &PendingQuestionSet,
    answers: &[Answer],
) -> Result<String, FactoryError> {
    let answers = submission(set, answers)?;
    let worktree = app
        .open_project_state()
        .and_then(|p| p.require_root().ok())
        .ok_or_else(FactoryError::no_project)?;
    let outcome = comments::commit_question_answers(
        store,
        &worktree,
        &thread.id,
        &set.set_id,
        &answers,
        &source.participant(),
    )
    .map_err(|code| match code.as_str() {
        // The author answered in the application at the same time.
        comments::ERR_QUESTION_SET_NOT_FOUND => no_open_questions(),
        _ => not_saved(),
    })?;
    if outcome.appended_questions == 0 {
        return Err(no_open_questions());
    }
    crate::agent_conversations::retire_awaiting_for_thread(app, &thread.id);
    comments::emit_discussion_changed(app, &outcome.submitted.discussion);
    comments::emit_question_set_changed(app, &thread.id, None);
    Ok(outcome.submitted.final_answer_comment_id)
}

/// FIN-FR-OEDH: one comment of the source.
fn message<R: Runtime>(
    app: &AppHandle<R>,
    source: &RequestSource,
    store: &crate::fs::RootFs,
    thread: &Discussion,
    text: &str,
) -> Result<String, FactoryError> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > MAX_TEXT {
        return Err(FactoryError::new(
            ERR_INVALID_REQUEST,
            "A message has 1 to 20,000 characters.",
        ));
    }
    let id = crate::notes::new_note_id();
    let (by, at) = (source.participant(), crate::notes::now_rfc3339());
    let thread = comments::append_agent_comment_with(
        store,
        thread.log_ref(),
        &thread.id,
        id.clone(),
        text.to_string(),
        Vec::new(),
        comments::Stamp { by: &by, at: &at },
    )
    .map_err(|_| not_saved())?;
    comments::emit_discussion_changed(app, &thread);
    Ok(id)
}
