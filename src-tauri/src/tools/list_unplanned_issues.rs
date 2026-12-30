//! List unplanned issues tool (`LUI-list-unplanned-issues-tool.md`): the open
//! issues of the repository of the project that have no plan item.
//!
//! The titles and the labels come from other people. So the tool answers only in
//! a turn that a person started (LUI-FR-HZNE), and it reads no text and no
//! comment of an issue (LUI-FR-PCUY).

use std::collections::HashSet;
use std::future::Future;

use rig::tool::ToolErrorKind;
use serde::{Deserialize, Serialize};

use super::plan_issue_read::{size_of, LIST_DEFAULT, LIST_MAX, WORDS};
use super::plan_refusals::{
    log_read_done, log_refused, plan_is_unavailable, plan_unavailable, PlanRefusal,
};
use super::require_open_project;
use crate::delivery::github::adapter::{OpenIssue, OpenIssues};
use crate::delivery::github::plan::issue_id;
use crate::delivery::github::plan_fields::ticket_url;
use crate::delivery::github::tickets::{self, TicketError};
use crate::delivery::source::DeliverySource;
use crate::logging::{LogBuffer, LogSink, BUFFER};

#[cfg(test)]
mod tests;

pub const NAME: &str = "list_unplanned_issues";

pub const DESCRIPTION: &str = "List the open issues of the repository of this project that are not in the delivery plan: number, title, Type, state, and labels. It gives them in pages: read each page, until you have `total` issues, before you propose a change of the plan. Read one issue in full with `read_ticket`. It reads no description, no comment, and no pull request. It answers only in a turn that the author started.";

pub const NO_PERSON: &str =
    "Only a message of the author lets you list these issues. Work with what you have.";
pub const NO_REPOSITORY: &str = "The project has no GitHub repository that this application can read. Tell the author to set the repository and the token.";
pub const PLAN_NOT_READ: &str =
    "The delivery plan could not be read, so the issues that are not in it are not known.";
pub const COULD_NOT_READ: &str = "The issues could not be read from GitHub.";

fn plan_not_read() -> PlanRefusal {
    PlanRefusal::new(ToolErrorKind::Other, "plan_not_read", true, PLAN_NOT_READ)
}

