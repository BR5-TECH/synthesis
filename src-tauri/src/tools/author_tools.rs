//! The served author tools of a launch (`EAC-execute-agent-cli.md`
//! EAC-FR-KQQR): the tool form of `escalate_to_user`
//! (`ESU-escalate-to-user-tool.md` ESU-FR-PPLP) and `read_decisions`
//! (`RDC-read-decisions-tool.md`).
//!
//! The executor knows no run (EAC-FR-RLIW). It gets an [`AuthorDesk`] from
//! its caller, and these tools reach the run only through that desk. The tools
//! hold the fixed text, the validation, and the shape of each answer. The desk
//! holds the record, the wait for the author, and the log records that name
//! the run.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent_mcp::{ServedTools, ToolAnswer, ToolCall, TURN_ENDED};
use crate::graduation::GraduationEscalationQuestion;
use crate::tools::escalate_to_user::{
    self, EscalateToUserArgs, ProposedResponseArgs, QuestionArgs,
};
use crate::tools::milestone_tool::MilestoneTools;

/// ESU-FR-PPLP: the name of the tool form.
pub const ESCALATE_TOOL: &str = "escalate_to_user";
/// RDC-FR-CQJV: the name of the read decisions tool.
pub const READ_DECISIONS_TOOL: &str = "read_decisions";

/// ESU contract surface: the description of the tool form.
pub const ESCALATE_DESCRIPTION: &str = "Ask the author what only they can decide, while your turn runs. Give the reason and every question you are stuck on, 1 to 8, each with up to 3 proposed responses. The call waits for the author for a limited time. When it answers with answered true, continue your work with the answers. When it answers with answered false, stop your work and end your turn at once: the application keeps your questions, and your session continues with the answers when the author gives them. Ask once: a second call while a question waits is refused.";

/// ESU-FR-HWKC: the `next` text of an `answered: false` answer.
pub const NEXT_TEXT: &str = "The author has not answered yet. Stop your work now and end your turn: answer with the outcome escalation_required, with the same reason and questions. Your questions stay with the author, and your session continues with the answers.";

/// RDC contract surface: the description of `read_decisions`.
pub const READ_DECISIONS_DESCRIPTION: &str = "Read what the author decided for this run: every answer the author gave to a question of this run, and every message the author sent to it, in order. It holds answers that came after your turn started. Read it before you ask the author a question that an earlier answer can settle.";

/// RDC-FR-RMOT: the refusal of a call whose run cannot be read.
pub const DECISIONS_UNREADABLE: &str = "The decisions cannot be read now.";

/// RDC-FR-TLCO: the refusal of a call with an argument, naming the field.
fn decisions_take_no_argument(arguments: &Value) -> String {
    let field = arguments
        .as_object()
        .and_then(|object| object.keys().next().cloned())
        .unwrap_or_else(|| "arguments".to_string());
    format!(
        "read_decisions takes no argument, and the call gave `{field}`. Call it with an empty object."
    )
}

/// ESU-FR-CNON: one answer to a question of a tool-form escalation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GivenAnswer {
    pub position: u32,
    pub question: String,
    pub answer: String,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// `author` or `application` (ESU-FR-ITET).
    pub by: &'static str,
}

/// How the wait of a tool-form escalation ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EscalationEnd {
    /// ESU-FR-CNON: the author answered every question.
    Answered(Vec<GivenAnswer>),
    /// ESU-FR-HWKC / ESU-FR-MAWY: the question wait ended, or was 0.
    WaitEnded,
    /// AME-FR-GMVJ: the turn ended while the call waited.
    TurnEnded,
}

/// The wait of one tool-form escalation.
pub type EscalationWait = Pin<Box<dyn Future<Output = EscalationEnd> + Send + 'static>>;

/// RDC contract surface: one decision of the ledger.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DecisionView {
    pub question: String,
    pub answer: String,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub turn: String,
    pub pass: u32,
}

/// RDC contract surface: one delivered steering entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SteeringView {
    pub text: String,
    pub turn: String,
    pub pass: u32,
}

/// RDC contract surface: the answer of `read_decisions`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DecisionsView {
    pub decisions: Vec<DecisionView>,
    pub author_steering: Vec<SteeringView>,
}

