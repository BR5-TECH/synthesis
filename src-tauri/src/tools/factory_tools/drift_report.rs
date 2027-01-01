//! `DRT-drift-tools.md`: `report_drift`. The default agent compares the HLD and the
//! features with the specifications itself, and records what it found. The rules stay
//! with `crate::factory::drift::report`.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Runtime};

use super::drift::{invalid, only_the_author, refusal_of, MAX_CARD_REQUEST};
use super::queue::portable;
use super::refusal::FactoryToolRefusal;
use super::*;
use crate::comments::{self, Participant};
use crate::factory::drift;
use crate::factory::drift::model::PartState;
use crate::factory::drift::report::{report_impl, Refused, Report, ReportedPart, Reporter};
use crate::factory::maintainer::model::ActionCause;
use crate::factory::FactoryError;
use crate::logging::{LogSink, BUFFER};

pub const REPORT_DRIFT: &str = "report_drift";

/// DRT contract surface: the fixed description.
pub const REPORT_DRIFT_DESCRIPTION: &str = "Record what you found when you compared the HLD and the features of the plan with the specifications: the parts that you compared, and each difference with a quote of each side, two answers, and your recommendation. The statement says what is true now, and for missing work it is the promise. Synthesis checks each quote against its file or its plan item, tells you which differences it refused and why, and shows the others to the author, who decides them. Call it after each group of parts, so that nothing is lost, and set `ended` on the last call. It changes no document.";

#[derive(Debug, Clone, Deserialize)]
pub struct PartArg {
    pub title: String,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub specifications: Vec<String>,
    pub state: PartState,
    #[serde(default)]
    pub why: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReportDriftArgs {
    #[serde(default)]
    pub check_id: Option<String>,
    #[serde(default)]
    pub request: Option<String>,
    #[serde(default)]
    pub parts: Vec<PartArg>,
    #[serde(default)]
    pub differences: Vec<Value>,
    #[serde(default)]
    pub planned: Option<usize>,
    #[serde(default)]
    pub ended: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReportDriftOutput {
    pub check_id: String,
    pub stored: usize,
    /// The differences of the call that were known already.
    pub known: usize,
    pub refused: Vec<Refused>,
    /// The names in `parts` that the project does not have.
    pub unknown: Vec<String>,
    /// The parts that are not checked whole.
    pub left: usize,
}

/// `report_drift` (DRT-FR-MFZP, DRT-FR-XCRM).
pub struct ReportDriftTool<R: Runtime> {
    app: AppHandle<R>,
    discussion_id: String,
    author: Participant,
    cause: Option<ActionCause>,
}

impl<R: Runtime> ReportDriftTool<R>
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

    pub fn run(&self, args: ReportDriftArgs) -> Result<ReportDriftOutput, FactoryToolRefusal> {
        let started = Instant::now();
        let outcome = self.report(args);
        log_outcome(&self.app, &BUFFER, REPORT_DRIFT, started, &outcome);
        outcome
    }

    fn report(&self, args: ReportDriftArgs) -> Result<ReportDriftOutput, FactoryToolRefusal> {
        let agent_id = match &self.author {
            Participant::Agent { agent_id, .. } if self.cause == Some(ActionCause::Author) => {
                agent_id.clone()
            }
            _ => return Err(only_the_author("a comparison of the documents")),
        };
        let by = Reporter { discussion_id: self.discussion_id.clone(), agent_id };
        let part = |part: PartArg| ReportedPart {
            title: part.title,
            features: part.features,
            specifications: part.specifications,
            // A part that the agent did not reach is one that is left.
            state: match part.state {
                PartState::Waiting => PartState::NotChecked,
                state => state,
            },
            why: part.why,
        };
        let report = Report {
            check_id: args.check_id,
            request: args.request,
            parts: args.parts.into_iter().map(part).collect(),
            differences: args.differences,
            planned: args.planned.unwrap_or_default(),
            ended: args.ended.unwrap_or_default(),
        };
        let refused = |e: FactoryError| match e.code.as_str() {
            drift::ERR_REQUEST_INVALID => invalid("bad_request", &e.message),
            _ => refusal_of(&e),
        };
        let done = report_impl(&self.app, &BUFFER, &by, report).map_err(refused)?;
        if done.first {
            // DRT-FR-XCRM: the next comment of this turn carries the card.
            comments::add_turn_card(
                &self.discussion_id,
                &self.author,
                comments::Attachment::DriftCheck {
                    check_id: done.check.id.clone(),
                    request: comments::one_line(&done.check.request, MAX_CARD_REQUEST),
                },
            );
        }
        Ok(ReportDriftOutput {
            check_id: done.check.id,
            stored: done.stored,
            known: done.known,
            refused: done.refused,
            unknown: done.unknown,
            left: done.check.parts.left,
        })
    }
}

/// One of the two answers, as a schema.
fn answer(description: &str) -> Value {
    json!({
        "type": "object",
        "description": description,
        "properties": {
            "label": { "type": "string", "description": "The answer in a few words." },
            "consequence": { "type": "string", "description": "What follows for the author, in one or two sentences." },
            "edits": { "type": "array", "description": "Edits of HLD files. Usually only `built` has them.", "items": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "heading": { "type": "string", "description": "For an empty `old` alone: the heading after which `new` goes." },
                    "old": { "type": "string", "description": "The text that changes, byte for byte, one time in the file. Empty to add text." },
                    "new": { "type": "string" },
                },
                "required": ["path", "old", "new"],
            } },
            "work": { "type": "string", "description": "The work that follows, also a change of a specification or of a plan item. Every answer changes something, so leave this empty only where the edits are all of it." },
        },
        "required": ["label", "consequence", "work"],
    })
}

