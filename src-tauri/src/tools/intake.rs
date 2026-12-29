//! The intake tools (`ITL-intake-tools.md`): `submit_request`, `read_requests`,
//! and `reply_to_request`. With them an agent outside the application brings
//! work into the Factory. Each one calls the operation of
//! `FIN-factory-intake.md` and holds no rule of the intake. Only a connection
//! grant serves them.

use std::time::Duration;

use rig::tool::{ToolErrorKind, ToolExecutionError};
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Runtime};

use super::{log_tool_success, TOOL_DOMAINS};
use crate::factory::intake::model::{
    Answer, Reply, RequestSource, RequestState, RequestView, ERR_ANSWERS_INCOMPLETE,
    ERR_INVALID_REQUEST, ERR_NO_OPEN_QUESTIONS, ERR_NO_PLAN, ERR_QUESTIONS_OPEN,
    ERR_REQUEST_CLOSED, ERR_UNKNOWN_REQUEST,
};
use crate::factory::intake::ops::{self, Accepted, NewRequest};
use crate::factory::intake::{reading, turns::with_turns};
use crate::factory::orchestrator::model::ItemStatus;
use crate::factory::FactoryError;
use crate::log_fields;
use crate::logging::{self, LogSink, BUFFER};

pub const SUBMIT_REQUEST: &str = "submit_request";
pub const READ_REQUESTS: &str = "read_requests";
pub const REPLY_TO_REQUEST: &str = "reply_to_request";

pub const SUBMIT_REQUEST_DESCRIPTION: &str = "Hand a change that your user wants to the Factory of this project, in place of building it yourself. Write it like a ticket: what must change, why, and how the user sees that it is done. Add what you learned from the code, because the planning agent sees no code. The agent compares the request with the design, the specifications, and the plan, asks what is not clear, and proposes the work. The author approves it in Synthesis. Then call `read_requests` with the id.";
pub const READ_REQUESTS_DESCRIPTION: &str = "Read what became of the requests. With no id you get the list. With an id you get its state, the questions that wait, the proposed work, the approved work with its pull requests, and the messages. Set `wait_seconds` up to 45 to wait while the planning agent works. When questions wait, give your user the `questions_context`, where there is one, ask each one with its options, and send the answers with `reply_to_request`. When the request waits for the Go, tell your user and stop: do not read again and again.";
pub const REPLY_TO_REQUEST_DESCRIPTION: &str = "Answer the questions of a request, or send a message about it. Send the answer of your user to each question, as an option or in own words. Do not answer for your user where you do not know what they want. With a message you add a fact, or ask for a change of the proposed work. It approves nothing.";

/// ITL-FR-KALX: the longest wait of one read.
const MAX_WAIT_SECONDS: u64 = 45;
/// How often a waiting read looks at the request.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// A refusal of the group: a stable code for the log, and text for the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: String,
    message: String,
    kind: ToolErrorKind,
    retryable: bool,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refusal {}

fn refusal(
    code: &str,
    kind: ToolErrorKind,
    retryable: bool,
    message: impl Into<String>,
) -> Refusal {
    Refusal { code: code.to_string(), message: message.into(), kind, retryable }
}

/// ITL contract surface "Refusals".
fn refused(error: FactoryError) -> Refusal {
    use ToolErrorKind::{InvalidArgs, NotFound, Other, PermissionDenied};
    let (kind, retryable, message) = match error.code.as_str() {
        ERR_INVALID_REQUEST => (InvalidArgs, true, error.message.clone()),
        ERR_NO_PLAN => (
            PermissionDenied,
            false,
            "This project has no delivery plan that can take new work. Tell your user to choose a GitHub Project or a Flow file for it in Synthesis: Settings → GitHub and delivery → Delivery.".to_string(),
        ),
        ERR_UNKNOWN_REQUEST => (
            NotFound,
            true,
            "No request has this `request_id`. Call `read_requests` with no id for the list.".into(),
        ),
        ERR_REQUEST_CLOSED => (
            PermissionDenied,
            false,
            "The request is done or declined, so it takes no reply. Send a new request where your user wants more.".into(),
        ),
        ERR_NO_OPEN_QUESTIONS => (
            InvalidArgs,
            true,
            "No question of this request waits: the author can have answered in Synthesis. Read the request again.".into(),
        ),
        ERR_QUESTIONS_OPEN => (
            InvalidArgs,
            true,
            "Questions of this request wait. Read them with `read_requests`, and send `answers` in place of a message.".into(),
        ),
        ERR_ANSWERS_INCOMPLETE => (
            InvalidArgs,
            true,
            format!("{} Nothing was recorded. Send one answer to each question.", error.message),
        ),
        crate::factory::error::ERR_NO_PROJECT_OPEN => (
            Other,
            true,
            super::refusals::ToolRefusal::NoProjectOpen.to_string(),
        ),
        _ => (Other, true, "The requests of this project could not be read or written now.".into()),
    };
    refusal(&error.code, kind, retryable, message)
}