/// EAC-FR-MSFR: the time the escalation calls of one launch waited.
#[derive(Default)]
pub struct WaitClock {
    held: Mutex<(Duration, Option<Instant>)>,
}

impl WaitClock {
    fn held(&self) -> std::sync::MutexGuard<'_, (Duration, Option<Instant>)> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A wait starts.
    pub fn begin(&self) {
        let mut held = self.held();
        if held.1.is_none() {
            held.1 = Some(Instant::now());
        }
    }

    /// The wait that started ends.
    pub fn end(&self) {
        let mut held = self.held();
        if let Some(started) = held.1.take() {
            held.0 += started.elapsed();
        }
    }

    /// The time of every wait, the current one included.
    pub fn waited(&self) -> Duration {
        let held = self.held();
        held.0 + held.1.map(|started| started.elapsed()).unwrap_or_default()
    }

    /// Whether a call waits now.
    pub fn is_waiting(&self) -> bool {
        self.held().1.is_some()
    }
}

/// EAC-FR-KQQR: the author channel of one turn, bound to one run by the
/// caller (GXD-FR-NCCQ).
pub trait AuthorDesk: Send + Sync {
    /// PSS-FR-JFCB: how long an escalation call waits for the author.
    fn question_wait(&self) -> Duration;

    /// ESU-FR-JNMP / ESU-FR-MAWY: record a valid tool-form escalation and
    /// give the wait for its answer. `Err` holds the refusal text, and the
    /// desk records nothing for it.
    fn escalate(
        &self,
        reason: String,
        questions: Vec<GraduationEscalationQuestion>,
    ) -> Result<EscalationWait, String>;

    /// RDC-FR-EMIU: the run's ledger and delivered steering now. `None`
    /// where the run cannot be read (RDC-FR-RMOT).
    fn read_decisions(&self) -> Option<DecisionsView>;

    /// RDC-FR-PJGB / ESU-FR-JNMP: a call was refused before it reached the
    /// desk. The desk logs it with the run id.
    fn refused(&self, tool: &str);

    /// EAC-FR-MSFR: the clock of the waits of this turn.
    fn clock(&self) -> &WaitClock;
}

