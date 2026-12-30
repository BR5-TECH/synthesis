//! `DRT-drift-tools.md`: `check_drift`, `read_drift`, and `revise_drift`. A coding
//! agent does a check of the code in the background (`DRF-drift-checks.md`), so the agent
//! that talks reads no source code. No tool of the set decides a difference.

use std::time::Instant;

use rig::tool::ToolErrorKind;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Runtime};

use super::queue::portable;
use super::refusal::FactoryToolRefusal;
use super::*;
use crate::comments::{self, Participant};
use crate::factory::drift;
use crate::factory::drift::model::{
    Answer, AnswerKey, Cause, DriftCheck, Recommended, SpecificationState,
};
use crate::factory::drift::revising::{self, Revision};
use crate::factory::maintainer::model::ActionCause;
use crate::factory::FactoryError;
use crate::implementation_agents::{resolver, AgentRole};
use crate::logging::{LogSink, BUFFER};

/// DRT-FR-OTWM: the names of the set.
pub const CHECK_DRIFT: &str = "check_drift";
pub const READ_DRIFT: &str = "read_drift";
pub const REVISE_DRIFT: &str = "revise_drift";

/// DRT contract surface: the fixed descriptions.
pub const CHECK_DRIFT_DESCRIPTION: &str = "Start a drift check of the code: a coding agent compares the HLD and the specifications with the code and the tests, and finds where they do not agree. Use it when the author asks if something is really built, if the code still does what the documents say, or for a check of everything. Write the request in plain words: what to compare, what to leave out, and what the author suspects. A check gives at most 100 differences, starts with what can do the most harm, and remembers what it did not check: give its id in `continues` to go on. It runs in the background and changes nothing. You get a message when it ends. The HLD and the features against the specifications are your own work: compare them yourself and use `report_drift`.";
pub const READ_DRIFT_DESCRIPTION: &str = "Read the drift checks of the project: with no argument, what was checked, what is left, and what changed since then. With a check id, its differences. With a difference id, its sides, its two answers, and what follows from each. Use it before you answer a question of the author about a difference.";
pub const REVISE_DRIFT_DESCRIPTION: &str = "Change the text of one open difference after the author asked for it: its statement, one of its two answers with the HLD edits or the work that follow from it, or your recommendation. It decides nothing: the author sees the new text on the page and decides there.";

/// CMS-FR-DRQX: the longest request on the card, in characters.
pub(super) const MAX_CARD_REQUEST: usize = 200;
/// DRT-FR-DOZK, DRT-FR-OSWS: the most specifications that `changed` names, and the most
/// known differences.
const MAX_LISTED: usize = 200;

/// A refusal that another call with corrected arguments can repair.
pub(super) fn invalid(code: &'static str, message: &str) -> FactoryToolRefusal {
    FactoryToolRefusal {
        code,
        message: message.to_string(),
        kind: ToolErrorKind::InvalidArgs,
        retryable: true,
    }
}

