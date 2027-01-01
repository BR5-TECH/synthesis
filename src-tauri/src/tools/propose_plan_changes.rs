//! `propose_plan_changes` — propose work on the delivery plan from a Map
//! discussion (`PPT-propose-plan-changes-tool.md`).
//!
//! One call carries a batch of rows: a new issue, a change to a plan issue, or
//! a new task. The tool records the batch as one plan proposal and appends one
//! comment of the agent, through `crate::map_plan`. While a row of its
//! proposal waits, a call with `updates` changes that proposal in place. The
//! first successful call of a turn posts the card of the turn, and later calls
//! of the turn update it with no comment (PPT-FR-ZMBA). It writes nothing to
//! GitHub, creates no task and no label, and does not change the read cache
//! of the plan (PPT-FR-WBYJ). The rows are applied only when the author accepts
//! them.

use std::collections::BTreeMap;
use std::sync::Arc;

use rig::tool::ToolErrorKind;
use serde::{Deserialize, Deserializer, Serialize};

use super::plan_refusals::{
    log_recorded, log_refused, plan_is_unavailable, plan_unavailable, GateWords, PlanRefusal,
};
use super::{require_open_project, ToolRefusal, RATIONALE_NO_SPOKEN_PART};
use crate::agent_conversations::tool_wiring::map_plan_tools_enabled;
use crate::agent_conversations::{ConversationOrigin, OwnedRoots};
use crate::comments::{self, Participant};
use crate::delivery::github::plan_reads::{self, PlanFactsQuery};
use crate::delivery::DeliveryError;
use crate::logging::{LogBuffer, LogSink, BUFFER};
use crate::map_plan::{
    self, ItemArg, MapPlanError, MapPlanProposal, PlanSource, ProposalComment, ProposalNotes,
    RowFields,
};
use crate::project_scope::context::JoinLogged;
use updates::PlanUpdateArg;

pub mod basis;
pub mod changes;
pub mod flow_rows;
pub mod milestones;
pub mod plan_fields;
pub mod rows;
pub mod tickets;
pub mod turn_card;
pub mod updates;

pub use turn_card::{CardState, PlanTurnCard};

/// PPT-FR-STDD.
pub const NAME: &str = "propose_plan_changes";

/// PPT-FR-PMQL: the most rows of one call.
pub const MAX_ROWS: usize = 20;
/// PPT-FR-RKWB: the most rows of a call whose rows set `hld` alone.
pub const MAX_LINK_ROWS: usize = 60;

/// PPT-FR-QHVE: the most characters of `decided` and of `touches`.
pub const NOTE_CHAR_LIMIT: usize = 300;

/// PPT-FR-FFML: the fixed description of the contract surface.
pub const DESCRIPTION: &str = "Propose work on the delivery plan: new issues, edits to plan issues, milestones, and new tasks. One call carries a batch of rows. Each row is `create_issue`, `modify_issue`, `create_milestone`, `modify_milestone`, `new_task`, `modify_task`, or `drop_task`. Plan the tasks of a feature as `new_task` rows, usually one or two and seldom more than three, and never as `create_issue` rows: the author adds the tasks to the plan later. Rework the tasks of a feature that are not in the plan yet with `modify_task` and `drop_task`. The author accepts or rejects each row on its own, and nothing is written to GitHub and no task is created until they accept. Work that needs no plan item is a `new_task` row with no `parent_issue` and no `parent_row`: it is a task of its own, and it needs no delivery plan. A new issue can set title, body, Type, milestone, parent, and labels. An edit of an issue can set title, body, Type, milestone, parent, labels to add and to remove, a close reason, and the Status. Use only labels, Types, milestones, and Status options that exist: read them with `list_plan_issues`. A parent can be a plan issue (`parent_issue`), or the new issue of an earlier `create_issue` row of the same call (`parent_row`), for a new issue and for an edit of one. You can also plan milestones. A `create_milestone` row carries `title`, and optionally `description` and `due` as `YYYY-MM-DD`. A `modify_milestone` row carries `number` and at least one of `title`, `description`, `due` (`null` removes it), and `state` (`closed` closes it and `open` reopens it). Read the milestones, with their state and their issue counts, with `list_plan_milestones`, and the issues with `list_plan_issues`. A milestone title must be new: GitHub refuses a duplicate. A new issue, or a change to an issue, can name a `create_milestone` row of the same call with `milestone_row`, in place of `milestone`. Plan a milestone and its issues in one batch: put the milestone row first. The author accepts the milestone row first, and then the issues use the real milestone. A milestone with open plan issues cannot be closed: you cannot propose it. Tell the author which issues are open, and propose rows that close those issues in the same batch. A row of the same batch that closes an issue counts as closed. Where a feature exists but is not fully built, propose a `new_task` that finishes it, in place of an issue. Name in its `parent_issue` the feature that the task belongs to, or the task issue or the defect that has no text yet: on the accept, the new task becomes the text of that item. New work starts with questions to the author, and not with a proposal, unless the author tells you to propose at once or the discussion settled each point already. To plan new work, send one package in one call: a `create_issue` row for the feature, and each of its tasks as a `new_task` row that names it in `parent_row`, with the order in `after`. A fix that belongs to no feature is a package too: a `create_issue` row of a defect Type, and its one task, which names it in `parent_row` and has no `after`. When the work is a ticket that exists on GitHub, give its number in `from_ticket` of the `create_issue` row, so that no second ticket is made. The title, the body, and the Type then come from the ticket: give one of them only to propose a change of the ticket. Keep the discussion on one topic. Propose one complete step in one call: every row that the step needs, up to 20. A step of 5 to 10 related rows is normal. Do not split one step into several calls of a few rows, and do not propose the work of later steps before the author decided this one. While a row of your proposal still waits and the discussion asks for a different change, send `updates` in place of `rows`. Each update gives `action`: `change` with the `key` of a row and the full new row, `add` with a new row and a new `key`, or `withdraw` with the `key` of a row you no longer offer. A rejected row can be changed, and the author decides it again. The author may edit the fields of a row before they accept it. You do not see that edit before the accept. An update of a row discards the edit of the author for that row. An accepted or failed row can not be updated. Say what you propose and why, in a sentence or two as you would put it to a colleague. Put one `<spoken>…</spoken>` tag in `rationale`, anywhere in it: one or two short sentences that a voice can read aloud. A rationale with no tag is refused. Your turn continues after a successful call: you can read issues and send `updates` to the same proposal. Only the first successful call of a turn posts its rationale. End the turn with a short reply. It is posted only where you changed the proposal after its rationale. A row can also set `release`, `priority`, and `hld`, the link of an issue to the HLD. To map issues that exist, send one `modify_issue` row with `hld` for each issue of the scope in one call: such a call takes up to 60 rows. Where the plan is a Flow file, an issue is a Flow item, `number` is its item id, and labels, Status, close, and milestone state do not apply.";