/// ITL-FR-CWIJ: what the agent does next.
fn next_of(state: RequestState) -> &'static str {
    match state {
        RequestState::InWork => "The planning agent works. Call `read_requests` with this id and `wait_seconds`.",
        RequestState::NeedsAnswers => "Ask your user each question, then send the answers with `reply_to_request`.",
        RequestState::WaitsForGo => "The author gives the Go in Synthesis. Tell your user what is proposed, and stop.",
        RequestState::Planned => "The work is approved, and the Factory builds it. There is nothing to do.",
        RequestState::Done => "The work is finished.",
        RequestState::Declined => "The author declined the request. Tell your user, and do not send it again.",
        RequestState::Answered => "The planning agent answered and proposed no work. Tell your user what `messages` says. A message continues the request.",
        RequestState::Failed => "The planning agent gave no answer. Tell your user the cause in `failure`. A message tries again.",
    }
}

/// ITL-FR-CWIJ: the same, with the work that waits for the author now.
fn next_of_view(view: &RequestView) -> String {
    let waits = |status: ItemStatus| view.work.iter().any(|w| w.status == status.as_str());
    let of_author = [
        (ItemStatus::AwaitingAuthor, "A run asks the author a question in Synthesis."),
        (ItemStatus::Failed, "A run failed, and the author decides in Synthesis what is next."),
        (ItemStatus::AwaitingMerge, "A pull request waits for its merge."),
    ];
    let mut text = next_of(view.state).to_string();
    if view.state == RequestState::Planned {
        for (_, words) in of_author.iter().filter(|(status, _)| waits(*status)) {
            text.push(' ');
            text.push_str(words);
        }
    }
    text
}

/// The names of the answer in the form of the arguments, `created_at` and not
/// `createdAt`: the window of the application reads the same shapes.
fn snake_keys(value: Value) -> Value {
    let snake = |key: &str| {
        key.chars().fold(String::new(), |mut out, c| {
            if c.is_ascii_uppercase() {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
            out
        })
    };
    match value {
        Value::Object(fields) => {
            fields.into_iter().map(|(key, value)| (snake(&key), snake_keys(value))).collect()
        }
        Value::Array(items) => items.into_iter().map(snake_keys).collect(),
        other => other,
    }
}

fn accepted(of: Accepted) -> Value {
    json!({
        "request_id": of.request_id, "state": of.state.as_str(), "next": next_of(of.state),
    })
}

/// ITL-FR-UTPQ: no record holds a text.
fn log_outcome<R: Runtime>(app: &AppHandle<R>, tool: &'static str, outcome: &Result<Value, Refusal>)
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    match outcome {
        Ok(_) => log_tool_success(app, &BUFFER, tool, log_fields! {}),
        Err(refusal) => logging::log_warn(
            app,
            &BUFFER,
            &TOOL_DOMAINS,
            "tool call refused",
            log_fields! {
                "tool" => tool, "reason" => &refusal.code, "retryable" => refusal.retryable,
            },
        ),
    }
}

/// What every tool of the group holds.
struct Base<R: Runtime> {
    app: AppHandle<R>,
    source: RequestSource,
}

impl<R: Runtime> Clone for Base<R> {
    fn clone(&self) -> Self {
        Base { app: self.app.clone(), source: self.source.clone() }
    }
}

/// ITL contract surface: `submit_request` arguments.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct SubmitArgs {
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub links: Option<Vec<String>>,
}

/// ITL contract surface: `read_requests` arguments.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ReadArgs {
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub wait_seconds: Option<u64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct AnswerArg {
    pub question: usize,
    #[serde(default)]
    pub option: Option<usize>,
    #[serde(default)]
    pub own_words: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// ITL contract surface: `reply_to_request` arguments.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ReplyArgs {
    pub request_id: String,
    #[serde(default)]
    pub answers: Option<Vec<AnswerArg>>,
    #[serde(default)]
    pub message: Option<String>,
}

impl<R: Runtime> Base<R>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    /// ITL-FR-LAWL.
    async fn submit(self, args: SubmitArgs) -> Result<Value, Refusal> {
        let sent = NewRequest {
            title: args.title,
            text: args.text,
            links: args.links.unwrap_or_default(),
        };
        with_turns(&self.app, |turns| ops::submit_impl(&self.app, turns, self.source, sent))
            .map(accepted)
            .map_err(refused)
    }

    /// ITL-FR-PZMN, ITL-FR-KALX.
    async fn read(self, args: ReadArgs) -> Result<Value, Refusal> {
        let app = &self.app;
        let named = args.request_id.as_deref().map(str::trim).filter(|id| !id.is_empty());
        let Some(id) = named else {
            let listed =
                with_turns(app, |turns| reading::list_impl(app, turns)).map_err(refused)?;
            return Ok(snake_keys(json!({ "requests": listed })));
        };
        let seconds = args.wait_seconds.unwrap_or_default().min(MAX_WAIT_SECONDS);
        let until = tokio::time::Instant::now() + Duration::from_secs(seconds);
        while with_turns(app, |turns| reading::is_in_work(app, turns, id)).map_err(refused)?
            && tokio::time::Instant::now() < until
        {
            tokio::time::sleep(LOOK_EVERY).await;
        }
        let view = with_turns(app, |turns| reading::read_impl(app, turns, id)).map_err(refused)?;
        Ok(snake_keys(json!({ "next": next_of_view(&view), "request": view })))
    }

    /// ITL-FR-WATH.
    async fn reply(self, args: ReplyArgs) -> Result<Value, Refusal> {
        let reply = match (args.answers, args.message) {
            (Some(answers), None) => Reply::Answers(
                answers
                    .into_iter()
                    .map(|a| Answer {
                        question: a.question,
                        option: a.option,
                        own_words: a.own_words,
                        note: a.note,
                    })
                    .collect(),
            ),
            (None, Some(message)) => Reply::Message(message),
            _ => {
                return Err(refusal(
                    "bad_reply",
                    ToolErrorKind::InvalidArgs,
                    true,
                    "Send `answers` or a `message`, and not both.",
                ))
            }
        };
        let id = args.request_id.trim();
        with_turns(&self.app, |turns| ops::reply_impl(&self.app, turns, &self.source, id, reply))
            .map(accepted)
            .map_err(refused)
    }
}

