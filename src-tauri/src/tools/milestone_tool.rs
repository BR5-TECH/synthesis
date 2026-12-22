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
/// MLT-FR-MHVS: the most items of one milestone, the most items one call
/// holds, and the most IDs one item addresses.
pub const MAX_ITEMS: usize = 12;
pub const MAX_CALL_ITEMS: usize = 60;
pub const MAX_ADDRESSES: usize = 8;
/// MLT-FR-VJPU: the longest title, and the longest `now` line and
/// `plan_change`, in characters.
pub const MAX_TITLE_CHARS: usize = 120;
pub const MAX_NOW_CHARS: usize = 300;
/// MLT-FR-QXAY: the `event` and the `schema` of a snapshot.
pub const SNAPSHOT_EVENT: &str = "milestones";
pub const SNAPSHOT_SCHEMA: u32 = 2;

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

/// MLT-FR-MHVS, MLT-FR-UCJC: one item of a milestone of the state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub title: String,
    pub status: MilestoneStatus,
    pub since: String,
    pub addresses: Vec<String>,
}

/// MLT-FR-WKVE: one milestone of the state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Milestone {
    pub title: String,
    pub status: MilestoneStatus,
    pub since: String,
    /// MLT-FR-VPVS: a milestone of a schema 1 snapshot names none.
    #[serde(default)]
    pub items: Vec<Item>,
}

/// MLT-FR-TARN: the milestone state of one launch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MilestoneState {
    /// MLT-FR-UIQI: 0 before the first change.
    pub revision: u32,
    /// MLT-FR-QJWS: why the outline of this revision differs from the last.
    pub plan_change: Option<String>,
    pub milestones: Vec<Milestone>,
    pub now: Option<String>,
}

/// MLT-FR-QXAY: a snapshot as it is written. The field order is the contract's.
#[derive(Serialize)]
struct SnapshotLine<'a> {
    event: &'a str,
    schema: u32,
    revision: u32,
    plan_change: &'a Option<String>,
    milestones: &'a [Milestone],
    now: &'a Option<String>,
}

/// MLT-FR-QXAY: the snapshot of a state, as one compact JSON line with the
/// fields in the order of the contract.
pub fn snapshot_of(state: &MilestoneState) -> String {
    let line = SnapshotLine {
        event: SNAPSHOT_EVENT,
        schema: SNAPSHOT_SCHEMA,
        revision: state.revision,
        plan_change: &state.plan_change,
        milestones: &state.milestones,
        now: &state.now,
    };
    // A struct of strings and integers always serializes.
    serde_json::to_string(&line).unwrap_or_default()
}

/// GXD-FR-XEFV, MLT-FR-VPVS: a snapshot of schema 1 or 2 read back as a state,
/// or `None` where the text is not one.
pub fn state_of_snapshot(summary: &str) -> Option<MilestoneState> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Snapshot {
        event: String,
        #[serde(default)]
        schema: Option<u32>,
        #[serde(default)]
        revision: u32,
        #[serde(default)]
        plan_change: Option<String>,
        milestones: Vec<Milestone>,
        now: Option<String>,
    }
    let snapshot: Snapshot = serde_json::from_str(summary).ok()?;
    let known = snapshot.event == SNAPSHOT_EVENT
        && snapshot.schema.is_none_or(|schema| schema <= SNAPSHOT_SCHEMA);
    known.then_some(MilestoneState {
        revision: snapshot.revision,
        plan_change: snapshot.plan_change,
        milestones: snapshot.milestones,
        now: snapshot.now,
    })
}

/// MLT-FR-VJPU: a title, a `now` line, or a `plan_change`, trimmed and with each run of white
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
objects with a `title` (at most {MAX_TITLE_CHARS} characters), a `status` (pending, in_progress, \
done, or skipped), and optionally `items`, and optionally a `now` line and a `plan_change` of at \
most {MAX_NOW_CHARS} characters. An item has a `title`, a `status`, and optionally `addresses`."
    )
}

/// One item of an update, before it has a time.
struct ItemUpdate {
    title: String,
    status: MilestoneStatus,
    addresses: Vec<String>,
}

/// One milestone of an update, before it has a time.
struct MilestoneUpdate {
    title: String,
    status: MilestoneStatus,
    items: Vec<ItemUpdate>,
}

