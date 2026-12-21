//! The milestone tool (`specifications/tools/MLT-milestone-tool.md`).
//!
//! A served tool (TLC-FR-OEYJ): the application serves it over the agent MCP
//! endpoint to the agentic CLI of one launch. Each `update_milestones` call
//! gives the whole list, so the state of a launch is always the last list the
//! agent gave. A state change is queued as one milestone snapshot, which the
//! executor delivers as a `milestone` activity (EAC-FR-ZNBD).

use std::collections::VecDeque;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::agent_mcp::{ServedTools, ToolAnswer, ToolCall};

/// MLT-FR-VEYF: the two tool names.
pub const UPDATE_TOOL: &str = "update_milestones";
pub const READ_TOOL: &str = "read_milestones";
/// MLT-FR-WCYX: the most milestones one call holds.
pub const MAX_MILESTONES: usize = 30;
/// MLT-FR-VJPU: the longest title and the longest `now` line, in characters.
pub const MAX_TITLE_CHARS: usize = 120;
pub const MAX_NOW_CHARS: usize = 300;
/// MLT-FR-QXAY: the `event` of a snapshot.
pub const SNAPSHOT_EVENT: &str = "milestones";

/// MLT-FR-WCYX: the status of one milestone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MilestoneStatus {
    Pending,
    InProgress,
    Done,
    Skipped,
}

impl MilestoneStatus {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "pending" => Some(Self::Pending),
            "in_progress" => Some(Self::InProgress),
            "done" => Some(Self::Done),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }
}

/// MLT-FR-WKVE: one milestone of the state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Milestone {
    pub title: String,
    pub status: MilestoneStatus,
    pub since: String,
}

/// MLT-FR-TARN: the milestone state of one launch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MilestoneState {
    pub milestones: Vec<Milestone>,
    pub now: Option<String>,
}

/// MLT-FR-QXAY: the snapshot of a state, as one compact JSON line with the
/// fields in the order of the contract.
pub fn snapshot_of(state: &MilestoneState) -> String {
    let milestones: Vec<Value> = state
        .milestones
        .iter()
        .map(|m| json!({ "title": m.title, "status": m.status, "since": m.since }))
        .collect();
    let mut object = Map::new();
    object.insert("event".into(), Value::String(SNAPSHOT_EVENT.into()));
    object.insert("milestones".into(), Value::Array(milestones));
    object.insert("now".into(), state.now.clone().map_or(Value::Null, Value::String));
    Value::Object(object).to_string()
}

/// GXD-FR-XEFV: a snapshot read back as a state, or `None` where the text is
/// not one.
pub fn state_of_snapshot(summary: &str) -> Option<MilestoneState> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Snapshot {
        event: String,
        milestones: Vec<Milestone>,
        now: Option<String>,
    }
    let snapshot: Snapshot = serde_json::from_str(summary).ok()?;
    (snapshot.event == SNAPSHOT_EVENT)
        .then_some(MilestoneState { milestones: snapshot.milestones, now: snapshot.now })
}

/// MLT-FR-VJPU: a title or a `now` line, trimmed and with each run of white
/// space collapsed, or the rule it breaks.
fn normalized(raw: &str, limit: usize) -> Result<String, String> {
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err("is blank".into());
    }
    if text.chars().count() > limit {
        return Err(format!("has more than {limit} characters"));
    }
    if text.chars().any(char::is_control) {
        return Err("holds a control character".into());
    }
    Ok(text)
}

/// MLT-FR-ZTGY: the refusal of one call, naming the field and the rule.
fn invalid(field: &str, rule: &str) -> String {
    format!(
        "Invalid arguments: `{field}` {rule}. Give `milestones` as a list of 1 to {MAX_MILESTONES} \
objects with a `title` (at most {MAX_TITLE_CHARS} characters) and a `status` (pending, \
in_progress, done, or skipped), and optionally a `now` line of at most {MAX_NOW_CHARS} characters."
    )
}

/// The titles and statuses of one update, in order, and its `now` line.
type Update = (Vec<(String, MilestoneStatus)>, Option<String>);