portable!(
    ReportDriftTool,
    REPORT_DRIFT,
    REPORT_DRIFT_DESCRIPTION,
    ReportDriftArgs,
    ReportDriftOutput,
    json!({
        "type": "object",
        "properties": {
            "check_id": { "type": "string", "description": "The id from your first call. Leave it out only on the first call of a new comparison." },
            "request": { "type": "string", "maxLength": drift::model::MAX_REQUEST, "description": "On the first call: what the author wants to know, in plain words, with what to leave out." },
            "parts": { "type": "array", "description": "The parts that you compared, and the ones that you leave for a later check.", "items": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "The subject in a few words. The same title changes the same part." },
                    "features": { "type": "array", "items": { "type": "string" }, "description": "Names of HLD parts and ids of plan items." },
                    "specifications": { "type": "array", "items": { "type": "string" }, "description": "Paths." },
                    "state": { "type": "string", "enum": ["checked", "partly_checked", "not_checked"] },
                    "why": { "type": "string", "description": "Why it is not checked whole." },
                },
                "required": ["title", "features", "specifications", "state"],
            } },
            "differences": { "type": "array", "maxItems": drift::report::MAX_REPORTED, "description": "The new differences. Send a refused one again with its correction, and no stored one.", "items": {
                "type": "object",
                "properties": {
                    "same_as": { "type": "string", "description": "The id of the known difference that says the same. The other fields then count for nothing." },
                    "question": { "type": "string", "description": "One short question for the author, in plain words." },
                    "statement": { "type": "string", "description": "One plain sentence: what is true now. For `missing_work`: the promise, as a sentence that is true after the work." },
                    "feature_ids": { "type": "array", "items": { "type": "string" }, "description": "Names of HLD parts." },
                    "kind": { "type": "string", "enum": ["old_text", "missing_work", "your_call"], "description": "`old_text`: a specification follows a later decision than the HLD text, and `built` corrects that text. `missing_work`: a promise that no specification holds. `your_call`: each other one." },
                    "sides": { "type": "array", "minItems": 2, "maxItems": 6, "description": "What each level says: `hld` or `feature`, and `specification`. A level that says nothing is a side with its `level` alone.", "items": {
                        "type": "object",
                        "properties": {
                            "level": { "type": "string", "enum": ["hld", "feature", "specification"] },
                            "path": { "type": "string", "description": "The file. None for a `feature`." },
                            "ref": { "type": "string", "description": "The plan item of a `feature`. Otherwise the name of the HLD part: its requirement id, title, or heading." },
                            "quote": { "type": "string", "description": "One or a few sentences, word for word." },
                        },
                        "required": ["level"],
                    } },
                    "answers": { "type": "object", "properties": {
                        "design": answer("The HLD or the feature is right."),
                        "built": answer("The specification is right."),
                    }, "required": ["design", "built"] },
                    "recommended": { "type": "object", "properties": {
                        "answer": { "type": "string", "enum": ["design", "built"] },
                        "reason": { "type": "string", "description": "Why, in one sentence." },
                    }, "required": ["answer", "reason"] },
                },
                "required": ["question", "statement", "feature_ids", "kind", "sides", "answers"],
            } },
            "planned": { "type": "integer", "minimum": 0, "description": "How many promises of the parts of this call are not built, and an open task holds them. They are no differences." },
            "ended": { "type": "boolean", "description": "True on the last call of the comparison." },
        },
        "required": ["parts", "differences"],
    })
);
