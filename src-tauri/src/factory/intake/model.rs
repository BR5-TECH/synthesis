//! The shapes of the intake (`FIN-factory-intake.md` "Contract surface").

use serde::{Deserialize, Serialize};

use crate::comments::Participant;

// FIN contract surface: the typed errors that are the intake's own.
pub const ERR_UNKNOWN_REQUEST: &str = "unknown_request";
pub const ERR_INVALID_REQUEST: &str = "invalid_request";
pub const ERR_NO_PLAN: &str = "no_plan";
pub const ERR_REQUEST_CLOSED: &str = "request_closed";
pub const ERR_NO_OPEN_QUESTIONS: &str = "no_open_questions";
pub const ERR_QUESTIONS_OPEN: &str = "questions_open";
pub const ERR_ANSWERS_INCOMPLETE: &str = "answers_incomplete";
/// FIN-FR-DIMN: the cause of a request whose turn was lost two times.
pub const FAIL_TURN_LOST: &str = "turn_lost";

/// FIN-FR-NHBH: where a request comes from. A new source adds one kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum RequestSource {
    ExternalAgent { connection_id: String, name: String },
}

impl RequestSource {
    pub fn name(&self) -> &str {
        match self {
            Self::ExternalAgent { name, .. } => name,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::ExternalAgent { .. } => "external_agent",
        }
    }

    /// FIN-FR-MZXT: the author of what the source writes.
    pub fn participant(&self) -> Participant {
        match self {
            Self::ExternalAgent { connection_id, name } => {
                crate::external_agents::participant(connection_id, name)
            }
        }
    }
}

/// FIN-FR-LYWI: a comment of the source that needs an answer of the agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    pub comment_id: String,
    pub at: String,
    /// Its turn started and did not end.
    #[serde(default)]
    pub started: bool,
    /// The turn that answers it: the one that it started, or a running one that
    /// took it as a message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
    /// FIN-FR-DIMN: how many turns of it a restart lost.
    #[serde(default)]
    pub losses: u32,
}

/// FIN-FR-AKQF.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredRequest {
    pub id: String,
    pub source: RequestSource,
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub links: Vec<String>,
    pub created_at: String,
    pub discussion_id: String,
    /// FIN-FR-QNVK: the inputs with no answer yet, the oldest first.
    #[serde(default)]
    pub inputs: Vec<Input>,
    /// FIN-FR-BFRX: why the last turn of an input gave no answer.
    #[serde(default)]
    pub failure: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntakeFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub requests: Vec<StoredRequest>,
}

impl IntakeFile {
    pub fn get(&self, id: &str) -> Option<&StoredRequest> {
        self.requests.iter().find(|r| r.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut StoredRequest> {
        self.requests.iter_mut().find(|r| r.id == id)
    }
}

/// FIN-FR-VEAF.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestState {
    InWork,
    Failed,
    NeedsAnswers,
    WaitsForGo,
    Planned,
    Done,
    Declined,
    Answered,
}

impl RequestState {
    /// FIN-FR-BOER.
    pub fn is_open(self) -> bool {
        !matches!(self, Self::Done | Self::Declined | Self::Answered)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::InWork => "in_work",
            Self::Failed => "failed",
            Self::NeedsAnswers => "needs_answers",
            Self::WaitsForGo => "waits_for_go",
            Self::Planned => "planned",
            Self::Done => "done",
            Self::Declined => "declined",
            Self::Answered => "answered",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct QuestionOption {
    pub position: usize,
    pub label: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OpenQuestion {
    pub position: usize,
    pub question: String,
    pub options: Vec<QuestionOption>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposedKind {
    Feature,
    Defect,
    Issue,
    /// A new task, or an edit of one.
    Task,
    Milestone,
}

/// FIN-FR-JKBY.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProposedRow {
    pub key: String,
    pub kind: ProposedKind,
    pub title: String,
    pub text: String,
    pub state: crate::map_plan::RowState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkKind {
    Feature,
    Task,
    Defect,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WorkPullRequest {
    pub url: String,
    pub state: crate::graduation::PullRequestState,
}

/// The status of a task that is not in the plan.
pub const NOT_IN_PLAN: &str = "not_in_plan";

/// FIN-FR-NPHH, FIN-FR-UFOZ.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Work {
    pub kind: WorkKind,
    pub id: String,
    pub title: String,
    pub status: &'static str,
    pub pull_request: Option<WorkPullRequest>,
    /// FIN-FR-UFOZ: the author did not give the Go for it.
    #[serde(skip)]
    pub needs_go: bool,
    #[serde(skip)]
    pub finished: bool,
}

/// FIN-FR-GFYT.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    pub author: String,
    /// `person` or `agent`.
    pub author_kind: &'static str,
    pub created_at: String,
    pub text: String,
}

/// FIN contract surface `RequestView`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestView {
    pub id: String,
    pub title: String,
    pub text: String,
    pub links: Vec<String>,
    pub source: RequestSource,
    pub created_at: String,
    pub discussion_id: String,
    pub state: RequestState,
    pub failure: Option<String>,
    /// ADQ-FR-EXXW: the context of the set that waits.
    pub questions_context: Option<String>,
    pub questions: Vec<OpenQuestion>,
    pub proposed: Vec<ProposedRow>,
    pub work: Vec<Work>,
    pub messages: Vec<MessageView>,
}

/// FIN-FR-IVAI.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedRequest {
    pub id: String,
    pub title: String,
    /// The name of the source.
    pub from: String,
    pub created_at: String,
    pub state: RequestState,
}

/// What a source gives for one question (FIN-FR-DWBO).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub question: usize,
    pub option: Option<usize>,
    pub own_words: Option<String>,
    pub note: Option<String>,
}

/// FIN-FR-RPLJ: a reply is one of the two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Answers(Vec<Answer>),
    Message(String),
}

/// DIB-FR-HYGC: a request whose question set waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingRequest {
    pub id: String,
    pub title: String,
    pub from: String,
    pub discussion_id: String,
    pub questions: usize,
    pub asked_at: String,
}
