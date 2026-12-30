//! Read ticket tool (`RTK-read-ticket-tool.md`): one GitHub issue that the
//! author puts into the conversation, in the delivery plan or not.
//!
//! The text of a ticket comes from other people. So the tool answers only in a
//! turn that a person started (RTK-FR-ZHGS), it reads the repository of the
//! project alone (RTK-FR-WOLG), and it gives the count of the comments and never
//! their text (RTK-FR-WZYG).

use std::future::Future;

use rig::tool::ToolErrorKind;
use serde::{Deserialize, Serialize};

use super::plan_issue_read::BODY_MAX_CHARS;
use super::plan_refusals::{log_read_done, log_refused, PlanRefusal};
use super::require_open_project;
use crate::delivery::github::adapter::{IssueLink, TicketDetail};
use crate::delivery::github::plan_reads::close_reason_of;
use crate::delivery::github::tickets::{self, TicketError, TicketPlace, TicketReference};
use crate::delivery::settings::{DeliverySettings, IssueKind, TypeMapping};
use crate::flow_validation::model::Kind;
use crate::logging::{LogBuffer, LogSink, BUFFER};

#[cfg(test)]
mod tests;

pub const NAME: &str = "read_ticket";

pub const DESCRIPTION: &str = "Read a GitHub ticket that the author gives you: an issue of the repository of this project, in the delivery plan or not. Pass its address or its number. It returns the title, the description, the Type, the state, the relations, and where the ticket stands in the plan, with its tasks. It gives the count of the comments and of the images, and not what they hold: tell the author when one of them can matter. It reads no pull request and no ticket of another repository. Load the skill `ticket` for what to do with a ticket.";

pub const NO_PERSON: &str =
    "Only a message of the author lets you read a ticket. Work with what you have.";
pub const NO_REPOSITORY: &str = "The project has no GitHub repository that this application can read. Ask the author for the text of the ticket, or tell them to set the repository and the token.";
pub const NOT_AN_ADDRESS: &str = "Give the address of a GitHub issue, or its number.";
pub const ANOTHER_REPOSITORY: &str =
    "This ticket is not in the repository of this project. Ask the author for its text.";
pub const PULL_REQUEST: &str = "This number is a pull request and no ticket.";
pub const NO_SUCH_TICKET: &str = "The repository of this project has no such ticket, or the token cannot read it. Tell the author.";
pub const COULD_NOT_READ: &str = "The ticket could not be read from GitHub.";

fn refusal_of(error: TicketError) -> PlanRefusal {
    use ToolErrorKind::{InvalidArgs, NotFound, Other};
    let (kind, code, retryable, text) = match error {
        TicketError::NoRepository => (NotFound, "no_repository", false, NO_REPOSITORY),
        TicketError::AnotherRepository => {
            (InvalidArgs, "another_repository", false, ANOTHER_REPOSITORY)
        }
        TicketError::PullRequest => (InvalidArgs, "pull_request", false, PULL_REQUEST),
        TicketError::Missing => (NotFound, "no_such_ticket", false, NO_SUCH_TICKET),
        TicketError::Unreadable => (Other, "could_not_read", true, COULD_NOT_READ),
    };
    PlanRefusal::new(kind, code, retryable, text)
}