fn issues_refusal(error: TicketError) -> PlanRefusal {
    match error {
        TicketError::NoRepository => {
            PlanRefusal::new(ToolErrorKind::NotFound, "no_repository", false, NO_REPOSITORY)
        }
        _ => PlanRefusal::new(ToolErrorKind::Other, "could_not_read", true, COULD_NOT_READ),
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListUnplannedIssuesArgs {
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnplannedIssueRow {
    pub number: u64,
    pub title: String,
    #[serde(rename = "type")]
    pub issue_type: Option<String>,
    pub state: &'static str,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListUnplannedIssuesOutput {
    pub total: usize,
    pub offset: usize,
    pub cut: bool,
    pub plan_stale: bool,
    pub issues: Vec<UnplannedIssueRow>,
}

/// What the plan holds: the item ids of a GitHub plan, or the addresses that the
/// ticket lines of a Flow plan name.
#[derive(Debug, Default)]
struct Planned {
    ids: HashSet<String>,
    urls: HashSet<String>,
    stale: bool,
}

impl Planned {
    fn holds(&self, issue: &OpenIssue) -> bool {
        self.ids.contains(&issue_id(issue.number))
            || self.urls.contains(&issue.url.to_ascii_lowercase())
    }
}

/// LUI-FR-DRAX, LUI-FR-SQJF, LUI-FR-BHRS, LUI-FR-CWIM: the plan, read from
/// GitHub now where `fresh` holds. A project with no plan holds no issue.
/// Blocking.
fn planned<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    fresh: bool,
) -> Result<Planned, PlanRefusal> {
    let source = crate::delivery::source::resolve_source(app).map_err(|_| plan_not_read())?;
    let mut planned = Planned::default();
    match source {
        DeliverySource::None { .. } => {}
        DeliverySource::Github { .. } => {
            let plan = crate::delivery::github::load_plan_impl(app, fresh).map_err(|error| {
                match plan_is_unavailable(&error) {
                    true => plan_unavailable(app, &WORDS),
                    false => plan_not_read(),
                }
            })?;
            planned.ids = plan.document.items.into_iter().map(|item| item.id).collect();
            planned.stale = plan.stale;
        }
        DeliverySource::File { flow_id, .. } => {
            let root = crate::delivery::source::project_root(app).map_err(|_| plan_not_read())?;
            let flow = crate::delivery::source::publish::read_valid_flow(&root, &flow_id)
                .map_err(|_| plan_unavailable(app, &WORDS))?;
            let descriptions = flow.items.iter().filter_map(|i| i.description.as_deref());
            planned.urls =
                descriptions.filter_map(ticket_url).map(str::to_ascii_lowercase).collect();
        }
    }
    Ok(planned)
}

/// LUI-FR-WMBT, LUI-FR-NGEK: one page of the open issues that the plan does not
/// hold, in the order of the number. Pure.
fn page_of(
    open: OpenIssues,
    planned: &Planned,
    offset: usize,
    limit: usize,
) -> ListUnplannedIssuesOutput {
    let mut outside: Vec<OpenIssue> =
        open.issues.into_iter().filter(|issue| !planned.holds(issue)).collect();
    outside.sort_by_key(|issue| issue.number);
    let total = outside.len();
    let issues = outside
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|issue| UnplannedIssueRow {
            number: issue.number,
            title: issue.title,
            issue_type: issue.issue_type,
            state: "open",
            labels: issue.labels,
        })
        .collect();
    ListUnplannedIssuesOutput { total, offset, cut: open.cut, plan_stale: planned.stale, issues }
}

/// `list_unplanned_issues`.
pub struct ListUnplannedIssuesTool<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    /// LUI-FR-HZNE: a comment of a person or a speech started the turn.
    by_person: bool,
    buffer: &'static LogBuffer,
}

impl<R: tauri::Runtime> ListUnplannedIssuesTool<R>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    pub fn new(app: tauri::AppHandle<R>, by_person: bool) -> Self {
        ListUnplannedIssuesTool { app, by_person, buffer: &BUFFER }
    }

    #[cfg(test)]
    pub fn with_buffer(mut self, buffer: &'static LogBuffer) -> Self {
        self.buffer = buffer;
        self
    }

    async fn run(
        app: tauri::AppHandle<R>,
        by_person: bool,
        args: ListUnplannedIssuesArgs,
    ) -> Result<ListUnplannedIssuesOutput, PlanRefusal> {
        require_open_project(&app)?;
        if !by_person {
            let kind = ToolErrorKind::PermissionDenied;
            return Err(PlanRefusal::new(kind, "no_person_asked", false, NO_PERSON));
        }
        let limit = size_of(args.limit, LIST_DEFAULT, LIST_MAX);
        let offset = args.offset.map_or(0, |o| usize::try_from(o).unwrap_or(0));
        crate::delivery::source::off_thread(move || {
            Ok(planned(&app, offset == 0).and_then(|planned| {
                let open = tickets::open_issues(&app).map_err(issues_refusal)?;
                Ok(page_of(open, &planned, offset, limit))
            }))
        })
        .await
        .map_err(|_| issues_refusal(TicketError::Unreadable))?
    }
}

impl<R: tauri::Runtime> rig::tool::PortableTool for ListUnplannedIssuesTool<R>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    const NAME: &'static str = NAME;

    type Args = ListUnplannedIssuesArgs;
    type Output = ListUnplannedIssuesOutput;
    type Error = PlanRefusal;

    fn description(&self) -> String {
        DESCRIPTION.to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "limit": { "type": "integer", "description": "The most issues to return. 50 by default, 100 at most." },
                "offset": { "type": "integer", "description": "The number of issues to skip. 0 by default." },
            },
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
                Ok(page) => log_read_done(&app, buffer, NAME, page.issues.len()),
                Err(refusal) => {
                    log_refused(&app, buffer, NAME, refusal, crate::logging::Fields::new());
                }
            }
            outcome
        }
    }
}