/// What one accepted call gives.
struct Update {
    milestones: Vec<MilestoneUpdate>,
    now: Option<String>,
    plan_change: Option<String>,
}

impl Update {
    /// MLT-FR-JMXC: whether the state holds the same titles, statuses,
    /// `addresses`, and `now`. `plan_change` is not compared.
    fn equals(&self, state: &MilestoneState) -> bool {
        state.now == self.now
            && state.milestones.len() == self.milestones.len()
            && state.milestones.iter().zip(&self.milestones).all(|(old, new)| {
                old.title == new.title
                    && old.status == new.status
                    && old.items.len() == new.items.len()
                    && old.items.iter().zip(&new.items).all(|(old, new)| {
                        old.title == new.title
                            && old.status == new.status
                            && old.addresses == new.addresses
                    })
            })
    }

    /// MLT-FR-UIQI: whether the ordered titles equal those of the state.
    fn has_outline_of(&self, state: &MilestoneState) -> bool {
        state.milestones.len() == self.milestones.len()
            && state.milestones.iter().zip(&self.milestones).all(|(old, new)| {
                old.title == new.title
                    && old.items.iter().map(|i| &i.title).eq(new.items.iter().map(|i| &i.title))
            })
    }

    fn item_count(&self) -> usize {
        self.milestones.iter().map(|m| m.items.len()).sum()
    }

    /// The state this update makes of `old` at `at`.
    fn applied(self, old: &MilestoneState, at: &str) -> MilestoneState {
        // MLT-FR-UIQI, MLT-FR-QJWS: the first change makes revision 1, which
        // changes no outline that the author saw, so it keeps no reason.
        let raised = old.revision > 0 && !self.has_outline_of(old);
        let revision = if raised { old.revision + 1 } else { old.revision.max(1) };
        let plan_change = self.plan_change.filter(|_| raised);
        let milestones = self
            .milestones
            .into_iter()
            .map(|new| {
                // MLT-FR-WKVE: a title and a status that stay keep their time.
                let since = old
                    .milestones
                    .iter()
                    .find(|m| m.title == new.title && m.status == new.status)
                    .map_or(at, |m| m.since.as_str())
                    .to_string();
                let items = new
                    .items
                    .into_iter()
                    .map(|item| {
                        // MLT-FR-UCJC: the same rule, inside the same milestone.
                        let since = old
                            .milestones
                            .iter()
                            .filter(|m| m.title == new.title)
                            .flat_map(|m| &m.items)
                            .find(|i| i.title == item.title && i.status == item.status)
                            .map_or(at, |i| i.since.as_str())
                            .to_string();
                        Item {
                            title: item.title,
                            status: item.status,
                            since,
                            addresses: item.addresses,
                        }
                    })
                    .collect();
                Milestone { title: new.title, status: new.status, since, items }
            })
            .collect();
        MilestoneState { revision, plan_change, milestones, now: self.now }
    }
}

/// The object at `field`, with no key outside `known`.
fn object_of<'a>(
    value: &'a Value,
    field: &str,
    known: &[&str],
    what: &str,
) -> Result<&'a Map<String, Value>, String> {
    let Some(object) = value.as_object() else {
        return Err(invalid(field, "must be an object"));
    };
    if let Some(unknown) = object.keys().find(|k| !known.contains(&k.as_str())) {
        return Err(invalid(&format!("{field}.{unknown}"), &format!("is not a field of {what}")));
    }
    Ok(object)
}

/// MLT-FR-VJPU, MLT-FR-WCYX: the title and the status of a milestone or item.
fn title_and_status(
    object: &Map<String, Value>,
    field: &str,
) -> Result<(String, MilestoneStatus), String> {
    let Some(title) = object.get("title").and_then(Value::as_str) else {
        return Err(invalid(&format!("{field}.title"), "must be a string"));
    };
    let title = normalized(title, MAX_TITLE_CHARS)
        .map_err(|rule| invalid(&format!("{field}.title"), &rule))?;
    let Some(status) =
        object.get("status").and_then(Value::as_str).and_then(MilestoneStatus::parse)
    else {
        return Err(invalid(
            &format!("{field}.status"),
            "must be one of pending, in_progress, done, skipped",
        ));
    };
    Ok((title, status))
}