const RATIONALE_DESCRIPTION: &str = "What you propose and why, in a sentence or two as you would put it to a colleague. The author reads this as your comment. It holds one `<spoken>…</spoken>` tag with one or two short sentences that a voice can read aloud. Required on the first successful call of a turn; a later call of the turn does not post it.";
const DECIDED_DESCRIPTION: &str = "What the author decided in this conversation before the proposal, in one line of plain text of at most 300 characters, for example `Refresh at application start. Keep the old list when it fails.` The author sees it on the card. Leave it out when the author decided nothing yet. With `updates`, it replaces the line of the card.";
const TOUCHES_DESCRIPTION: &str = "What the work touches, in one line of plain text of at most 300 characters: the specifications, the plan items, the tasks, and the runs, by name or in counts. The author sees it on the card. With `updates`, it replaces the line of the card.";
const ROWS_DESCRIPTION: &str = "The rows of a new proposal, 1 to 20. The author decides each row on its own. Leave it out when you pass `updates`.";
const UPDATES_DESCRIPTION: &str = "Changes to your proposal that still has a waiting row, in place of `rows`, in the order they apply. A `change` gives the `key` of a row and the full new `row`, with the same `op`; the author decides it again. An `add` gives a new `key` and its `row`. A `withdraw` gives the `key` of a row you no longer offer, and no `row`. An accepted or failed row can not be updated.";
const ACTION_DESCRIPTION: &str =
    "`change` replaces a row, `add` adds a row, and `withdraw` takes a row out of the proposal.";
const UPDATE_KEY_DESCRIPTION: &str =
    "The `key` of the row to change or withdraw, or the new `key` of the row to add.";
const UPDATE_ROW_DESCRIPTION: &str = "The full row, with the fields of a row of `rows`. Its `key` is the `key` of the update. For `change` and `add` only.";
const KEY_DESCRIPTION: &str =
    "A name for the row that no other row of the call has. `parent_row` uses it.";
const OP_DESCRIPTION: &str = "`create_issue` proposes a new issue, `modify_issue` proposes an edit to a plan issue, `new_task` proposes a new task for an agent, `modify_task` proposes an edit to a task that is not in the plan yet, and `drop_task` proposes to archive one.";
const TITLE_DESCRIPTION: &str = "The title of the issue. Required for `create_issue`. On `modify_issue`, give it only to replace the title.";
const BODY_DESCRIPTION: &str = "The body of the issue in Markdown. For `new_task`, the full text of the task, which is required. For `modify_task`, the whole new text. On `modify_issue`, give it only to replace the whole body.";
const TYPE_DESCRIPTION: &str =
    "The Type of the issue. It must be a Type that the repository offers.";
const MILESTONE_DESCRIPTION: &str = "The exact title of a milestone of the plan. `null` removes the milestone of an existing issue. Do not give it with `milestone_row`.";
const MILESTONE_ROW_DESCRIPTION: &str = "The `key` of an earlier `create_milestone` row of this call: the milestone of a new issue, or the new milestone of a changed issue. Do not give it with `milestone`.";
const MILESTONE_TITLE_DESCRIPTION: &str = "The title of the milestone. Required for `create_milestone`, and it must be new. On `modify_milestone`, give it only to rename the milestone.";
const DESCRIPTION_FIELD_DESCRIPTION: &str =
    "The description of the milestone. `create_milestone` and `modify_milestone` only.";
const DUE_DESCRIPTION: &str = "The due date of the milestone in the form YYYY-MM-DD. On `modify_milestone`, `null` removes it. Milestone rows only.";
const STATE_DESCRIPTION: &str = "`closed` closes the milestone and `open` reopens it. A milestone with open plan issues cannot be closed. `modify_milestone` only.";
const PARENT_ISSUE_DESCRIPTION: &str = "The number of a plan issue to set as the parent, or its item id where the plan is a Flow file. `null` removes the parent of an existing issue. Do not give it with `parent_row`. On `new_task`, the plan item that the task belongs to.";
const PARENT_ROW_DESCRIPTION: &str = "The `key` of an earlier `create_issue` row of this call: the parent of a new issue, the new parent of a changed issue, or the new feature that a `new_task` belongs to. Do not give it with `parent_issue`.";
const LABELS_DESCRIPTION: &str =
    "Labels of the new issue. Each must already exist in the repository. `create_issue` only.";