/// MLT-FR-WCYX, MLT-FR-VJPU, MLT-FR-ZTGY: the arguments of `update_milestones`
/// read as titles, statuses, and a `now` line.
fn read_update(arguments: &Value) -> Result<Update, String> {
    let Some(object) = arguments.as_object() else {
        return Err(invalid("arguments", "must be an object"));
    };
    if let Some(unknown) = object.keys().find(|k| *k != "milestones" && *k != "now") {
        return Err(invalid(unknown, "is not a field of this tool"));
    }
    let Some(list) = object.get("milestones") else {
        return Err(invalid("milestones", "is missing"));
    };
    let Some(list) = list.as_array() else {
        return Err(invalid("milestones", "must be a list"));
    };
    if list.is_empty() || list.len() > MAX_MILESTONES {
        return Err(invalid("milestones", &format!("must hold 1 to {MAX_MILESTONES} milestones")));
    }
    let mut items = Vec::with_capacity(list.len());
    for (at, item) in list.iter().enumerate() {
        let field = format!("milestones[{at}]");
        let Some(item) = item.as_object() else {
            return Err(invalid(&field, "must be an object"));
        };
        if let Some(unknown) = item.keys().find(|k| *k != "title" && *k != "status") {
            return Err(invalid(&format!("{field}.{unknown}"), "is not a field of a milestone"));
        }
        let Some(title) = item.get("title").and_then(Value::as_str) else {
            return Err(invalid(&format!("{field}.title"), "must be a string"));
        };
        let title = normalized(title, MAX_TITLE_CHARS)
            .map_err(|rule| invalid(&format!("{field}.title"), &rule))?;
        let Some(status) =
            item.get("status").and_then(Value::as_str).and_then(MilestoneStatus::parse)
        else {
            return Err(invalid(
                &format!("{field}.status"),
                "must be one of pending, in_progress, done, skipped",
            ));
        };
        items.push((title, status));
    }
    let now = match object.get("now") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if text.trim().is_empty() => None,
        Some(Value::String(text)) => {
            Some(normalized(text, MAX_NOW_CHARS).map_err(|rule| invalid("now", &rule))?)
        }
        Some(_) => return Err(invalid("now", "must be a string or null")),
    };
    Ok((items, now))
}

/// MLT-FR-TARN: the milestone tools of one launch, bound to its state.
pub struct MilestoneTools {
    state: Mutex<MilestoneState>,
    /// EAC-FR-ZNBD: the snapshots not yet delivered, in the order of the calls.
    pending: Mutex<VecDeque<String>>,
    clock: fn() -> String,
}

impl MilestoneTools {
    /// EAC-FR-MGZO: the tools of a launch, starting from its seed.
    pub fn new(seed: Option<MilestoneState>) -> Self {
        Self::with_clock(seed, crate::notes::now_rfc3339)
    }

    pub fn with_clock(seed: Option<MilestoneState>, clock: fn() -> String) -> Self {
        Self {
            state: Mutex::new(seed.unwrap_or_default()),
            pending: Mutex::new(VecDeque::new()),
            clock,
        }
    }

    /// EAC-FR-ZNBD / EAC-FR-RGWY: the snapshots queued since the last take.
    pub fn take_snapshots(&self) -> Vec<String> {
        lock(&self.pending).drain(..).collect()
    }

    /// The state as it stands.
    pub fn state(&self) -> MilestoneState {
        lock(&self.state).clone()
    }