/// DRT refusals: the errors of `DRF-drift-checks.md` in words for the agent.
pub(super) fn refusal_of(error: &FactoryError) -> FactoryToolRefusal {
    let last = |code, message: String| FactoryToolRefusal {
        code,
        message,
        kind: ToolErrorKind::Other,
        retryable: false,
    };
    match error.code.as_str() {
        crate::factory::error::ERR_NO_PROJECT_OPEN => FactoryToolRefusal::no_project(),
        drift::ERR_REQUEST_INVALID => invalid(
            "bad_request",
            "Give a `request` of 1 to 4000 characters, or the id of an earlier check in `continues`.",
        ),
        drift::start::ERR_OWN_WORK => invalid("bad_request", &error.message),
        drift::ERR_UNKNOWN_CHECK => {
            invalid("unknown_check", "No drift check has this id. Read the ids with `read_drift`.")
        }
        drift::ERR_UNKNOWN_DIFFERENCE => invalid(
            "unknown_difference",
            "No difference has this id. Read the check with `read_drift` for the ids.",
        ),
        drift::ERR_NOTHING_LEFT => last(
            "nothing_left",
            "That check still works, or it has no part that is left. Tell the author, or start a new check with a `request`.".to_string(),
        ),
        drift::ERR_AGENT_UNAVAILABLE => last(
            "no_agent",
            format!(
                "No coding agent can do the check: `{}`. Tell the author to look at Settings → Runs → Implementation, at the agent of the stage Drift check.",
                error.key.as_deref().unwrap_or("not_available"),
            ),
        ),
        revising::ERR_BAD_REVISION => invalid("bad_request", &error.message),
        revising::ERR_BAD_EDIT => invalid(
            "bad_edit",
            &format!("{} Read the HLD file again, and copy `old` from it byte for byte.", error.message),
        ),
        revising::ERR_ALREADY_DECIDED => last(
            "already_decided",
            "The author decided this difference already, so its text stays. The author can take the answer back on the page.".to_string(),
        ),
        _ => FactoryToolRefusal::failed(error),
    }
}

/// DRT-FR-JIYT, DRT-FR-VPGK: **not allowed**, in a turn that the author did not start.
pub(super) fn only_the_author(what: &str) -> FactoryToolRefusal {
    FactoryToolRefusal {
        code: "not_allowed",
        message: format!(
            "Only a message of the author can ask for {what}, and none started this turn. Tell the author what you recommend."
        ),
        kind: ToolErrorKind::PermissionDenied,
        retryable: false,
    }
}

// ---- check_drift -----------------------------------------------------------------

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CheckDriftArgs {
    #[serde(default)]
    pub request: Option<String>,
    #[serde(default)]
    pub continues: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckDriftOutput {
    pub started: bool,
    pub check_id: String,
    /// DRT-FR-QCTB: how many runs start before it.
    pub waits_behind: usize,
    pub agent: String,
    /// `None` for the default of the agent.
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// `check_drift` (DRT-FR-BDKA to DRT-FR-FHKP).
pub struct CheckDriftTool<R: Runtime> {
    app: AppHandle<R>,
    discussion_id: String,
    author: Participant,
    cause: Option<ActionCause>,
}

impl<R: Runtime> CheckDriftTool<R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    /// TLC-FR-15: bound to the conversation, the agent, and the cause of one turn.
    pub fn new(
        app: AppHandle<R>,
        discussion_id: &str,
        author: Participant,
        cause: Option<ActionCause>,
    ) -> Self {
        Self { app, discussion_id: discussion_id.to_string(), author, cause }
    }

    pub fn run(&self, args: CheckDriftArgs) -> Result<CheckDriftOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.check(args);
        log_outcome(&self.app, &BUFFER, CHECK_DRIFT, started, &outcome);
        outcome
    }

    fn check(&self, args: CheckDriftArgs) -> Result<CheckDriftOutput, FactoryToolRefusal> {
        let app = &self.app;
        if self.cause != Some(ActionCause::Author) {
            return Err(only_the_author("a drift check"));
        }
        let CheckDriftArgs { request, continues } = args;
        let check = drift::start::start_impl(app, &BUFFER, request, continues, Cause::Agent)
            .map_err(|e| refusal_of(&e))?;
        // DRT-FR-FHKP: the next comment of this turn carries the card.
        comments::add_turn_card(
            &self.discussion_id,
            &self.author,
            comments::Attachment::DriftCheck {
                check_id: check.id.clone(),
                request: comments::one_line(&check.request, MAX_CARD_REQUEST),
            },
        );
        let worker = resolver::selection_of(app, AgentRole::DriftCheck);
        Ok(CheckDriftOutput {
            started: true,
            waits_behind: crate::graduation::runs_before_drift(
                app,
                check.run_id.as_deref().unwrap_or_default(),
            ),
            check_id: check.id,
            agent: worker.agent,
            model: worker.model,
            effort: worker.effort,
        })
    }
}