macro_rules! intake_tool {
    ($tool:ident, $name:expr, $description:expr, $args:ty, $parameters:expr, $run:ident) => {
        pub struct $tool<R: Runtime>(Base<R>);

        impl<R: Runtime> rig::tool::PortableTool for $tool<R>
        where
            AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
        {
            const NAME: &'static str = $name;
            type Args = $args;
            type Output = Value;
            type Error = Refusal;

            fn description(&self) -> String {
                $description.to_string()
            }

            fn parameters(&self) -> Value {
                $parameters
            }

            fn map_error(&self, error: Refusal) -> ToolExecutionError {
                ToolExecutionError::new(error.kind, error.message)
                    .with_retryable(error.retryable)
                    .with_code(error.code)
            }

            fn call(
                &self,
                arguments: $args,
            ) -> impl std::future::Future<Output = Result<Value, Refusal>> + Send {
                let base = self.0.clone();
                async move {
                    let app = base.app.clone();
                    let outcome = base.$run(arguments).await;
                    log_outcome(&app, $name, &outcome);
                    outcome
                }
            }
        }
    };
}

intake_tool!(
    SubmitRequestTool,
    SUBMIT_REQUEST,
    SUBMIT_REQUEST_DESCRIPTION,
    SubmitArgs,
    json!({
        "type": "object",
        "properties": {
            "title": { "type": "string", "description": "What changes, in one line of at most 200 characters." },
            "text": { "type": "string", "description": "The request in Markdown, at most 20,000 characters: what must change and for whom, why, and how the user sees that it works. Put what you learned from the code in a part of its own." },
            "links": { "type": "array", "items": { "type": "string" }, "description": "At most 10 addresses of tickets or documents, or paths in the project." },
        },
        "required": ["title", "text"],
    }),
    submit
);

intake_tool!(
    ReadRequestsTool,
    READ_REQUESTS,
    READ_REQUESTS_DESCRIPTION,
    ReadArgs,
    json!({
        "type": "object",
        "properties": {
            "request_id": { "type": "string", "description": "The id of one request. Leave it out for the list." },
            "wait_seconds": { "type": "integer", "minimum": 0, "maximum": MAX_WAIT_SECONDS, "description": "How long to wait while the state is `in_work`. It needs a `request_id`." },
        },
    }),
    read
);

intake_tool!(
    ReplyToRequestTool,
    REPLY_TO_REQUEST,
    REPLY_TO_REQUEST_DESCRIPTION,
    ReplyArgs,
    json!({
        "type": "object",
        "properties": {
            "request_id": { "type": "string", "description": "The id of the request." },
            "answers": {
                "type": "array",
                "description": "One answer to each question that waits. Not with `message`.",
                "items": {
                    "type": "object",
                    "properties": {
                        "question": { "type": "integer", "description": "The `position` of the question." },
                        "option": { "type": "integer", "description": "The `position` of the option that your user chose." },
                        "own_words": { "type": "string", "description": "The answer of your user where no option fits. Not with `option`." },
                        "note": { "type": "string", "description": "What your user added to the option." },
                    },
                    "required": ["question"],
                },
            },
            "message": { "type": "string", "description": "A fact, or a change of the proposed work, in Markdown. Not while questions wait, and not with `answers`." },
        },
        "required": ["request_id"],
    }),
    reply
);

/// ITL-FR-ELJJ: the three tools of one connection.
pub fn tools<R: Runtime>(app: &AppHandle<R>, source: &RequestSource) -> Vec<rig::tool::DynamicTool>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    use crate::agent_conversations::tool_wiring::erase_tool;
    let base = Base { app: app.clone(), source: source.clone() };
    vec![
        erase_tool(SubmitRequestTool(base.clone())),
        erase_tool(ReadRequestsTool(base.clone())),
        erase_tool(ReplyToRequestTool(base)),
    ]
}

#[cfg(test)]
mod tests;