    /// MLT-FR-OGQX, MLT-FR-WKVE, MLT-FR-JMXC, MLT-FR-XXMM: one update.
    fn update(&self, arguments: &Value) -> ToolAnswer {
        let (items, now) = match read_update(arguments) {
            Ok(read) => read,
            Err(message) => {
                log_call(false, None);
                return ToolAnswer::Refused(message);
            }
        };
        log_call(true, Some(items.len()));
        let mut state = lock(&self.state);
        let unchanged = state.now == now
            && state.milestones.len() == items.len()
            && state
                .milestones
                .iter()
                .zip(&items)
                .all(|(old, (title, status))| old.title == *title && old.status == *status);
        if unchanged {
            return ToolAnswer::Data(answer_of(&state, Some(false)));
        }
        let at = (self.clock)();
        let milestones = items
            .into_iter()
            .map(|(title, status)| {
                let since = state
                    .milestones
                    .iter()
                    .find(|old| old.title == title && old.status == status)
                    .map_or_else(|| at.clone(), |old| old.since.clone());
                Milestone { title, status, since }
            })
            .collect();
        *state = MilestoneState { milestones, now };
        lock(&self.pending).push_back(snapshot_of(&state));
        ToolAnswer::Data(answer_of(&state, Some(true)))
    }
}

/// MLT-FR-TOBK: one record of an update call: whether it was accepted and the
/// number of milestones. No title and no `now` line.
fn log_call(accepted: bool, milestones: Option<usize>) {
    crate::logging::log_debug(
        &crate::logging::Unpublished,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Ai, crate::logging::Domain::Backend],
        "milestone tool call",
        crate::log_fields! {
            "tool" => UPDATE_TOOL,
            "accepted" => accepted,
            "milestones" => milestones,
        },
    );
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(held) => held,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// MLT-FR-NDQH: the `MilestoneState` answer.
fn answer_of(state: &MilestoneState, changed: Option<bool>) -> Value {
    let mut value = json!({ "milestones": state.milestones, "now": state.now });
    if let (Some(changed), Some(object)) = (changed, value.as_object_mut()) {
        object.insert("changed".into(), Value::Bool(changed));
    }
    value
}

/// MLT contract surface: the description of `update_milestones`.
const UPDATE_DESCRIPTION: &str = "Show the author where your turn stands. Give the whole milestone list each time, in plan order, with the status of each milestone, and a short `now` line that says what you do at this moment. Call it when you have a first plan, each time a milestone starts or ends, each time the plan changes, and at least every few minutes with a new `now` line. A call replaces the list that was shown before, so you can add, remove, rename, split, or skip milestones at any time. The list is for display only and changes nothing about the run.";
/// MLT contract surface: the description of `read_milestones`.
const READ_DESCRIPTION: &str = "Read the milestone list that the author sees now for this turn, as you or an earlier call of this turn last gave it. Use it when you continue a turn, then keep the list current with `update_milestones`.";

impl MilestoneTools {
    /// MLT-FR-FTBN, MLT-FR-QBJD: one call, answered at once. `None` where no
    /// milestone tool has that name.
    pub fn answer(&self, name: &str, arguments: Value) -> Option<ToolAnswer> {
        match name {
            UPDATE_TOOL => Some(self.update(&arguments)),
            READ_TOOL => Some(ToolAnswer::Data(answer_of(&lock(&self.state), None))),
            _ => None,
        }
    }
}

impl ServedTools for MilestoneTools {
    /// MLT-FR-VEYF: fixed names, descriptions, and schemas.
    fn definitions(&self) -> Vec<Value> {
        vec![
            json!({
                "name": UPDATE_TOOL,
                "description": UPDATE_DESCRIPTION,
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["milestones"],
                    "properties": {
                        "milestones": {
                            "type": "array",
                            "minItems": 1,
                            "maxItems": MAX_MILESTONES,
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["title", "status"],
                                "properties": {
                                    "title": { "type": "string", "maxLength": MAX_TITLE_CHARS },
                                    "status": {
                                        "type": "string",
                                        "enum": ["pending", "in_progress", "done", "skipped"]
                                    }
                                }
                            }
                        },
                        "now": { "type": ["string", "null"], "maxLength": MAX_NOW_CHARS }
                    }
                }
            }),
            json!({
                "name": READ_TOOL,
                "description": READ_DESCRIPTION,
                "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} }
            }),
        ]
    }

    /// MLT-FR-FTBN, MLT-FR-QBJD: one call. No call fails the turn.
    fn call(&self, name: &str, arguments: Value) -> Option<ToolCall> {
        self.answer(name, arguments).map(ToolCall::Ready)
    }
}

#[cfg(test)]
mod tests;
