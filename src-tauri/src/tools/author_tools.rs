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

use crate::agent_mcp::{ServedTools, ToolAnswer, ToolCall, WaitingAnswer, TURN_ENDED};
use crate::graduation::GraduationEscalationQuestion;
use crate::log_fields;
use crate::logging::{self, Domain, Unpublished, BUFFER};
use crate::tools::escalate_to_user::{
    self, EscalateToUserArgs, ProposedResponseArgs, QuestionArgs,
};
use crate::tools::follow_up_text::{self, checked_text, FollowUpParts};
use crate::tools::milestone_tool::MilestoneTools;
use crate::tools::pull_request_tools::PullRequestTools;

mod branch_update;
pub use branch_update::{BRANCH_UPDATE_DESCRIPTION, BRANCH_UPDATE_NEXT, BRANCH_UPDATE_TOOL};

/// ESU-FR-PPLP: the name of the tool form.
pub const ESCALATE_TOOL: &str = "escalate_to_user";
/// RDC-FR-CQJV: the name of the read decisions tool.
pub const READ_DECISIONS_TOOL: &str = "read_decisions";
/// RAM-FR-AYMX: the name of the read author messages tool.
pub const READ_MESSAGES_TOOL: &str = "read_author_messages";
/// RAM contract surface: the description of `read_author_messages`.
pub const READ_MESSAGES_DESCRIPTION: &str = "Read the messages that the author sent to you while your turn runs. Every answer of a synthesis tool says in author_messages_waiting how many messages wait. When it is more than 0, read them before you continue. A message from the author can change your task: follow it. A message from the maintainer is advice about how you work, from an agent that watches the run: use it, but it changes no scope and is no decision of the author. A message with the mode interrupt asks you to stop what you do now and change course.";
/// RAM-FR-QBZZ: the field of every object answer that counts the messages.
pub const MESSAGES_WAITING_FIELD: &str = "author_messages_waiting";

/// RAM contract surface: one message of the author.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AuthorMessage {
    pub id: String,
    pub text: String,
    /// `interrupt` or `after_step`.
    pub mode: &'static str,
    /// RST-FR-GQSE: `author` or `maintainer`.
    pub from: &'static str,
}

/// NAT-FR-NERY: the name of the notify author tool.
pub const NOTIFY_TOOL: &str = "notify_author";
/// PFU-FR-WDYB: the name of the propose follow-up tool.
pub const FOLLOW_UP_TOOL: &str = "propose_follow_up";

/// NAT contract surface: the description of `notify_author`.
pub const NOTIFY_DESCRIPTION: &str = "Tell the author something they must know that is not a question: for example a defect you found outside your task, a test you skipped and why, or a risk in code next to your change. Use the level warning for what the author must act on, and info for the rest. The call does not wait and changes nothing about the run. Do not use it to report progress: the milestone list does that. To ask the author something, use escalate_to_user.";

/// PFU contract surface: the description of `propose_follow_up`.
pub const FOLLOW_UP_DESCRIPTION: &str = "Propose work that is out of the scope of your task: a task that your change makes necessary, or a defect you found. Do not do that work now. Your call becomes the text of the new task, so write it for an author and for an agent who did not see your run. Name one result in `deliverable`, for example the file, the screen, or the behavior that changes. Where two solutions are possible, select one, and name the other one in `context`. Say in `reason` why it is not part of this task. The author accepts the proposal as a new task, or dismisses it. The call does not wait and changes nothing about the run.";

/// NAT-FR-WOXR: the refusal past the note limit of a turn.
pub const NOTE_LIMIT_TEXT: &str =
    "The turn has given 20 notes, which is the limit. Put what is left in your answer.";
/// PFU-FR-OBWT: the refusal past the follow-up limit of a turn.
pub const FOLLOW_UP_LIMIT_TEXT: &str =
    "The turn has proposed 10 follow-ups, which is the limit. Put what is left in your answer.";