portable!(
    CheckDriftTool,
    CHECK_DRIFT,
    CHECK_DRIFT_DESCRIPTION,
    CheckDriftArgs,
    CheckDriftOutput,
    json!({
        "type": "object",
        "properties": {
            "request": { "type": "string", "maxLength": drift::model::MAX_REQUEST, "description": "What to compare, in plain words. Name a suspicion only where the author stated one. End with \"Leave out …\" for each thing that the author excluded: what this text does not exclude is checked. The coding agent sees only this text and the project, and not this conversation." },
            "continues": { "type": "string", "description": "The id of an earlier check whose parts are left. The new check goes on with them. Leave `request` out then, unless the author wants something else of them." },
        },
    })
);

// ---- read_drift ------------------------------------------------------------------

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReadDriftArgs {
    #[serde(default)]
    pub check_id: Option<String>,
    #[serde(default)]
    pub difference_id: Option<String>,
    #[serde(default)]
    pub changed: Option<bool>,
}

/// `read_drift` (DRT-FR-DOZK, DRT-FR-GQMH).
pub struct ReadDriftTool<R: Runtime> {
    app: AppHandle<R>,
}

/// DRT-FR-GQMH: the check without the edits of its answers.
fn without_edits(check: &DriftCheck) -> Value {
    let mut value = json!(check);
    for found in value["differences"].as_array_mut().into_iter().flatten() {
        if let Some(found) = found.as_object_mut() {
            found.remove("basis");
        }
        for key in ["design", "built"] {
            if let Some(answer) = found["answers"][key].as_object_mut() {
                answer.remove("edits");
            }
        }
    }
    value
}

impl<R: Runtime> ReadDriftTool<R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    pub fn new(app: AppHandle<R>) -> Self {
        Self { app }
    }

    pub fn run(&self, args: ReadDriftArgs) -> Result<Value, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.read(args).map_err(|e| refusal_of(&e));
        log_outcome(&self.app, &BUFFER, READ_DRIFT, started, &outcome);
        outcome
    }

    fn read(&self, args: ReadDriftArgs) -> Result<Value, FactoryError> {
        let given =
            |id: Option<String>| id.map(|id| id.trim().to_string()).filter(|id| !id.is_empty());
        let (check_id, difference_id) = (given(args.check_id), given(args.difference_id));
        if let Some(id) = difference_id {
            // The id of a difference starts with the one of its check.
            let check_id = check_id.or_else(|| Some(id.rsplit_once('-')?.0.to_string()));
            let check_id = check_id.unwrap_or_default();
            let check = drift::read::read_impl(&self.app, &BUFFER, &check_id)?;
            let found = check.differences.into_iter().find(|d| d.id == id);
            return found.map(|d| json!(d)).ok_or_else(drift::unknown_difference);
        }
        if let Some(id) = check_id {
            return drift::read::read_impl(&self.app, &BUFFER, &id).map(|c| without_edits(&c));
        }
        let listed = drift::read::list_impl(&self.app, &BUFFER)?;
        let in_state = |state| listed.specifications.iter().filter(move |row| row.state == state);
        let (never, changed) = (SpecificationState::Never, SpecificationState::Changed);
        let mut out = json!({
            "checks": listed.checks,
            "never": in_state(never).count(),
            "changed": in_state(changed).count(),
            "known": drift::report::known_now(&self.app)?.into_iter().take(MAX_LISTED).collect::<Vec<_>>(),
        });
        if args.changed == Some(true) {
            let paths = in_state(changed).chain(in_state(never)).map(|row| &row.path);
            out["paths"] = paths.take(MAX_LISTED).cloned().collect();
        }
        Ok(out)
    }
}

portable!(
    ReadDriftTool,
    READ_DRIFT,
    READ_DRIFT_DESCRIPTION,
    ReadDriftArgs,
    Value,
    json!({
        "type": "object",
        "properties": {
            "check_id": { "type": "string", "description": "The id of a check, for its parts and its differences." },
            "difference_id": { "type": "string", "description": "The id of a difference, for its full text with the edits of the HLD." },
            "changed": { "type": "boolean", "description": "With no id: also name the specifications that were never checked or changed since their last check." },
        },
    })
);