/// The list at `field`: empty where it is absent or `null`.
fn optional_list<'a>(
    object: &'a Map<String, Value>,
    key: &str,
    field: &str,
    limit: usize,
    what: &str,
) -> Result<&'a [Value], String> {
    let list = match object.get(key) {
        None | Some(Value::Null) => return Ok(&[]),
        Some(Value::Array(list)) => list,
        Some(_) => return Err(invalid(field, "must be a list")),
    };
    if list.len() > limit {
        return Err(invalid(field, &format!("must hold at most {limit} {what}")));
    }
    Ok(list)
}

/// MLT-FR-MHVS, MLT-FR-VUBS: the IDs an item addresses.
fn read_addresses(
    item: &Map<String, Value>,
    field: &str,
    addressable: &[String],
) -> Result<Vec<String>, String> {
    let field = format!("{field}.addresses");
    let mut addresses: Vec<String> = Vec::new();
    for entry in optional_list(item, "addresses", &field, MAX_ADDRESSES, "IDs")? {
        let Some(id) = entry.as_str() else {
            return Err(invalid(&field, "must hold strings"));
        };
        if !addressable.iter().any(|known| known == id) {
            let rule = if addressable.is_empty() {
                format!("names {id:?}, and this turn has no open finding and no conflict to name")
            } else {
                format!("names {id:?}, which is not one of {}", addressable.join(", "))
            };
            return Err(invalid(&field, &rule));
        }
        if addresses.iter().any(|known| known == id) {
            return Err(invalid(&field, &format!("names {id:?} twice")));
        }
        addresses.push(id.to_string());
    }
    Ok(addresses)
}

/// MLT-FR-VJPU: an optional line of the call: none where it is absent, `null`,
/// or blank.
fn optional_line(object: &Map<String, Value>, field: &str) -> Result<Option<String>, String> {
    match object.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.trim().is_empty() => Ok(None),
        Some(Value::String(text)) => {
            normalized(text, MAX_NOW_CHARS).map(Some).map_err(|rule| invalid(field, &rule))
        }
        Some(_) => Err(invalid(field, "must be a string or null")),
    }
}

