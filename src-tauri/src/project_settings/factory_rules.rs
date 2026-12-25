//! The parts of the Factory settings that state a rule or a choice of the
//! author for one item: the merge rule (`FMR-factory-merge-rule.md`), the
//! shelf (`FOR-factory-orchestrator.md` FOR-FR-YVJQ), and the focus
//! (`FBR-factory-brief.md`). `factory_settings` holds the record that they are
//! a part of, and calls the readers and the writers here (PSS-FR-MOQI,
//! PSS-FR-IAOY).

use serde::{Deserialize, Serialize};

const ITEM_ID_KEY: &str = "itemId";
const FEATURE_ID_KEY: &str = "featureId";
const RULE_KEY: &str = "rule";
const NOTE_KEY: &str = "note";
const UNTIL_KEY: &str = "until";
const AT_KEY: &str = "at";
const TEXT_KEY: &str = "text";
const ITEM_IDS_KEY: &str = "itemIds";

/// FBR-FR-BJEJ: the longest focus, in characters.
pub const MAX_FOCUS_CHARS: usize = 500;
/// FBR-FR-BJEJ: the most plan items that a focus names.
pub const MAX_FOCUS_ITEMS: usize = 10;
/// FOR-FR-YVJQ: the longest note of a shelf entry, in characters.
pub const MAX_SHELF_NOTE_CHARS: usize = 200;

/// FMR-FR-LXII: the merge rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeRule {
    #[default]
    Ask,
    WhenGreen,
}

impl MergeRule {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "ask" => Some(Self::Ask),
            "when_green" => Some(Self::WhenGreen),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::WhenGreen => "when_green",
        }
    }
}

/// FMR-FR-LXII: the merge rule of one feature.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureMergeRule {
    pub item_id: String,
    pub rule: MergeRule,
}

/// FOR contract surface `ShelfTarget`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum ShelfTarget {
    Item { item_id: String },
    HldFeature { feature_id: String },
}

impl ShelfTarget {
    pub fn id(&self) -> &str {
        match self {
            Self::Item { item_id } => item_id,
            Self::HldFeature { feature_id } => feature_id,
        }
    }
}

/// FOR contract surface `ShelfEntry`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfEntry {
    pub target: ShelfTarget,
    #[serde(default)]
    pub note: Option<String>,
    /// `YYYY-MM-DD`: the day to look at the entry again.
    #[serde(default)]
    pub until: Option<String>,
    pub at: String,
}

/// FBR-FR-BJEJ: the short-term goals of the project in the words of the author.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Focus {
    pub text: String,
    #[serde(default)]
    pub item_ids: Vec<String>,
}

/// PSS-FR-YIKN: whether `text` is a calendar date `YYYY-MM-DD`.
pub fn date_ok(text: &str) -> bool {
    crate::flow_validation::is_calendar_date(text)
}

/// FBR-FR-BJEJ: whether the focus is within its limits.
pub fn focus_ok(focus: &Focus) -> bool {
    !focus.text.trim().is_empty()
        && focus.text.chars().count() <= MAX_FOCUS_CHARS
        && focus.item_ids.len() <= MAX_FOCUS_ITEMS
}

fn text(value: Option<&toml::Value>) -> Option<&str> {
    value.and_then(toml::Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn tables(value: Option<&toml::Value>) -> impl Iterator<Item = &toml::Table> {
    value.and_then(toml::Value::as_array).into_iter().flatten().filter_map(toml::Value::as_table)
}

fn string(s: &str) -> toml::Value {
    toml::Value::String(s.to_string())
}

pub(super) fn read_rule(value: Option<&toml::Value>) -> MergeRule {
    text(value).and_then(MergeRule::parse).unwrap_or_default()
}

/// PSS-FR-IAOY: an entry with no id or no rule, and a second one of the same
/// feature, are dropped.
pub(super) fn read_feature_rules(value: Option<&toml::Value>) -> Vec<FeatureMergeRule> {
    let mut out: Vec<FeatureMergeRule> = Vec::new();
    for entry in tables(value) {
        let rule = text(entry.get(RULE_KEY)).and_then(MergeRule::parse);
        let (Some(item_id), Some(rule)) = (text(entry.get(ITEM_ID_KEY)), rule) else { continue };
        if !out.iter().any(|r| r.item_id == item_id) {
            out.push(FeatureMergeRule { item_id: item_id.to_string(), rule });
        }
    }
    out
}

/// PSS-FR-IAOY: an entry that names nothing, and a second one of the same
/// target, are dropped. A date that is no date reads as none, so the item
/// stays on the shelf.
pub(super) fn read_shelf(value: Option<&toml::Value>) -> Vec<ShelfEntry> {
    let mut out: Vec<ShelfEntry> = Vec::new();
    for entry in tables(value) {
        let target = match (text(entry.get(ITEM_ID_KEY)), text(entry.get(FEATURE_ID_KEY))) {
            (Some(id), None) => ShelfTarget::Item { item_id: id.to_string() },
            (None, Some(id)) => ShelfTarget::HldFeature { feature_id: id.to_string() },
            _ => continue,
        };
        if out.iter().any(|e| e.target == target) {
            continue;
        }
        out.push(ShelfEntry {
            target,
            note: text(entry.get(NOTE_KEY)).map(str::to_string),
            until: text(entry.get(UNTIL_KEY)).filter(|d| date_ok(d)).map(str::to_string),
            at: text(entry.get(AT_KEY)).unwrap_or_default().to_string(),
        });
    }
    out
}

/// PSS-FR-IAOY: a focus that is over a limit reads as unset.
pub(super) fn read_focus(value: Option<&toml::Value>) -> Option<Focus> {
    let table = value?.as_table()?;
    let item_ids = table
        .get(ITEM_IDS_KEY)
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    let focus = Focus { text: text(table.get(TEXT_KEY))?.to_string(), item_ids };
    focus_ok(&focus).then_some(focus)
}

pub(super) fn feature_rules_value(rules: &[FeatureMergeRule]) -> toml::Value {
    let row = |r: &FeatureMergeRule| {
        let mut row = toml::Table::new();
        row.insert(ITEM_ID_KEY.into(), string(&r.item_id));
        row.insert(RULE_KEY.into(), string(r.rule.as_str()));
        toml::Value::Table(row)
    };
    toml::Value::Array(rules.iter().map(row).collect())
}

pub(super) fn shelf_value(shelf: &[ShelfEntry]) -> toml::Value {
    let row = |entry: &ShelfEntry| {
        let mut row = toml::Table::new();
        let key = match &entry.target {
            ShelfTarget::Item { .. } => ITEM_ID_KEY,
            ShelfTarget::HldFeature { .. } => FEATURE_ID_KEY,
        };
        row.insert(key.into(), string(entry.target.id()));
        for (key, value) in [(NOTE_KEY, &entry.note), (UNTIL_KEY, &entry.until)] {
            if let Some(value) = value {
                row.insert(key.into(), string(value));
            }
        }
        row.insert(AT_KEY.into(), string(&entry.at));
        toml::Value::Table(row)
    };
    toml::Value::Array(shelf.iter().map(row).collect())
}

pub(super) fn focus_value(focus: &Focus) -> toml::Value {
    let mut table = toml::Table::new();
    table.insert(TEXT_KEY.into(), string(focus.text.trim()));
    table.insert(
        ITEM_IDS_KEY.into(),
        toml::Value::Array(focus.item_ids.iter().map(|id| string(id)).collect()),
    );
    toml::Value::Table(table)
}