// ---- revise_drift ----------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct RevisedAnswer {
    pub key: AnswerKey,
    #[serde(flatten)]
    pub answer: Answer,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReviseDriftArgs {
    pub check_id: String,
    pub difference_id: String,
    #[serde(default)]
    pub statement: Option<String>,
    #[serde(default)]
    pub answer: Option<RevisedAnswer>,
    #[serde(default)]
    pub recommended: Option<Recommended>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReviseDriftOutput {
    pub revised: bool,
}

/// `revise_drift` (DRT-FR-VPGK, DRT-FR-NVXD).
pub struct ReviseDriftTool<R: Runtime> {
    app: AppHandle<R>,
    cause: Option<ActionCause>,
}

impl<R: Runtime> ReviseDriftTool<R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    /// TLC-FR-15: bound to the cause of one turn.
    pub fn new(app: AppHandle<R>, cause: Option<ActionCause>) -> Self {
        Self { app, cause }
    }

    pub fn run(&self, args: ReviseDriftArgs) -> Result<ReviseDriftOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.revise(args);
        log_outcome(&self.app, &BUFFER, REVISE_DRIFT, started, &outcome);
        outcome
    }

    fn revise(&self, args: ReviseDriftArgs) -> Result<ReviseDriftOutput, FactoryToolRefusal> {
        let (check_id, id) = (args.check_id.trim(), args.difference_id.trim());
        if self.cause != Some(ActionCause::Author)
            && !revising::is_asked_for(&self.app, check_id, id)
        {
            return Err(only_the_author("another text of a difference"));
        }
        let revision = Revision {
            statement: args.statement,
            answer: args.answer.map(|given| (given.key, given.answer)),
            recommended: args.recommended,
        };
        revising::revise_impl(&self.app, &BUFFER, check_id, id, revision)
            .map_err(|e| refusal_of(&e))?;
        Ok(ReviseDriftOutput { revised: true })
    }
}

portable!(
    ReviseDriftTool,
    REVISE_DRIFT,
    REVISE_DRIFT_DESCRIPTION,
    ReviseDriftArgs,
    ReviseDriftOutput,
    json!({
        "type": "object",
        "properties": {
            "check_id": { "type": "string", "description": "The id of the check." },
            "difference_id": { "type": "string", "description": "The id of the open difference." },
            "statement": { "type": "string", "description": "What is true now, in one sentence." },
            "answer": {
                "type": "object",
                "description": "One of the two answers, whole. It replaces the old one, so read the difference first and keep what stays.",
                "properties": {
                    "key": { "type": "string", "enum": ["design", "built"], "description": "`design`: the HLD is right. `built`: what is built is right." },
                    "label": { "type": "string", "description": "The answer in a few words." },
                    "consequence": { "type": "string", "description": "What follows for the author, in one or two sentences." },
                    "edits": {
                        "type": "array",
                        "description": "The edits of HLD files that follow from the answer.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string", "description": "The HLD file." },
                                "heading": { "type": "string", "description": "For an empty `old` alone: the heading after which `new` goes." },
                                "old": { "type": "string", "description": "The text that changes, byte for byte. It stands one time in the file. Empty to add text." },
                                "new": { "type": "string", "description": "The new text." },
                            },
                            "required": ["path", "old", "new"],
                        },
                    },
                    "work": { "type": "string", "description": "The work that follows from the answer, where something must be built or removed." },
                },
                "required": ["key", "label", "consequence"],
            },
            "recommended": {
                "type": "object",
                "properties": {
                    "answer": { "type": "string", "enum": ["design", "built"] },
                    "reason": { "type": "string", "description": "Why, in one sentence." },
                },
                "required": ["answer", "reason"],
            },
        },
        "required": ["check_id", "difference_id"],
    })
);