/// MLT-FR-WCYX, MLT-FR-MHVS, MLT-FR-VUBS, MLT-FR-VJPU, MLT-FR-ZTGY: the
/// arguments of `update_milestones`.
fn read_update(arguments: &Value, addressable: &[String]) -> Result<Update, String> {
    let Some(object) = arguments.as_object() else {
        return Err(invalid("arguments", "must be an object"));
    };
    if let Some(unknown) =
        object.keys().find(|k| !["milestones", "now", "plan_change"].contains(&k.as_str()))
    {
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
    let mut milestones = Vec::with_capacity(list.len());
    let mut count = 0;
    for (at, value) in list.iter().enumerate() {
        let field = format!("milestones[{at}]");
        let milestone = object_of(value, &field, &["title", "status", "items"], "a milestone")?;
        let (title, status) = title_and_status(milestone, &field)?;
        let mut items = Vec::new();
        let items_field = format!("{field}.items");
        for (at, value) in
            optional_list(milestone, "items", &items_field, MAX_ITEMS, "items")?.iter().enumerate()
        {
            let field = format!("{items_field}[{at}]");
            let item = object_of(value, &field, &["title", "status", "addresses"], "an item")?;
            let (title, status) = title_and_status(item, &field)?;
            let addresses = read_addresses(item, &field, addressable)?;
            items.push(ItemUpdate { title, status, addresses });
        }
        count += items.len();
        if count > MAX_CALL_ITEMS {
            return Err(invalid(
                &items_field,
                &format!("bring the call over {MAX_CALL_ITEMS} items in all"),
            ));
        }
        milestones.push(MilestoneUpdate { title, status, items });
    }
    Ok(Update {
        milestones,
        now: optional_line(object, "now")?,
        plan_change: optional_line(object, "plan_change")?,
    })
}

/// MLT-FR-TARN: the milestone tools of one launch, bound to its state.
pub struct MilestoneTools {
    state: Mutex<MilestoneState>,
    /// EAC-FR-ZNBD: the snapshots not yet delivered, in the order of the calls.
    pending: Mutex<VecDeque<String>>,
    /// MLT-FR-VUBS, EAC-FR-SJWU: the IDs an item may name.
    addressable: Vec<String>,
    clock: fn() -> String,
}

impl MilestoneTools {
    /// EAC-FR-MGZO, EAC-FR-SJWU: the tools of a launch, starting from its seed
    /// and bound to its addressable IDs.
    pub fn new(seed: Option<MilestoneState>, addressable: Vec<String>) -> Self {
        Self::with_clock(seed, addressable, crate::notes::now_rfc3339)
    }

    pub fn with_clock(
        seed: Option<MilestoneState>,
        addressable: Vec<String>,
        clock: fn() -> String,
    ) -> Self {
        Self {
            state: Mutex::new(seed.unwrap_or_default()),
            pending: Mutex::new(VecDeque::new()),
            addressable,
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

    /// MLT-FR-OGQX, MLT-FR-WKVE, MLT-FR-UIQI, MLT-FR-JMXC, MLT-FR-XXMM: one
    /// update.
    fn update(&self, arguments: &Value) -> ToolAnswer {
        let update = match read_update(arguments, &self.addressable) {
            Ok(read) => read,
            Err(message) => {
                log_call(None);
                return ToolAnswer::Refused(message);
            }
        };
        let (milestones, items) = (update.milestones.len(), update.item_count());
        let mut state = lock(&self.state);
        let changed = !update.equals(&state);
        if changed {
            *state = update.applied(&state, &(self.clock)());
            lock(&self.pending).push_back(snapshot_of(&state));
        }
        log_call(Some((milestones, items, state.revision)));
        ToolAnswer::Data(answer_of(&state, Some(changed)))
    }
}

/// MLT-FR-TOBK: one record of an update call: whether it was accepted, the
/// numbers of milestones and of items, and the revision. No title, no `now`
/// line, no `plan_change`, and no ID.
fn log_call(accepted: Option<(usize, usize, u32)>) {
    crate::logging::log_debug(
        &crate::logging::Unpublished,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Ai, crate::logging::Domain::Backend],
        "milestone tool call",
        crate::log_fields! {
            "tool" => UPDATE_TOOL,
            "accepted" => accepted.is_some(),
            "milestones" => accepted.map(|(milestones, _, _)| milestones),
            "items" => accepted.map(|(_, items, _)| items),
            "revision" => accepted.map(|(_, _, revision)| revision),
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
    let mut value = json!({
        "revision": state.revision,
        "plan_change": state.plan_change,
        "milestones": state.milestones,
        "now": state.now,
    });
    if let (Some(changed), Some(object)) = (changed, value.as_object_mut()) {
        object.insert("changed".into(), Value::Bool(changed));
    }
    value
}

/// MLT contract surface: the description of `update_milestones`.
const UPDATE_DESCRIPTION: &str = "Show the author where your turn stands. Give the whole milestone list each time, in plan order, with the status of each milestone, and a short `now` line that says what you do at this moment. Call it when you have a first plan, each time a milestone starts or ends, each time the plan changes, and at least every few minutes with a new `now` line. A call replaces the list that was shown before, so you can add, remove, rename, split, or skip milestones at any time. Give a milestone `items` when it has steps that you can name, and do not give one item that repeats the milestone. In `addresses` of an item, name the IDs of `input.open_findings` and of `input.merge.conflicts` that the item settles. When you change the outline, say why in `plan_change`, in one sentence. The list is for display only and changes nothing about the run.";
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
        let status = json!({
            "type": "string",
            "enum": ["pending", "in_progress", "done", "skipped"]
        });
        let item = json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["title", "status"],
            "properties": {
                "title": { "type": "string", "maxLength": MAX_TITLE_CHARS },
                "status": status,
                "addresses": {
                    "type": "array",
                    "maxItems": MAX_ADDRESSES,
                    "items": { "type": "string" }
                }
            }
        });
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
                                    "status": status,
                                    "items": {
                                        "type": "array",
                                        "maxItems": MAX_ITEMS,
                                        "items": item
                                    }
                                }
                            }
                        },
                        "now": { "type": ["string", "null"], "maxLength": MAX_NOW_CHARS },
                        "plan_change": { "type": ["string", "null"], "maxLength": MAX_NOW_CHARS }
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