/// NAT-FR-BXPS, PFU-FR-LYAB: the text limits, in characters.
pub const NOTE_TEXT_LIMIT: usize = 2000;
pub const FOLLOW_UP_TITLE_LIMIT: usize = 120;
pub const FOLLOW_UP_REASON_LIMIT: usize = 1000;
/// RNF-FR-TJVW: the limits of one turn.
pub const NOTES_PER_TURN: usize = 20;
pub const FOLLOW_UPS_PER_TURN: usize = 10;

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
    /// RST-FR-GQSE: `author` or `maintainer`.
    pub from: &'static str,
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

    /// EAC-FR-OPPF: the CLI of this turn holds no call longer than `longest`,
    /// so no wait from now on is longer. A shorter question wait stays.
    fn limit_question_wait(&self, longest: Duration);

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

    /// NAT-FR-BZUF: record one note. `Err` holds the refusal text.
    fn notify(&self, level: NoteLevel, text: String) -> Result<String, String>;

    /// PFU-FR-CIBH: record one follow-up. `Err` holds the refusal text.
    fn propose_follow_up(&self, follow_up: FollowUpArgs) -> Result<String, String>;

    /// RAM-FR-XCUS / RAM-FR-HVHK: the queued messages of the author, which
    /// are delivered by this read.
    fn read_messages(&self) -> Vec<AuthorMessage>;

    /// RAM-FR-QBZZ: how many messages of the author wait now.
    fn messages_waiting(&self) -> usize;

    /// RBT-FR-KNWA: this turn offers `request_branch_update`.
    fn offers_branch_update(&self) -> bool {
        false
    }

    /// RBT-FR-OUDG: record one branch update request. `Ok` holds the source
    /// branch, `Err` the refusal text.
    fn request_branch_update(&self) -> Result<String, String> {
        Err(String::new())
    }

    /// RST-FR-PPUU: the executor attached the author tools to the launch, so
    /// the agent can read the author's messages from now on.
    fn tools_attached(&self) {}

    /// RDC-FR-PJGB / ESU-FR-JNMP: a call was refused before it reached the
    /// desk. The desk logs it with the run id.
    fn refused(&self, tool: &str);

    /// EAC-FR-MSFR: the clock of the waits of this turn.
    fn clock(&self) -> &WaitClock;
}

/// NAT-FR-BXPS: the level of a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteLevel {
    Info,
    Warning,
}

/// NAT contract surface: the arguments of `notify_author`, with the level
/// read as text so a refusal names the field (NAT-FR-CZYN).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NotifyArgs {
    level: String,
    text: String,
}

/// The arguments of `propose_follow_up` as they arrive, with the kind read
/// as text so a refusal names the field (PFU-FR-CEAH).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFollowUpArgs {
    kind: String,
    title: String,
    reason: String,
    deliverable: String,
    context: String,
    requirements: Vec<String>,
    acceptance_checks: Vec<String>,
    #[serde(default)]
    out_of_scope: Vec<String>,
    #[serde(default)]
    references: Vec<String>,
}

/// PFU-FR-LYAB: the kind of a follow-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowUpKindArg {
    Task,
    Defect,
}

/// PFU contract surface: the arguments of `propose_follow_up`, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FollowUpArgs {
    pub kind: FollowUpKindArg,
    pub title: String,
    /// PFU-FR-TZKA: the task text.
    pub description: String,
    pub reason: String,
}

/// NAT-FR-BXPS / NAT-FR-CZYN: the level and the text of a call, or the refusal.
pub fn read_note(arguments: Value) -> Result<(NoteLevel, String), String> {
    let args: NotifyArgs = serde_json::from_value(arguments).map_err(|error| {
        format!("The notify_author arguments could not be read: {error}. Give `level` (info or warning) and `text`, and no other field.")
    })?;
    let level = match args.level.as_str() {
        "info" => NoteLevel::Info,
        "warning" => NoteLevel::Warning,
        _ => return Err("The field `level` must be `info` or `warning`.".to_string()),
    };
    Ok((level, checked_text("text", &args.text, NOTE_TEXT_LIMIT, true)?))
}