/// A number, or the text of an address or a number.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum TicketArg {
    Number(u64),
    Text(String),
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReadTicketArgs {
    pub ticket: TicketArg,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanPlace {
    pub id: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskOfTicket {
    pub id: String,
    pub name: String,
}

/// RTK-FR-TMLD to RTK-FR-BXWM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadTicketOutput {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub description: String,
    pub description_cut: bool,
    #[serde(rename = "type")]
    pub issue_type: Option<String>,
    pub kind: Option<Kind>,
    pub state: String,
    pub close_reason: Option<String>,
    pub labels: Vec<String>,
    pub milestone: Option<String>,
    pub parent: Option<u64>,
    pub sub_issues: Vec<u64>,
    pub blocked_by: Vec<u64>,
    pub writer: Option<String>,
    pub updated_at: String,
    pub comments: u64,
    pub images: usize,
    pub plan: Option<PlanPlace>,
    pub tasks: Vec<TaskOfTicket>,
    pub plan_unread: bool,
}

/// RTK-FR-JSUK: the kind that the Type maps to, or `None`.
pub(crate) fn kind_of(settings: &DeliverySettings, issue_type: Option<&str>) -> Option<Kind> {
    match settings.map_type(issue_type) {
        TypeMapping::Kind(IssueKind::Epic) => Some(Kind::Epic),
        TypeMapping::Kind(IssueKind::Feature) => Some(Kind::Feature),
        TypeMapping::Kind(IssueKind::Task) => Some(Kind::Task),
        TypeMapping::Kind(IssueKind::Defect) => Some(Kind::Defect),
        _ => None,
    }
}

/// The answer from what GitHub holds and from the place in the plan. Pure.
fn output_of(
    ticket: TicketDetail,
    settings: &DeliverySettings,
    place: TicketPlace,
) -> ReadTicketOutput {
    let TicketDetail { issue, writer, comments, .. } = ticket;
    // RTK-FR-XWJN: the images of the whole description, also of the part that is cut.
    let reduced = crate::document_images::reduce(&issue.body);
    let images = crate::document_images::images_of(&reduced.text).len();
    let numbers = |links: Vec<IssueLink>| links.iter().map(|l| l.number).collect();
    ReadTicketOutput {
        number: issue.number,
        url: issue.url,
        title: issue.title,
        description_cut: reduced.text.chars().count() > BODY_MAX_CHARS,
        description: reduced.text.chars().take(BODY_MAX_CHARS).collect(),
        kind: kind_of(settings, issue.issue_type.as_deref()),
        issue_type: issue.issue_type,
        close_reason: close_reason_of(&issue.state, issue.state_reason),
        state: issue.state,
        labels: issue.labels,
        milestone: issue.milestone_title,
        parent: issue.parent.map(|p| p.number),
        sub_issues: numbers(issue.sub_issues),
        blocked_by: numbers(issue.blocked_by),
        writer,
        updated_at: issue.updated_at,
        comments,
        images,
        plan: place.item.map(|(id, status)| PlanPlace { id, status }),
        tasks: place.tasks.into_iter().map(|(id, name)| TaskOfTicket { id, name }).collect(),
        plan_unread: place.unread,
    }
}

/// `read_ticket`.
pub struct ReadTicketTool<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    /// RTK-FR-ZHGS: a comment of a person or a speech started the turn.
    by_person: bool,
    buffer: &'static LogBuffer,
}

impl<R: tauri::Runtime> ReadTicketTool<R>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    pub fn new(app: tauri::AppHandle<R>, by_person: bool) -> Self {
        ReadTicketTool { app, by_person, buffer: &BUFFER }
    }

    #[cfg(test)]
    pub fn with_buffer(mut self, buffer: &'static LogBuffer) -> Self {
        self.buffer = buffer;
        self
    }

    async fn run(
        app: tauri::AppHandle<R>,
        by_person: bool,
        args: ReadTicketArgs,
    ) -> Result<ReadTicketOutput, PlanRefusal> {
        require_open_project(&app)?;
        if !by_person {
            let kind = ToolErrorKind::PermissionDenied;
            return Err(PlanRefusal::new(kind, "no_person_asked", false, NO_PERSON));
        }
        let reference = match &args.ticket {
            TicketArg::Number(number) => TicketReference::parse(&number.to_string()),
            TicketArg::Text(text) => TicketReference::parse(text),
        };
        let reference = reference
            .ok_or_else(|| PlanRefusal::invalid("not_a_ticket_address", NOT_AN_ADDRESS))?;
        crate::delivery::source::off_thread(move || {
            Ok(tickets::read_ticket(&app, &reference).map(|ticket| {
                let place = tickets::place_of(&app, ticket.issue.number, &ticket.issue.url);
                let settings = crate::delivery::source::project_root(&app)
                    .and_then(|root| crate::delivery::source::load_settings(&root))
                    .unwrap_or_default();
                output_of(ticket, &settings, place)
            }))
        })
        .await
        .map_err(|_| refusal_of(TicketError::Unreadable))?
        .map_err(refusal_of)
    }
}

impl<R: tauri::Runtime> rig::tool::PortableTool for ReadTicketTool<R>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    const NAME: &'static str = NAME;

    type Args = ReadTicketArgs;
    type Output = ReadTicketOutput;
    type Error = PlanRefusal;

    fn description(&self) -> String {
        DESCRIPTION.to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "ticket": { "type": ["string", "integer"], "description": "The address of the issue page on GitHub, or the number of the issue. For example: 'https://github.com/acme/widgets/issues/290', '#290', or 290." },
            },
            "required": ["ticket"],
        })
    }

    fn map_error(&self, error: Self::Error) -> rig::tool::ToolExecutionError {
        error.to_execution_error()
    }

    fn call(
        &self,
        arguments: Self::Args,
    ) -> impl Future<Output = Result<Self::Output, Self::Error>> + Send {
        let (app, by_person, buffer) = (self.app.clone(), self.by_person, self.buffer);
        async move {
            let outcome = Self::run(app.clone(), by_person, arguments).await;
            match &outcome {
                Ok(_) => log_read_done(&app, buffer, NAME, 1),
                Err(refusal) => {
                    log_refused(&app, buffer, NAME, refusal, crate::logging::Fields::new());
                }
            }
            outcome
        }
    }
}