const NUMBER_DESCRIPTION: &str = "The number of the plan issue to change for `modify_issue`, or the number of the milestone to change for `modify_milestone`. Where the plan is a Flow file, the item id.";
const RELEASE_DESCRIPTION: &str =
    "The release of a milestone or of a defect. `null` removes it. Another row takes no release.";
const PRIORITY_DESCRIPTION: &str = "The priority of the issue: `high`, `normal`, or `low`. `create_issue` and `modify_issue` only.";
const HLD_DESCRIPTION: &str = "The link of the issue to the HLD: one entry for each link line, for example `Causal debugging above waveforms: TF-6.2, TF-6.10`, a title or heading alone, or requirement ids alone. Name a requirement by its id and each other part by its title or heading, as `list_hld_parts` gives it. `null` or an empty list removes the link. `create_issue` and `modify_issue` only.";
const LABELS_ADD_DESCRIPTION: &str = "Labels to add. Each must already exist in the repository.";
const LABELS_REMOVE_DESCRIPTION: &str =
    "Labels to remove. Each must already exist in the repository.";
const CLOSE_REASON_DESCRIPTION: &str = "Closes the issue with this reason.";
const STATUS_DESCRIPTION: &str =
    "The Status of the issue on the Project. It must be an option of the Status field.";
const NAME_DESCRIPTION: &str = "The name of the new task, or the new name of a changed one. `new_task` and `modify_task` only. The text is `body`.";
const TASK_DESCRIPTION: &str =
    "The id of a task of a feature that is not in the plan yet. `modify_task` and `drop_task` only.";
const AFTER_DESCRIPTION: &str = "What must merge before this task: the `key` of another task row of the proposal, the id of a task that is not in the plan yet, or a task or a defect of the plan. An empty list removes the order. `new_task` and `modify_task` only.";
const FROM_TICKET_DESCRIPTION: &str = "The number of an issue that exists on GitHub and becomes the plan item, in place of a new issue. The title, the body, the Type, the milestone, and the parent then come from the ticket: give one of them only to propose a change of the ticket. `labels` are added to it. `create_issue` only.";
const TICKET_ONLY_DESCRIPTION: &str = "True for an issue of a task Type under a feature that gets no text for an agent. Set it only where the author asked for a ticket alone. `create_issue` only.";

// PPT contract surface, "Refusals".
pub const CONVERSATION_RESOLVED: &str =
    "This conversation is resolved and takes no further comments, so nothing was proposed.";
pub const CARD_OPEN: &str = "A proposal of yours still waits for the decisions of the author. To change it, send `updates` in place of `rows`. Otherwise wait for the decisions, then propose again. Nothing was proposed.";
pub const ONE_CARD_A_TURN: &str = "This turn already posted a plan proposal. Change it with `updates`, or end your turn with a short reply. Nothing was proposed.";
pub const BLANK_RATIONALE: &str =
    "Say what you propose and why. The author reads this beside the card.";
pub const DECIDED_TOO_LONG: &str =
    "`decided` is longer than 300 characters. Give one short line. Nothing was proposed.";
pub const TOUCHES_TOO_LONG: &str =
    "`touches` is longer than 300 characters. Give one short line. Nothing was proposed.";
pub const NOT_RECORDED: &str = "The proposal could not be recorded.";

const WORDS: GateWords = GateWords {
    after: " A task with no plan item needs no plan: send it as a `new_task` row with no `parent_issue` and no `parent_row`.",
};

/// A value that can be absent, `null`, or given: `None`, `Some(None)`, or
/// `Some(Some(_))`.
fn nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// PVC-FR-SQAF: the `op` of a row, with an earlier spelling read as the current
/// one. Every other value stays as the model sent it.
fn plan_op<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let op = String::deserialize(deserializer)?;
    let current =
        rows::OP_ALIASES.iter().find(|(alias, _)| *alias == op).map(|(_, current)| *current);
    Ok(current.map_or(op, str::to_string))
}

/// One row, as the model composed it. Unknown fields are ignored (TLC-FR-07).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PlanRowArg {
    #[serde(default)]
    pub key: String,
    #[serde(default, deserialize_with = "plan_op")]
    pub op: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default, rename = "type")]
    pub type_name: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    pub milestone: Option<Option<String>>,
    #[serde(default)]
    pub milestone_row: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    pub due: Option<Option<String>>,
    #[serde(default)]
    pub state: Option<String>,
    /// PPT-FR-DNJA: a GitHub number, or a Flow item id.
    #[serde(default, deserialize_with = "nullable")]
    pub parent_issue: Option<Option<ItemArg>>,
    #[serde(default)]
    pub parent_row: Option<String>,
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    /// PPT-FR-DNJA: a GitHub number, or a Flow item id.
    #[serde(default)]
    pub number: Option<ItemArg>,
    #[serde(default)]
    pub labels_add: Option<Vec<String>>,
    #[serde(default)]
    pub labels_remove: Option<Vec<String>>,
    #[serde(default)]
    pub close_reason: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// PPT-FR-PGIA, PPT-FR-UTGK: the id of a task that is not in the plan.
    #[serde(default, alias = "change")]
    pub task: Option<String>,
    /// PPT-FR-WSPA: row keys, change ids, and plan items.
    #[serde(default)]
    pub after: Option<Vec<ItemArg>>,
    /// PPT-FR-IOEE: a task that is not in the plan.
    #[serde(default)]
    pub ticket_only: Option<bool>,
    /// PPT-FR-OIMA: the number of an existing issue that becomes the plan item.
    #[serde(default)]
    pub from_ticket: Option<u64>,
    /// PPT-FR-CKTB: `null` removes the release.
    #[serde(default, deserialize_with = "nullable")]
    pub release: Option<Option<String>>,
    /// PPT-FR-CKTB: `high`, `normal`, or `low`; `null` is `normal`.
    #[serde(default, deserialize_with = "nullable")]
    pub priority: Option<Option<String>>,
    /// PPT-FR-CKTB: link entries; `null` removes them.
    #[serde(default, deserialize_with = "nullable")]
    pub hld: Option<Option<Vec<String>>>,
}