/// PFU-FR-LYAB / PFU-FR-CEAH: the checked follow-up of a call, or the refusal.
pub fn read_follow_up(arguments: Value) -> Result<FollowUpArgs, String> {
    let args: RawFollowUpArgs = serde_json::from_value(arguments).map_err(|error| {
        format!("The propose_follow_up arguments could not be read: {error}. Give `kind` (task or defect), `title`, `deliverable`, `context`, `requirements`, `acceptance_checks`, and `reason`, optional `out_of_scope` and `references`, and no other field.")
    })?;
    let kind = match args.kind.as_str() {
        "task" => FollowUpKindArg::Task,
        "defect" => FollowUpKindArg::Defect,
        _ => return Err("The field `kind` must be `task` or `defect`.".to_string()),
    };
    let parts = FollowUpParts {
        deliverable: args.deliverable,
        context: args.context,
        requirements: args.requirements,
        acceptance_checks: args.acceptance_checks,
        out_of_scope: args.out_of_scope,
        references: args.references,
    };
    Ok(FollowUpArgs {
        kind,
        title: checked_text("title", &args.title, FOLLOW_UP_TITLE_LIMIT, false)?,
        description: parts.task_text()?,
        reason: checked_text("reason", &args.reason, FOLLOW_UP_REASON_LIMIT, true)?,
    })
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
    #[serde(default)]
    recommended: Option<bool>,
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
                                recommended: o.recommended,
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
            "The escalate_to_user arguments could not be read: {error}. Give `reason` and `questions`, where each question has `question` and optional `options` of `answer`, `summary`, `description`, and optional `recommended`, and no other field."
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
                                    },
                                    "recommended": {
                                        "type": "boolean",
                                        "description": "True on the one response that you would choose. Leave it out where you have no preference."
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

/// RAM-FR-XDDL, RAM-FR-XCUS, RAM-FR-QNOJ: the queued messages, delivered by
/// this call, at once.
fn read_messages(desk: &Arc<dyn AuthorDesk>, arguments: Value) -> ToolAnswer {
    let empty =
        arguments.as_object().is_some_and(|object| object.is_empty()) || arguments.is_null();
    if !empty {
        desk.refused(READ_MESSAGES_TOOL);
        let field = arguments
            .as_object()
            .and_then(|object| object.keys().next().cloned())
            .unwrap_or_else(|| "arguments".to_string());
        return ToolAnswer::Refused(format!(
            "read_author_messages takes no argument, and the call gave `{field}`. Call it with an empty object."
        ));
    }
    ToolAnswer::Data(json!({ "messages": desk.read_messages() }))
}

/// NAT-FR-BZUF, PFU-FR-CIBH: the answer `{ id }` of a recorded entry, at
/// once. A refusal of the arguments is logged by the desk; a refusal of the
/// desk reaches the agent as it is.
fn recorded(
    desk: &Arc<dyn AuthorDesk>,
    tool: &str,
    read: Result<Result<String, String>, String>,
) -> ToolCall {
    match read {
        Err(refusal) => {
            desk.refused(tool);
            ToolAnswer::Refused(refusal).into()
        }
        Ok(Err(refusal)) => ToolAnswer::Refused(refusal).into(),
        Ok(Ok(id)) => ToolAnswer::Data(json!({ "id": id })).into(),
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
/// tools, the author tools where the launch has a desk, and the pull request
/// tools where it has a desk for those (EAC-FR-RUZC).
pub struct LaunchTools {
    pub milestones: Arc<MilestoneTools>,
    pub desk: Option<Arc<dyn AuthorDesk>>,
    pub pull_requests: Option<PullRequestTools>,
    /// EAC-FR-OPPF: the longest call that the CLI of the launch holds open,
    /// where it has a limit of its own.
    pub longest_call: Option<Duration>,
}

/// EAC-FR-PAFB: how much earlier than the CLI cancels a call the answer comes.
const SLOW_CALL_MARGIN: Duration = Duration::from_secs(5);

/// EAC-FR-PAFB: the answer of a call whose work goes on.
const WORK_GOES_ON: &str = "This work takes longer than your tool can wait. The application \
continues it and completes it. Do not repeat the call at once. Read the state first: for a pull \
request, with get_pull_request.";

/// EAC-FR-PAFB: `wait`, or the refusal that says that the work goes on.
fn within(wait: WaitingAnswer, longest: Option<Duration>) -> WaitingAnswer {
    let Some(longest) = longest else { return wait };
    let limit = longest.saturating_sub(SLOW_CALL_MARGIN);
    Box::pin(async move {
        tokio::time::timeout(limit, wait).await.unwrap_or_else(|_| {
            logging::log_warn(
                &Unpublished,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "served tool call answered before its work ended",
                log_fields! { "limit_s" => limit.as_secs() },
            );
            ToolAnswer::Refused(WORK_GOES_ON.to_string())
        })
    })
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
                "name": NOTIFY_TOOL,
                "description": NOTIFY_DESCRIPTION,
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["level", "text"],
                    "properties": {
                        "level": { "type": "string", "enum": ["info", "warning"] },
                        "text": { "type": "string", "maxLength": NOTE_TEXT_LIMIT }
                    }
                },
            }));
            definitions.push(json!({
                "name": FOLLOW_UP_TOOL,
                "description": FOLLOW_UP_DESCRIPTION,
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["kind", "title", "deliverable", "context", "requirements", "acceptance_checks", "reason"],
                    "properties": follow_up_text::with_parts(json!({
                        "kind": { "type": "string", "enum": ["task", "defect"] },
                        "title": { "type": "string", "maxLength": FOLLOW_UP_TITLE_LIMIT },
                        "reason": { "type": "string", "maxLength": FOLLOW_UP_REASON_LIMIT }
                    }))
                },
            }));
            definitions.push(json!({
                "name": READ_MESSAGES_TOOL,
                "description": READ_MESSAGES_DESCRIPTION,
                "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} },
            }));
            definitions.push(json!({
                "name": READ_DECISIONS_TOOL,
                "description": READ_DECISIONS_DESCRIPTION,
                "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} },
            }));
        }
        if self.desk.as_ref().is_some_and(|desk| desk.offers_branch_update()) {
            definitions.push(branch_update::definition());
        }
        if let Some(pull_requests) = &self.pull_requests {
            definitions.extend(pull_requests.definitions());
        }
        definitions
    }

    fn call(&self, name: &str, arguments: Value) -> Option<ToolCall> {
        let call = match self.answer_call(name, arguments)? {
            ToolCall::Waiting(wait) => ToolCall::Waiting(within(wait, self.longest_call)),
            ready => ready,
        };
        // RAM-FR-QBZZ: every object answer says how many messages wait.
        let Some(desk) = self.desk.clone() else { return Some(call) };
        Some(match call {
            ToolCall::Ready(answer) => ToolCall::Ready(with_waiting(answer, desk.as_ref())),
            ToolCall::Waiting(wait) => {
                ToolCall::Waiting(Box::pin(async move { with_waiting(wait.await, desk.as_ref()) }))
            }
        })
    }
}

