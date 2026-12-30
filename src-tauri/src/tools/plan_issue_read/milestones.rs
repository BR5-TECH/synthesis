//! `list_plan_milestones` — the fourth read tool of the delivery plan
//! (`PIR-plan-issue-read-tools.md` PIR-FR-QMLB to PIR-FR-ZNSA).
//!
//! It lists the milestones of the polling repository, open and closed, with
//! the count of open and closed plan issues of each. It reads milestones only:
//! the issues come from `list_plan_issues`. It writes nothing (PIR-FR-NBCT).

use std::future::Future;

use serde::{Deserialize, Serialize};

use super::{
    gate, log_outcome, read_refusal, size_of, text_of, PlanRefusal, Turn, LIST_DEFAULT, LIST_MAX,
    WORDS,
};
use crate::agent_conversations::ConversationOrigin;
use crate::delivery::github::plan_milestones::{self, PlanMilestoneRow};
use crate::logging::LogSink;

/// PIR-FR-NBCT.
pub const NAME: &str = "list_plan_milestones";

/// PIR-FR-ZNSA: the fixed description of the contract surface.
pub const DESCRIPTION: &str = "List the milestones of the repository of the delivery plan, open and closed: number, title, description, due date, state, and the count of open and closed plan issues of each. It reads milestones only. The issues of a milestone come from `list_plan_issues`. Use it before you propose to create, change, close, or reopen a milestone.";

/// PIR-FR-TWKD: a description is cut at this many characters.
pub(super) const DESCRIPTION_MAX_CHARS: usize = 2000;

/// The arguments, as the model composed them. Unknown fields are ignored
/// (TLC-FR-07).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListPlanMilestonesArgs {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub offset: Option<i64>,
}

/// PIR-FR-TWKD: a row of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanMilestoneRowOut {
    /// PIR-FR-ERTZ: a GitHub number, or a Flow item id.
    pub number: crate::map_plan::PlanNumber,
    pub title: String,
    pub description: String,
    pub description_cut: bool,
    pub due: Option<String>,
    pub state: String,
    pub open_issues: u64,
    pub closed_issues: u64,
    pub url: String,
}

impl From<PlanMilestoneRow> for PlanMilestoneRowOut {
    fn from(row: PlanMilestoneRow) -> Self {
        let description_cut = row.description.chars().count() > DESCRIPTION_MAX_CHARS;
        let description = if description_cut {
            row.description.chars().take(DESCRIPTION_MAX_CHARS).collect()
        } else {
            row.description
        };
        PlanMilestoneRowOut {
            number: row.number.into(),
            title: row.title,
            description,
            description_cut,
            due: row.due,
            state: row.state,
            open_issues: row.open_issues,
            closed_issues: row.closed_issues,
            url: row.url,
        }
    }
}

/// PIR-FR-HCYN: `stale` and `error` say that GitHub could not be read and the
/// answer holds the plan milestones of the read cache.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListPlanMilestonesOutput {
    pub total: usize,
    pub offset: usize,
    pub read_at: String,
    pub stale: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub milestones: Vec<PlanMilestoneRowOut>,
}

/// PIR-FR-ZNSA, TLC-FR-06.
pub fn parameters() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "state": { "type": "string", "enum": ["open", "closed"], "description": "Only milestones in this state." },
            "limit": { "type": "integer", "description": "The most milestones to return. 50 by default, 100 at most." },
            "offset": { "type": "integer", "description": "The number of matching milestones to skip. 0 by default." },
        },
    })
}

/// `list_plan_milestones`.
pub struct ListPlanMilestonesTool<R: tauri::Runtime>(Turn<R>);

impl<R: tauri::Runtime> ListPlanMilestonesTool<R>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    /// TLC-FR-15: bound to the project handle and the turn's origin. It names no
    /// milestone and no repository.
    pub fn new(app: tauri::AppHandle<R>, origin: ConversationOrigin) -> Self {
        ListPlanMilestonesTool(Turn::new(app, origin))
    }

    /// The same tool, reporting into `buffer`.
    #[cfg(test)]
    pub fn with_buffer(mut self, buffer: &'static crate::logging::LogBuffer) -> Self {
        self.0.buffer = buffer;
        self
    }

    async fn run(
        app: tauri::AppHandle<R>,
        _origin: ConversationOrigin,
        args: ListPlanMilestonesArgs,
    ) -> Result<ListPlanMilestonesOutput, PlanRefusal> {
        gate(&app, &WORDS)?;
        let limit = size_of(args.limit, LIST_DEFAULT, LIST_MAX);
        let offset = args.offset.map_or(0, |o| usize::try_from(o).unwrap_or(0));
        let state = text_of(&args.state).map(|s| s.to_lowercase());
        // PIR-FR-ERTZ: the milestone items of a Flow plan.
        if let Some(plan) = super::flow::read(&app).await? {
            return Ok(super::flow::milestones(&plan, state.as_deref(), limit, offset));
        }
        let read = plan_milestones::read_plan_milestones(app.clone())
            .await
            .map_err(|e| read_refusal(&app, &e))?;
        let matching: Vec<PlanMilestoneRow> = read
            .milestones
            .into_iter()
            .filter(|m| state.as_deref().is_none_or(|s| m.state == s))
            .collect();
        let total = matching.len();
        Ok(ListPlanMilestonesOutput {
            total,
            offset,
            read_at: read.read_at,
            stale: read.stale,
            error: read.error.map(|e| e.code),
            milestones: matching
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(PlanMilestoneRowOut::from)
                .collect(),
        })
    }
}

impl<R: tauri::Runtime> rig::tool::PortableTool for ListPlanMilestonesTool<R>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    const NAME: &'static str = NAME;

    type Args = ListPlanMilestonesArgs;
    type Output = ListPlanMilestonesOutput;
    type Error = PlanRefusal;

    fn description(&self) -> String {
        DESCRIPTION.to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        parameters()
    }

    fn map_error(&self, error: Self::Error) -> rig::tool::ToolExecutionError {
        error.to_execution_error()
    }

    fn call(
        &self,
        arguments: Self::Args,
    ) -> impl Future<Output = Result<Self::Output, Self::Error>> + Send {
        let app = self.0.app.clone();
        let origin = self.0.origin.clone();
        let buffer = self.0.buffer;
        async move {
            let outcome = Self::run(app.clone(), origin, arguments).await;
            log_outcome(&app, buffer, NAME, &outcome, |o: &ListPlanMilestonesOutput| {
                o.milestones.len()
            });
            outcome
        }
    }
}