impl PlanRowArg {
    /// PPT-FR-RKWB: whether the row changes the link of an issue and nothing
    /// else.
    pub(super) fn sets_link_only(&self) -> bool {
        self.op == "modify_issue"
            && self.hld.is_some()
            && self.title.is_none()
            && self.body.is_none()
            && self.type_name.is_none()
            && self.milestone.is_none()
            && self.milestone_row.is_none()
            && self.parent_issue.is_none()
            && self.parent_row.is_none()
            && self.labels_add.is_none()
            && self.labels_remove.is_none()
            && self.close_reason.is_none()
            && self.status.is_none()
            && self.release.is_none()
            && self.priority.is_none()
    }

    /// The GitHub number of `number`.
    pub fn number_i64(&self) -> Option<i64> {
        self.number.as_ref().and_then(ItemArg::as_i64)
    }

    /// What the row says to the other rows of its proposal.
    pub(super) fn facts(&self) -> changes::RowFacts<'_> {
        changes::RowFacts {
            key: &self.key,
            op: &self.op,
            issue_type: self.type_name.as_deref(),
            parent_row: self.parent_row.as_deref(),
            from_ticket: self.from_ticket,
        }
    }
}

/// The arguments. There is no parameter that names a discussion, a repository,
/// a conversation, or a path (PPT-FR-VFOX).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProposePlanChangesArgs {
    /// PPT-FR-NXPZ: required before the turn has a card.
    #[serde(default)]
    pub rationale: String,
    /// PPT-FR-QHVE.
    #[serde(default)]
    pub decided: Option<String>,
    /// PPT-FR-QHVE.
    #[serde(default)]
    pub touches: Option<String>,
    #[serde(default)]
    pub rows: Option<Vec<PlanRowArg>>,
    /// PPT-FR-STLY: the updates of the open proposal, in place of `rows`.
    #[serde(default)]
    pub updates: Option<Vec<PlanUpdateArg>>,
}

/// PPT-FR-DYGT: a row of a task that has no plan item.
fn standalone(row: &PlanRowArg) -> bool {
    row.op == rows::OP_TASK
        && row.parent_issue.as_ref().is_none_or(Option::is_none)
        && row.parent_row.is_none()
}

impl ProposePlanChangesArgs {
    /// PPT-FR-DYGT: whether each row of the call is a standalone task. A
    /// `withdraw` gives no row.
    fn standalone_alone(&self) -> bool {
        match (&self.rows, &self.updates) {
            (Some(rows), None) => !rows.is_empty() && rows.iter().all(standalone),
            (None, Some(updates)) => {
                !updates.is_empty() && updates.iter().all(|u| u.row.as_ref().is_none_or(standalone))
            }
            _ => false,
        }
    }
}

/// The data object of the contract surface: one shape for a new proposal, and
/// one for an update (PPT contract surface, "Output").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum ProposePlanChangesOutput {
    Proposed { proposed: bool, rows: usize },
    Updated { updated: bool, changed: usize, added: usize, withdrawn: usize },
}

/// TLC-FR-06: the JSON Schema of the contract surface.
pub fn parameters() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "rationale": { "type": "string", "description": RATIONALE_DESCRIPTION },
            "decided": { "type": "string", "description": DECIDED_DESCRIPTION },
            "touches": { "type": "string", "description": TOUCHES_DESCRIPTION },
            "rows": {
                "type": "array",
                "description": ROWS_DESCRIPTION,
                "minItems": 1,
                "maxItems": MAX_LINK_ROWS,
                "items": row_schema(),
            },
            "updates": {
                "type": "array",
                "description": UPDATES_DESCRIPTION,
                "minItems": 1,
                "maxItems": MAX_LINK_ROWS,
                "items": {
                    "type": "object",
                    "properties": {
                        "action": {
                            "type": "string",
                            "enum": [updates::ACTION_CHANGE, updates::ACTION_ADD, updates::ACTION_WITHDRAW],
                            "description": ACTION_DESCRIPTION,
                        },
                        "key": { "type": "string", "description": UPDATE_KEY_DESCRIPTION },
                        "row": described(row_schema(), UPDATE_ROW_DESCRIPTION),
                    },
                    "required": ["action", "key"],
                },
            },
        },
    })
}

/// `schema` with its description.
fn described(mut schema: serde_json::Value, description: &str) -> serde_json::Value {
    schema["description"] = serde_json::json!(description);
    schema
}