/// RAM-FR-QBZZ: the answer with the count of waiting messages, where its data
/// is a JSON object.
fn with_waiting(answer: ToolAnswer, desk: &dyn AuthorDesk) -> ToolAnswer {
    match answer {
        ToolAnswer::Data(Value::Object(mut object)) => {
            object.insert(MESSAGES_WAITING_FIELD.into(), Value::from(desk.messages_waiting()));
            ToolAnswer::Data(Value::Object(object))
        }
        other => other,
    }
}

impl LaunchTools {
    fn answer_call(&self, name: &str, arguments: Value) -> Option<ToolCall> {
        match (name, self.desk.as_ref()) {
            (ESCALATE_TOOL, Some(desk)) => Some(self.escalate(desk, arguments)),
            (READ_DECISIONS_TOOL, Some(desk)) => Some(self.read_decisions(desk, arguments).into()),
            (READ_MESSAGES_TOOL, Some(desk)) => Some(read_messages(desk, arguments).into()),
            (BRANCH_UPDATE_TOOL, Some(desk)) if desk.offers_branch_update() => {
                Some(branch_update::call(desk, arguments).into())
            }
            (NOTIFY_TOOL, Some(desk)) => Some(recorded(
                desk,
                NOTIFY_TOOL,
                read_note(arguments).map(|(level, text)| desk.notify(level, text)),
            )),
            (FOLLOW_UP_TOOL, Some(desk)) => Some(recorded(
                desk,
                FOLLOW_UP_TOOL,
                read_follow_up(arguments).map(|follow_up| desk.propose_follow_up(follow_up)),
            )),
            _ => {
                if let Some(pull_requests) = &self.pull_requests {
                    if pull_requests.serves(name) {
                        return pull_requests.call(name, arguments);
                    }
                }
                self.milestones.call(name, arguments)
            }
        }
    }
}

#[cfg(test)]
mod tests;