/// The arguments of the tool form, read strictly: the served schema sets
/// `additionalProperties: false` at each level (ESU contract surface).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictArgs {
    reason: String,
    questions: Vec<StrictQuestion>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictQuestion {
    question: String,
    #[serde(default)]
    options: Option<Vec<StrictOption>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictOption {
    answer: String,
    summary: String,
    description: String,
}

impl From<StrictArgs> for EscalateToUserArgs {
    fn from(args: StrictArgs) -> Self {
        EscalateToUserArgs {
            reason: args.reason,
            questions: args
                .questions
                .into_iter()
                .map(|q| QuestionArgs {
                    question: q.question,
                    options: q.options.map(|options| {
                        options
                            .into_iter()
                            .map(|o| ProposedResponseArgs {
                                answer: o.answer,
                                summary: o.summary,
                                description: o.description,
                            })
                            .collect()
                    }),
                })
                .collect(),
        }
    }
}

/// ESU-FR-JNMP: the reason and the positioned questions of a call, or the
/// refusal text that names the field at fault.
pub fn read_escalation(
    arguments: Value,
) -> Result<(String, Vec<GraduationEscalationQuestion>), String> {
    let strict: StrictArgs = serde_json::from_value(arguments).map_err(|error| {
        format!(
            "The escalate_to_user arguments could not be read: {error}. Give `reason` and `questions`, where each question has `question` and optional `options` of `answer`, `summary`, and `description`, and no other field."
        )
    })?;
    escalate_to_user::normalize(&strict.into()).map_err(|refusal| refusal.to_string())
}

/// ESU contract surface: the input schema of the tool form.
fn escalate_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["reason", "questions"],
        "properties": {
            "reason": { "type": "string", "maxLength": escalate_to_user::REASON_LIMIT },
            "questions": {
                "type": "array",
                "minItems": escalate_to_user::MIN_QUESTIONS,
                "maxItems": escalate_to_user::MAX_QUESTIONS,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["question"],
                    "properties": {
                        "question": {
                            "type": "string",
                            "maxLength": escalate_to_user::QUESTION_LIMIT
                        },
                        "options": {
                            "type": "array",
                            "maxItems": escalate_to_user::MAX_OPTIONS,
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["answer", "summary", "description"],
                                "properties": {
                                    "answer": {
                                        "type": "string",
                                        "maxLength": escalate_to_user::OPTION_ANSWER_LIMIT
                                    },
                                    "summary": {
                                        "type": "string",
                                        "maxLength": escalate_to_user::OPTION_SUMMARY_LIMIT
                                    },
                                    "description": {
                                        "type": "string",
                                        "maxLength": escalate_to_user::OPTION_DESCRIPTION_LIMIT
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    })
}

/// ESU contract surface: the answer of an escalation call.
pub fn escalation_answer(end: EscalationEnd) -> ToolAnswer {
    match end {
        EscalationEnd::Answered(answers) => {
            ToolAnswer::Data(json!({ "answered": true, "answers": answers }))
        }
        EscalationEnd::WaitEnded => {
            ToolAnswer::Data(json!({ "answered": false, "next": NEXT_TEXT }))
        }
        EscalationEnd::TurnEnded => ToolAnswer::Refused(TURN_ENDED.to_string()),
    }
}

/// EAC-FR-MSFR: ends the wait of the clock when dropped.
struct EndOnDrop(Arc<dyn AuthorDesk>);

impl Drop for EndOnDrop {
    fn drop(&mut self) {
        self.0.clock().end();
    }
}

/// EAC-FR-HRTK / EAC-FR-KQQR: the served tools of one launch: the milestone
/// tools, and the author tools where the launch has a desk.
pub struct LaunchTools {
    pub milestones: Arc<MilestoneTools>,
    pub desk: Option<Arc<dyn AuthorDesk>>,
}

impl LaunchTools {
    fn escalate(&self, desk: &Arc<dyn AuthorDesk>, arguments: Value) -> ToolCall {
        let (reason, questions) = match read_escalation(arguments) {
            Ok(read) => read,
            Err(refusal) => {
                desk.refused(ESCALATE_TOOL);
                return ToolAnswer::Refused(refusal).into();
            }
        };
        let wait = match desk.escalate(reason, questions) {
            Ok(wait) => wait,
            Err(refusal) => return ToolAnswer::Refused(refusal).into(),
        };
        desk.clock().begin();
        // EAC-FR-MSFR: the wait ends also where the endpoint drops the call,
        // polled or not, so the clock of the turn does not stay stopped.
        let end = EndOnDrop(desk.clone());
        ToolCall::Waiting(Box::pin(async move {
            let _end = end;
            escalation_answer(wait.await)
        }))
    }

    fn read_decisions(&self, desk: &Arc<dyn AuthorDesk>, arguments: Value) -> ToolAnswer {
        let empty =
            arguments.as_object().is_some_and(|object| object.is_empty()) || arguments.is_null();
        if !empty {
            desk.refused(READ_DECISIONS_TOOL);
            return ToolAnswer::Refused(decisions_take_no_argument(&arguments));
        }
        match desk.read_decisions() {
            Some(view) => ToolAnswer::Data(serde_json::to_value(view).unwrap_or(Value::Null)),
            None => ToolAnswer::Refused(DECISIONS_UNREADABLE.to_string()),
        }
    }
}

impl ServedTools for LaunchTools {
    fn definitions(&self) -> Vec<Value> {
        let mut definitions = self.milestones.definitions();
        if self.desk.is_some() {
            definitions.push(json!({
                "name": ESCALATE_TOOL,
                "description": ESCALATE_DESCRIPTION,
                "inputSchema": escalate_schema(),
            }));
            definitions.push(json!({
                "name": READ_DECISIONS_TOOL,
                "description": READ_DECISIONS_DESCRIPTION,
                "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} },
            }));
        }
        definitions
    }

    fn call(&self, name: &str, arguments: Value) -> Option<ToolCall> {
        match (name, self.desk.as_ref()) {
            (ESCALATE_TOOL, Some(desk)) => Some(self.escalate(desk, arguments)),
            (READ_DECISIONS_TOOL, Some(desk)) => Some(self.read_decisions(desk, arguments).into()),
            _ => self.milestones.call(name, arguments),
        }
    }
}

#[cfg(test)]
mod tests;