/// TLC-FR-06: the schema of one row, for `rows` and for the `row` of an update.
fn row_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "key": { "type": "string", "description": KEY_DESCRIPTION },
            "op": {
                "type": "string",
                "enum": rows::OPS,
                "description": OP_DESCRIPTION,
            },
            "title": { "type": "string", "description": format!("{TITLE_DESCRIPTION} {MILESTONE_TITLE_DESCRIPTION}") },
            "body": { "type": "string", "description": BODY_DESCRIPTION },
            "type": { "type": "string", "description": TYPE_DESCRIPTION },
            "milestone": { "type": ["string", "null"], "description": MILESTONE_DESCRIPTION },
            "milestone_row": { "type": "string", "description": MILESTONE_ROW_DESCRIPTION },
            "description": { "type": "string", "description": DESCRIPTION_FIELD_DESCRIPTION },
            "due": { "type": ["string", "null"], "description": DUE_DESCRIPTION },
            "state": { "type": "string", "enum": ["open", "closed"], "description": STATE_DESCRIPTION },
            "parent_issue": { "type": ["integer", "string", "null"], "description": PARENT_ISSUE_DESCRIPTION },
            "parent_row": { "type": "string", "description": PARENT_ROW_DESCRIPTION },
            "labels": { "type": "array", "items": { "type": "string" }, "description": LABELS_DESCRIPTION },
            "number": { "type": ["integer", "string"], "description": NUMBER_DESCRIPTION },
            "labels_add": { "type": "array", "items": { "type": "string" }, "description": LABELS_ADD_DESCRIPTION },
            "labels_remove": { "type": "array", "items": { "type": "string" }, "description": LABELS_REMOVE_DESCRIPTION },
            "close_reason": { "type": "string", "enum": ["completed", "not_planned"], "description": CLOSE_REASON_DESCRIPTION },
            "status": { "type": "string", "description": STATUS_DESCRIPTION },
            "name": { "type": "string", "description": NAME_DESCRIPTION },
            "task": { "type": "string", "description": TASK_DESCRIPTION },
            "after": { "type": "array", "items": { "type": ["string", "integer"] }, "description": AFTER_DESCRIPTION },
            "from_ticket": { "type": "integer", "description": FROM_TICKET_DESCRIPTION },
            "ticket_only": { "type": "boolean", "description": TICKET_ONLY_DESCRIPTION },
            "release": { "type": ["string", "null"], "description": RELEASE_DESCRIPTION },
            "priority": { "type": ["string", "null"], "enum": ["high", "normal", "low", null], "description": PRIORITY_DESCRIPTION },
            "hld": { "type": ["array", "null"], "items": { "type": "string" }, "description": HLD_DESCRIPTION },
        },
        "required": ["key", "op"],
    })
}

fn not_recorded() -> PlanRefusal {
    PlanRefusal::from(ToolRefusal::NotRecordedWith(NOT_RECORDED))
}

/// A failure of a read of the plan, in the terms of this tool.
fn plan_refusal<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    error: &DeliveryError,
) -> PlanRefusal {
    if error.code == crate::delivery::ERR_NO_PROJECT_OPEN {
        return ToolRefusal::NoProjectOpen.into();
    }
    if plan_is_unavailable(error) {
        return plan_unavailable(app, &WORDS);
    }
    not_recorded()
}

/// MPR-FR-MNTY: the source changed after the open proposal was made.
fn source_changed() -> PlanRefusal {
    PlanRefusal::invalid(
        "source_changed",
        "The delivery source of the plan changed after your proposal was made. Wait for the decisions of the author, then propose again. Nothing was updated.",
    )
}

fn card_open() -> PlanRefusal {
    PlanRefusal::new(ToolErrorKind::PermissionDenied, "card_open", true, CARD_OPEN)
}

fn one_card_a_turn() -> PlanRefusal {
    PlanRefusal::invalid("one_card_a_turn", ONE_CARD_A_TURN)
}

fn resolved() -> PlanRefusal {
    PlanRefusal::new(
        ToolErrorKind::PermissionDenied,
        "conversation_resolved",
        false,
        CONVERSATION_RESOLVED,
    )
}

/// The typed errors of `crate::map_plan` in this tool's terms (PPT-FR-AYQT,
/// PPT-FR-BSSO, PPT-FR-UZEK).
fn record_refusal(error: &MapPlanError) -> PlanRefusal {
    match error.code.as_str() {
        "proposal_open" => card_open(),
        comments::ERR_DISCUSSION_RESOLVED => resolved(),
        _ => not_recorded(),
    }
}

/// PPT-FR-QHVE: one text of the card on one line, less its citation markers. A
/// blank one is none.
fn note(
    text: Option<&str>,
    code: &'static str,
    too_long: &'static str,
) -> Result<Option<String>, PlanRefusal> {
    let text = crate::agent_conversations::strip_citation_markers(text.unwrap_or_default());
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > NOTE_CHAR_LIMIT {
        return Err(PlanRefusal::invalid(code, too_long));
    }
    Ok(Some(line).filter(|line| !line.is_empty()))
}

/// PPT-FR-STDD: `propose_plan_changes` as a `rig` portable tool. `card` is the
/// plan card of the turn, which the loop reads when the turn ends
/// (CVL-FR-KYBE).
pub struct ProposePlanChangesTool<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    roots: OwnedRoots,
    origin: ConversationOrigin,
    author: Participant,
    card: Arc<PlanTurnCard>,
    buffer: &'static LogBuffer,
}

impl<R: tauri::Runtime> ProposePlanChangesTool<R>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    /// PPT-FR-VFOX: bound to the turn's Map discussion and agent.
    pub fn new(
        app: tauri::AppHandle<R>,
        roots: OwnedRoots,
        origin: ConversationOrigin,
        author: Participant,
        card: Arc<PlanTurnCard>,
    ) -> Self {
        ProposePlanChangesTool { app, roots, origin, author, card, buffer: &BUFFER }
    }

    /// The same tool, reporting into `buffer`.
    #[cfg(test)]
    pub fn with_buffer(mut self, buffer: &'static LogBuffer) -> Self {
        self.buffer = buffer;
        self
    }

    /// PPT-FR-DGAA: the call with its logging. The fields are counts and ids,
    /// and never a title, a body, a label, a task name, or the rationale.
    async fn run(
        &self,
        args: ProposePlanChangesArgs,
    ) -> Result<ProposePlanChangesOutput, PlanRefusal> {
        let mut fields = crate::log_fields! {
            "discussionId" => self.origin.discussion_id(),
            "rows" => args.rows.as_ref().map_or(0, Vec::len),
            "updates" => args.updates.as_ref().map_or(0, Vec::len),
        };
        let outcome = self.propose(args).await;
        match &outcome {
            Ok((_, counts)) => {
                for (name, count) in counts {
                    fields.insert((*name).to_string(), serde_json::json!(count));
                }
                log_recorded(&self.app, self.buffer, NAME, fields)
            }
            Err(refusal) => {
                // PPT-FR-DGAA: the count of refused rows, for **rows refused**.
                if refusal.code == rows::ROWS_REFUSED {
                    fields.insert("rowsRefused".to_string(), rows::refused_count(refusal).into());
                }
                log_refused(&self.app, self.buffer, NAME, refusal, fields)
            }
        }
        outcome.map(|(output, _)| output)
    }

    /// The count of rows of each kind that a proposal holds.
    fn kinds(rows: &[map_plan::MapPlanRow]) -> BTreeMap<&'static str, usize> {
        let mut kinds = BTreeMap::new();
        for row in rows {
            let kind = match row.fields {
                RowFields::CreateIssue(_) => "createRows",
                RowFields::ModifyIssue(_) => "modifyRows",
                RowFields::CreateMilestone(_) => "createMilestoneRows",
                RowFields::ModifyMilestone(_) => "modifyMilestoneRows",
                RowFields::NewTask(_) => "taskRows",
                RowFields::ModifyTask(_) => "modifyTaskRows",
                RowFields::DropTask(_) => "dropTaskRows",
            };
            *kinds.entry(kind).or_insert(0) += 1;
        }
        kinds
    }

    /// PPT-FR-CXFG: the rationale as the model wrote it, less its citation
    /// markers, with its spoken part in place.
    fn comment_of(&self, rationale: &str) -> ProposalComment {
        ProposalComment {
            body: crate::agent_conversations::strip_citation_markers(rationale).into_owned(),
            author: self.author.clone(),
            spoken_original: None,
        }
    }

    /// PPT-FR-NXPZ.
    fn check_rationale(rationale: &str) -> Result<(), PlanRefusal> {
        if rationale.trim().is_empty() {
            return Err(PlanRefusal::invalid("rationale_blank", BLANK_RATIONALE));
        }
        if comments::spoken_part(rationale).is_none() {
            return Err(PlanRefusal::invalid("no_spoken_part", RATIONALE_NO_SPOKEN_PART));
        }
        Ok(())
    }

    /// The delivery source of the turn, read from disk.
    async fn source(&self) -> Result<basis::SourceAt, PlanRefusal> {
        let app = self.app.clone();
        crate::project_scope::context::spawn_blocking(move || {
            basis::source_at(&crate::delivery::source::project_root(&app)?)
        })
        .await
        .join_logged(&crate::logging::Unpublished, "propose_plan_changes::source")
        .map_err(|_| not_recorded())?
        .map(|(source, _)| source)
        .map_err(|e| plan_refusal(&self.app, &e))
    }

    /// MPR-FR-HNNV: the feature that the discussion is about, for the Factory
    /// surfaces `feature` and `change_request`.
    fn feature_of_discussion(&self) -> Option<String> {
        use crate::comments::{DiscussionTarget, FactorySurface};
        match &self.origin.target {
            DiscussionTarget::Factory {
                surface: FactorySurface::Feature | FactorySurface::FeatureTasks,
                subject,
            } => subject.clone(),
            _ => None,
        }
    }

    /// The plan that the rows are checked against: the facts of the plan, read
    /// from GitHub (PPT-FR-XMZF, PPT-FR-IPBW), or the Flow file, read once from
    /// disk (PPT-FR-UYZS). The HLD is read where a row names a part
    /// (PPT-FR-CKTB).
    async fn basis(
        &self,
        source: &basis::SourceAt,
        mut needs: rows::Needs,
    ) -> Result<basis::Basis, PlanRefusal> {
        let tickets = self.tickets(std::mem::take(&mut needs.tickets)).await?;
        tickets::fill_types(&mut needs, &tickets);
        let (app, source) = (self.app.clone(), source.clone());
        let wants_hld = needs.hld;
        let subject = self.feature_of_discussion();
        let wants_items = needs.task_items || subject.is_some();
        let local = crate::project_scope::context::spawn_blocking(move || {
            let root = crate::delivery::source::project_root(&app)?;
            let settings = match &source {
                // PPT-FR-DYGT: a standalone task uses no Type mapping.
                basis::SourceAt::None => Default::default(),
                _ => basis::settings_of(&root)?,
            };
            let hld = if wants_hld { basis::hld_index(&root) } else { Default::default() };
            let factory = if wants_items { basis::factory_facts(&app) } else { Default::default() };
            let flow = match &source {
                basis::SourceAt::File(flow_id) => {
                    let doc = basis::read_flow(&root, flow_id)?;
                    let closed = basis::closed_items(&app, &root, &doc);
                    Some((doc, closed))
                }
                basis::SourceAt::Github | basis::SourceAt::None => None,
            };
            let no_plan = source == basis::SourceAt::None;
            Ok::<_, DeliveryError>((settings, hld, factory, flow, no_plan))
        })
        .await
        .join_logged(&crate::logging::Unpublished, "propose_plan_changes::basis")
        .map_err(|_| not_recorded())?
        .map_err(|e| plan_refusal(&self.app, &e))?;
        let (settings, hld, (task_items, open_tasks), flow, no_plan) = local;
        let (plan, closed_items) = match flow {
            Some((doc, closed)) => (basis::Plan::Flow(doc), closed),
            None if no_plan => (basis::Plan::None, Default::default()),
            // PPT-FR-DYGT: standalone tasks use no fact of the GitHub plan.
            None if !needs.reads_plan => {
                (basis::Plan::Github(Default::default()), Default::default())
            }
            None => {
                let facts = plan_reads::plan_facts(
                    self.app.clone(),
                    PlanFactsQuery {
                        need_types: needs.types,
                        need_labels: needs.labels,
                        need_plan: needs.plan,
                        numbers: needs.numbers,
                        need_milestones: needs.milestones,
                    },
                )
                .await
                .map_err(|e| plan_refusal(&self.app, &e))?;
                (basis::Plan::Github(facts), Default::default())
            }
        };
        Ok(basis::Basis {
            plan,
            settings,
            hld,
            closed_items,
            task_items,
            open_tasks,
            change_keys: needs.change_keys,
            create_types: needs.create_types,
            first_tasks: needs.first_tasks,
            subject,
            ticket_rows: needs.ticket_rows,
            tickets,
        })
    }

    /// PPT-FR-OIMA: the tickets that the rows take. A call with none reads nothing.
    async fn tickets(&self, numbers: Vec<u64>) -> Result<tickets::Tickets, PlanRefusal> {
        if numbers.is_empty() {
            return Ok(tickets::Tickets::new());
        }
        let app = self.app.clone();
        crate::project_scope::context::spawn_blocking(move || tickets::read(&app, &numbers))
            .await
            .join_logged(&crate::logging::Unpublished, "propose_plan_changes::tickets")
            .map_err(|_| not_recorded())
    }

    /// The open proposal of the discussion. The store reads are synchronous and
    /// an accept can hold the lock for a while: they run off the async runtime.
    async fn open_proposal(&self) -> Result<Option<MapPlanProposal>, PlanRefusal> {
        let (app, id) = (self.app.clone(), self.origin.discussion_id().to_string());
        crate::project_scope::context::spawn_blocking(move || {
            map_plan::read_open_proposal(&app, &id)
        })
        .await
        .join_logged(&crate::logging::Unpublished, "propose_plan_changes::read_open_proposal")
        .map_err(|_| not_recorded())
    }

    async fn propose(
        &self,
        args: ProposePlanChangesArgs,
    ) -> Result<(ProposePlanChangesOutput, BTreeMap<&'static str, usize>), PlanRefusal> {
        require_open_project(&self.app)?;
        // PPT-FR-DYGT: while the plan is not available, a call of standalone
        // tasks alone goes on.
        let available = map_plan_tools_enabled(&self.app);
        let standalone_alone = args.standalone_alone();
        if !available && !standalone_alone {
            return Err(plan_unavailable(&self.app, &WORDS));
        }
        let notes = ProposalNotes {
            decided: note(args.decided.as_deref(), "decided_too_long", DECIDED_TOO_LONG)?,
            touches: note(args.touches.as_deref(), "touches_too_long", TOUCHES_TOO_LONG)?,
        };
        // PPT-FR-MYQS.
        let form = match (args.rows, args.updates) {
            (Some(rows), None) => Ok(rows),
            (None, Some(updates)) => Err(updates),
            _ => return Err(updates::not_one_form()),
        };
        // PPT-FR-BSSO.
        let discussion_id = self.origin.discussion_id();
        let folded =
            comments::locate_discussion_of(&self.roots.store, &self.origin.target, discussion_id);
        if folded.is_some_and(|d| d.resolved) {
            return Err(resolved());
        }
        let card = self.card.snapshot();
        // PPT-FR-ZMBA: a turn posts one card.
        if form.is_ok() && card.proposal_id.is_some() {
            return Err(one_card_a_turn());
        }
        let open = self.open_proposal().await?;
        // PPT-FR-NXPZ: the rationale of the first successful call of a turn.
        if card.proposal_id.is_none() {
            Self::check_rationale(&args.rationale)?;
        }
        match form {
            Ok(rows) => {
                // PPT-FR-AYQT.
                if open.is_some() {
                    return Err(card_open());
                }
                // MPR-FR-GRQW: a proposal with no plan needs no delivery source.
                let source = if available { self.source().await? } else { basis::SourceAt::None };
                self.record(&args.rationale, &rows, notes, &source).await
            }
            // PPT-FR-STLY, PPT-FR-ZMBA: a later call changes the card of the
            // turn only.
            Err(updates) => {
                let open = open
                    .filter(|o| card.proposal_id.as_ref().is_none_or(|id| *id == o.id))
                    .ok_or_else(updates::no_open_proposal)?;
                // MPR-FR-MNTY: the rows of a proposal name the items of one
                // source. PPT-FR-YUYB: a proposal with no plan takes standalone
                // tasks alone, in each state of the plan.
                let source = match open.source {
                    PlanSource::None if standalone_alone => basis::SourceAt::None,
                    _ if !available => return Err(plan_unavailable(&self.app, &WORDS)),
                    recorded => {
                        let now = self.source().await?;
                        if recorded != now.kind() {
                            return Err(source_changed());
                        }
                        now
                    }
                };
                let comment = card.proposal_id.is_none().then(|| self.comment_of(&args.rationale));
                self.update(comment, &updates, notes, &open, &source).await
            }
        }
    }

    /// PPT-FR-PMQL to PPT-FR-UZEK: record a new proposal.
    async fn record(
        &self,
        rationale: &str,
        rows: &[PlanRowArg],
        notes: ProposalNotes,
        source: &basis::SourceAt,
    ) -> Result<(ProposePlanChangesOutput, BTreeMap<&'static str, usize>), PlanRefusal> {
        let flow = source.kind() == PlanSource::File;
        let (needs, mut refused) = rows::check_shape_for(rows, flow)?;
        // PPT-FR-ELJI: the facts are read only for the rows that the shape
        // checks let through.
        let built = if refused.len() < rows.len() {
            let basis = self.basis(source, needs).await?;
            rows::build_rows(rows, &basis, &mut refused)
        } else {
            Vec::new()
        };
        rows::refusal_of(refused, rows::row_line)?;
        let kinds = Self::kinds(&built);
        let count = built.len();
        let comment = self.comment_of(rationale);
        let kind = source.kind();
        let (app, origin) = (self.app.clone(), self.origin.clone());
        let proposal = crate::project_scope::context::spawn_blocking(move || {
            map_plan::record_map_plan_proposal_from(&app, &origin, kind, built, notes, comment)
        })
        .await
        .join_logged(&crate::logging::Unpublished, "propose_plan_changes::record")
        .map_err(|_| not_recorded())?
        .map_err(|e| record_refusal(&e))?;
        // PPT-FR-ZMBA: set only after the record and its comment both landed.
        self.card.set(&proposal.id);
        Ok((ProposePlanChangesOutput::Proposed { proposed: true, rows: count }, kinds))
    }

    /// PPT-FR-STLY to PPT-FR-ISZR, PPT-FR-IRFE: update the open proposal in
    /// place. `comment` is the comment of the first successful call of a turn,
    /// and a later call of the turn has none.
    async fn update(
        &self,
        comment: Option<ProposalComment>,
        updates: &[PlanUpdateArg],
        notes: ProposalNotes,
        open: &MapPlanProposal,
        source: &basis::SourceAt,
    ) -> Result<(ProposePlanChangesOutput, BTreeMap<&'static str, usize>), PlanRefusal> {
        let (checked, needs, mut refused) = updates::check_updates(updates, open)?;
        let basis = self.basis(source, needs).await?;
        let closing = updates::closing_after(&checked, open);
        let mut built =
            updates::build_updates(&checked, updates.len(), &basis, &closing, &mut refused);
        rows::refusal_of(refused, updates::update_line)?;
        let new_rows: Vec<map_plan::MapPlanRow> = built
            .iter()
            .filter_map(|u| match u {
                map_plan::MapPlanUpdate::Change(row) | map_plan::MapPlanUpdate::Add(row) => {
                    Some(row.clone())
                }
                map_plan::MapPlanUpdate::Withdraw(_) | map_plan::MapPlanUpdate::Notes(_) => None,
            })
            .collect();
        let mut counts = Self::kinds(&new_rows);
        built.push(map_plan::MapPlanUpdate::Notes(notes));
        let (changed, added, withdrawn) = updates::counts(&checked);
        counts.insert("changeUpdates", changed);
        counts.insert("addUpdates", added);
        counts.insert("withdrawUpdates", withdrawn);
        let silent = comment.is_none();
        counts.insert("silentUpdates", usize::from(silent));
        let (app, origin) = (self.app.clone(), self.origin.clone());
        let proposal = crate::project_scope::context::spawn_blocking(move || {
            map_plan::update_map_plan_proposal(&app, &origin, built, comment)
        })
        .await
        .join_logged(&crate::logging::Unpublished, "propose_plan_changes::update")
        .map_err(|_| not_recorded())?
        .map_err(|e| updates::update_refusal(&e).unwrap_or_else(|| record_refusal(&e)))?;
        // PPT-FR-ZMBA, PPT-FR-IRFE: set only after the update landed. The
        // first call of a turn makes its proposal the card, and a later call
        // adds its counts.
        if silent {
            self.card.add(changed, added, withdrawn);
        } else {
            self.card.set(&proposal.id);
        }
        let output = ProposePlanChangesOutput::Updated { updated: true, changed, added, withdrawn };
        Ok((output, counts))
    }
}

impl<R: tauri::Runtime> rig::tool::PortableTool for ProposePlanChangesTool<R>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    const NAME: &'static str = NAME;

    type Args = ProposePlanChangesArgs;
    type Output = ProposePlanChangesOutput;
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
    ) -> impl std::future::Future<Output = Result<Self::Output, Self::Error>> + Send {
        self.run(arguments)
    }
}

#[cfg(test)]
mod tests;
