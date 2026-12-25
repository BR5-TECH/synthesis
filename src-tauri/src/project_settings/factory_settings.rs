//! The Factory settings (PSS-FR-MOQI, PSS-FR-YIKN, PSS-FR-GIIE, PSS-FR-IAOY,
//! PSS-FR-PSOP).
//!
//! The settings are project-public, because the whole team works to one HLD,
//! one autonomy level, and one set of limits. They live in the `factory` table
//! of `project.toml`, so a write of this table carries every other section
//! through unchanged, and a write of another section carries this one through
//! (PSS-FR-PSOP).
//!
//! A read repairs: a value that is not valid reads as its default, and an entry
//! of a list that is not valid is dropped (PSS-FR-IAOY). A write refuses: a
//! record with a value that is not valid is refused whole and writes nothing
//! (PSS-FR-YIKN). No function here is a Tauri command; `FOR-factory-orchestrator.md`
//! and `SPL-spend-and-limits.md` reach them in-process.

use serde::{Deserialize, Serialize};

use crate::flow_validation::field_rules::footprint_entry_ok;

pub use super::factory_rules::{
    date_ok, focus_ok, FeatureMergeRule, Focus, MergeRule, ShelfEntry, ShelfTarget,
    MAX_FOCUS_ITEMS, MAX_SHELF_NOTE_CHARS,
};
use super::factory_rules::{
    feature_rules_value, focus_value, read_feature_rules, read_focus, read_rule, read_shelf,
    shelf_value,
};
use super::{load_public, save_public};

/// PSS-FR-MOQI: the project-public table of the Factory settings.
const FACTORY_KEY: &str = "factory";
pub const AUTONOMY_KEY: &str = "autonomy";
pub const ITEM_AUTONOMY_KEY: &str = "itemAutonomy";
/// PSS-FR-FEPC: the key of the milestone levels that an older version wrote.
const OLD_MILESTONE_AUTONOMY_KEY: &str = "milestoneAutonomy";
pub const MERGE_RULE_KEY: &str = "mergeRule";
pub const FEATURE_MERGE_RULES_KEY: &str = "featureMergeRules";
pub const SHELF_KEY: &str = "shelf";
pub const FOCUS_KEY: &str = "focus";
pub const HLD_PATHS_KEY: &str = "hldPaths";
pub const COMPONENTS_KEY: &str = "components";
pub const ROLES_KEY: &str = "roles";
pub const LIMITS_KEY: &str = "limits";
pub const PROOF_OF_DELIVERY_KEY: &str = "proofOfDelivery";
pub const MAINTAINER_ACTS_KEY: &str = "maintainerActs";
const ITEM_ID_KEY: &str = "itemId";
const LEVEL_KEY: &str = "level";
const NAME_KEY: &str = "name";
const PATH_KEY: &str = "path";
const SCOPE_KEY: &str = "scope";
const KIND_KEY: &str = "kind";
const MONEY_KEY: &str = "money";
const TOKENS_KEY: &str = "tokens";

/// PSS-FR-YIKN: the refusal of a save with a value that is not valid.
pub const ERR_FACTORY_SETTINGS_INVALID: &str = "factory_settings_invalid";
/// SPL-FR-OPOU: a limit of a scope that takes no limit.
pub const ERR_LIMIT_SCOPE_UNSUPPORTED: &str = "limit_scope_unsupported";
/// SPL-FR-OPOU: a limit value that is not positive, or a limit with no value.
pub const ERR_LIMIT_INVALID: &str = "limit_invalid";

/// FOR-FR-SPOQ: the autonomy level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutonomyLevel {
    #[default]
    Step,
    Batch,
    NextGate,
}

impl AutonomyLevel {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "step" => Self::Step,
            "batch" => Self::Batch,
            "next_gate" => Self::NextGate,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Step => "step",
            Self::Batch => "batch",
            Self::NextGate => "next_gate",
        }
    }
}

/// FOR-FR-SPOQ: the own level of one plan item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemAutonomy {
    pub item_id: String,
    pub level: AutonomyLevel,
}

/// HLI-FR-OBQV: a named component and the project-relative path that holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub name: String,
    pub path: String,
}

/// FDS-FR-DIKX: the agent id of each role slot, or `None` for the default
/// agent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleSlots {
    #[serde(default)]
    pub planning: Option<String>,
    #[serde(default)]
    pub floor: Option<String>,
    #[serde(default)]
    pub reconcile: Option<String>,
    #[serde(default)]
    pub architecture: Option<String>,
}

impl RoleSlots {
    /// The four slots with their keys, in the order the table writes them.
    fn slots(&self) -> [(&'static str, &Option<String>); 4] {
        [
            ("planning", &self.planning),
            ("floor", &self.floor),
            ("reconcile", &self.reconcile),
            ("architecture", &self.architecture),
        ]
    }
}

/// SPL-FR-OPOU: the scope of a limit. A project scope takes no limit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum LimitScope {
    Milestone { item_id: String },
    Release { name: String },
}

/// PSS-FR-MOQI, SPL-FR-OPOU: the cost limit of one milestone or release, in
/// money, in tokens, or in both.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FactoryLimit {
    pub scope: LimitScope,
    #[serde(default)]
    pub money: Option<f64>,
    #[serde(default)]
    pub tokens: Option<u64>,
}

/// SPL-FR-OPOU: the refusal code of a limit that is not valid, or `None`.
pub fn limit_error(limit: &FactoryLimit) -> Option<&'static str> {
    let scope_ok = match &limit.scope {
        LimitScope::Milestone { item_id } => !item_id.trim().is_empty(),
        LimitScope::Release { name } => !name.trim().is_empty(),
    };
    if !scope_ok {
        return Some(ERR_LIMIT_SCOPE_UNSUPPORTED);
    }
    let money_ok = limit.money.is_none_or(|m| m.is_finite() && m > 0.0);
    let tokens_ok = limit.tokens.is_none_or(|t| t > 0);
    let some = limit.money.is_some() || limit.tokens.is_some();
    (!(money_ok && tokens_ok && some)).then_some(ERR_LIMIT_INVALID)
}

/// PSS contract surface `FactorySettingsRecord`: the `factory` table.
#[derive(Clone, Debug, PartialEq)]
pub struct FactorySettingsRecord {
    pub autonomy: AutonomyLevel,
    pub item_autonomy: Vec<ItemAutonomy>,
    /// FMR-FR-LXII: the merge rule of the project, and of each feature with its own.
    pub merge_rule: MergeRule,
    pub feature_merge_rules: Vec<FeatureMergeRule>,
    /// FOR-FR-YVJQ.
    pub shelf: Vec<ShelfEntry>,
    /// FBR-FR-BJEJ: `None` is unset.
    pub focus: Option<Focus>,
    /// HLI-FR-MNWL: `None` is unset.
    pub hld_paths: Option<Vec<String>>,
    pub components: Vec<Component>,
    pub roles: RoleSlots,
    pub limits: Vec<FactoryLimit>,
    pub proof_of_delivery: bool,
    /// MNT-FR-RWWD: the Maintainer wakes on events.
    pub maintainer_acts: bool,
}

/// PSS-FR-GIIE: the defaults.
impl Default for FactorySettingsRecord {
    fn default() -> Self {
        Self {
            autonomy: AutonomyLevel::Step,
            item_autonomy: Vec::new(),
            merge_rule: MergeRule::Ask,
            feature_merge_rules: Vec::new(),
            shelf: Vec::new(),
            focus: None,
            hld_paths: None,
            components: Vec::new(),
            roles: RoleSlots::default(),
            limits: Vec::new(),
            proof_of_delivery: true,
            maintainer_acts: false,
        }
    }
}

/// PSS-FR-YIKN: a refused save, with the key of the value that is not valid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactorySettingsRefusal {
    pub key: &'static str,
    pub message: String,
}

/// PSS-FR-YIKN: whether `path` is a project-relative path: not empty, not
/// absolute, and with no `..` segment.
pub fn relative_path_ok(path: &str) -> bool {
    footprint_entry_ok(path)
}

/// PSS-FR-YIKN: the first value of `record` that is not valid, or `Ok`.
pub fn validate_factory_record(
    record: &FactorySettingsRecord,
) -> Result<(), FactorySettingsRefusal> {
    let refuse = |key: &'static str, what: &str| {
        Err(FactorySettingsRefusal { key, message: format!("The Factory setting {key} {what}.") })
    };
    // PSS-FR-BDKK: each entry must name something.
    let blank = |id: &str| id.trim().is_empty();
    if record.item_autonomy.iter().any(|m| blank(&m.item_id)) {
        return refuse(ITEM_AUTONOMY_KEY, "names no item");
    }
    if record.feature_merge_rules.iter().any(|r| blank(&r.item_id)) {
        return refuse(FEATURE_MERGE_RULES_KEY, "names no feature");
    }
    if record.shelf.iter().any(|e| blank(e.target.id())) {
        return refuse(SHELF_KEY, "names no item");
    }
    if record.shelf.iter().any(|e| e.until.as_deref().is_some_and(|d| !date_ok(d))) {
        return refuse(SHELF_KEY, "holds a date that is no date");
    }
    if record.focus.as_ref().is_some_and(|f| !focus_ok(f)) {
        return refuse(FOCUS_KEY, "is empty or too long");
    }
    if let Some(paths) = &record.hld_paths {
        if paths.iter().any(|p| !relative_path_ok(p)) {
            return refuse(HLD_PATHS_KEY, "holds a path that is empty, absolute, or climbs out");
        }
        let mut seen = std::collections::HashSet::new();
        if !paths.iter().all(|p| seen.insert(p.as_str())) {
            return refuse(HLD_PATHS_KEY, "holds the same path twice");
        }
    }
    let mut names = std::collections::HashSet::new();
    for component in &record.components {
        if component.name.trim().is_empty() || !names.insert(component.name.trim()) {
            return refuse(COMPONENTS_KEY, "holds a name that is empty or repeats");
        }
        if !relative_path_ok(&component.path) {
            return refuse(COMPONENTS_KEY, "holds a path that is empty, absolute, or climbs out");
        }
    }
    if record.limits.iter().any(|l| limit_error(l).is_some()) {
        return refuse(LIMITS_KEY, "holds a limit that is not valid");
    }
    Ok(())
}

/// A string value that is not blank, trimmed.
fn text(value: Option<&toml::Value>) -> Option<&str> {
    value.and_then(toml::Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn read_level(value: Option<&toml::Value>) -> Option<AutonomyLevel> {
    text(value).and_then(AutonomyLevel::parse)
}

/// PSS-FR-IAOY: the HLD paths, or unset where the value is not a list of
/// valid, distinct paths.
fn read_hld_paths(value: Option<&toml::Value>) -> Option<Vec<String>> {
    let list = value?.as_array()?;
    let paths: Option<Vec<String>> = list.iter().map(|v| v.as_str().map(str::to_string)).collect();
    let paths = paths?;
    let record = FactorySettingsRecord { hld_paths: Some(paths), ..Default::default() };
    validate_factory_record(&record).ok().and(record.hld_paths)
}

fn tables(value: Option<&toml::Value>) -> impl Iterator<Item = &toml::Table> {
    value.and_then(toml::Value::as_array).into_iter().flatten().filter_map(toml::Value::as_table)
}

/// PSS-FR-IAOY: the item levels. An entry with no item id or with a level
/// outside the enumeration is dropped, and so is a later entry of the same
/// item. PSS-FR-FEPC: the milestone levels of an older version come after, so
/// an item level wins.
fn read_item_autonomy(section: &toml::Table) -> Vec<ItemAutonomy> {
    let mut out: Vec<ItemAutonomy> = Vec::new();
    let stored = tables(section.get(ITEM_AUTONOMY_KEY));
    for entry in stored.chain(tables(section.get(OLD_MILESTONE_AUTONOMY_KEY))) {
        let (Some(item_id), Some(level)) =
            (text(entry.get(ITEM_ID_KEY)), read_level(entry.get(LEVEL_KEY)))
        else {
            continue;
        };
        if !out.iter().any(|m| m.item_id == item_id) {
            out.push(ItemAutonomy { item_id: item_id.to_string(), level });
        }
    }
    out
}

/// PSS-FR-IAOY: the components. An entry with no name, a repeated name, or a
/// path that is not valid is dropped.
fn read_components(value: Option<&toml::Value>) -> Vec<Component> {
    let mut out: Vec<Component> = Vec::new();
    for entry in tables(value) {
        let name = text(entry.get(NAME_KEY));
        let path = entry.get(PATH_KEY).and_then(toml::Value::as_str);
        let (Some(name), Some(path)) = (name, path) else { continue };
        if relative_path_ok(path) && !out.iter().any(|c| c.name == name) {
            out.push(Component { name: name.to_string(), path: path.to_string() });
        }
    }
    out
}

/// PSS-FR-IAOY: the role slots. A slot that is not a non-blank string is
/// unset.
fn read_roles(value: Option<&toml::Value>) -> RoleSlots {
    let Some(table) = value.and_then(toml::Value::as_table) else { return RoleSlots::default() };
    let slot = |key: &str| text(table.get(key)).map(str::to_string);
    RoleSlots {
        planning: slot("planning"),
        floor: slot("floor"),
        reconcile: slot("reconcile"),
        architecture: slot("architecture"),
    }
}

/// PSS-FR-IAOY: the limits. An entry that SPL-FR-OPOU refuses, or whose scope
/// cannot be read, is dropped.
fn read_limits(value: Option<&toml::Value>) -> Vec<FactoryLimit> {
    tables(value)
        .filter_map(|entry| {
            let scope = entry.get(SCOPE_KEY)?.as_table()?;
            let scope = match text(scope.get(KIND_KEY))? {
                "milestone" => {
                    LimitScope::Milestone { item_id: text(scope.get(ITEM_ID_KEY))?.to_string() }
                }
                "release" => LimitScope::Release { name: text(scope.get(NAME_KEY))?.to_string() },
                _ => return None,
            };
            let money = match entry.get(MONEY_KEY) {
                None => None,
                Some(v) => Some(v.as_float().or_else(|| v.as_integer().map(|i| i as f64))?),
            };
            let tokens = match entry.get(TOKENS_KEY) {
                None => None,
                Some(v) => Some(u64::try_from(v.as_integer()?).ok()?),
            };
            let limit = FactoryLimit { scope, money, tokens };
            limit_error(&limit).is_none().then_some(limit)
        })
        .collect()
}

/// PSS-FR-MOQI, PSS-FR-GIIE, PSS-FR-IAOY: the stored settings, with defaults
/// applied and what is not valid repaired. A malformed `project.toml` is the
/// typed error of PSS-FR-10.
pub fn load_factory_settings_from(
    root: &crate::fs::RootFs,
) -> Result<FactorySettingsRecord, String> {
    let table = load_public(root)?;
    let Some(section) = table.get(FACTORY_KEY).and_then(toml::Value::as_table) else {
        return Ok(FactorySettingsRecord::default());
    };
    Ok(FactorySettingsRecord {
        autonomy: read_level(section.get(AUTONOMY_KEY)).unwrap_or_default(),
        item_autonomy: read_item_autonomy(section),
        merge_rule: read_rule(section.get(MERGE_RULE_KEY)),
        feature_merge_rules: read_feature_rules(section.get(FEATURE_MERGE_RULES_KEY)),
        shelf: read_shelf(section.get(SHELF_KEY)),
        focus: read_focus(section.get(FOCUS_KEY)),
        hld_paths: read_hld_paths(section.get(HLD_PATHS_KEY)),
        components: read_components(section.get(COMPONENTS_KEY)),
        roles: read_roles(section.get(ROLES_KEY)),
        limits: read_limits(section.get(LIMITS_KEY)),
        proof_of_delivery: section
            .get(PROOF_OF_DELIVERY_KEY)
            .and_then(toml::Value::as_bool)
            .unwrap_or(true),
        maintainer_acts: section
            .get(MAINTAINER_ACTS_KEY)
            .and_then(toml::Value::as_bool)
            .unwrap_or(false),
    })
}

fn string(s: &str) -> toml::Value {
    toml::Value::String(s.to_string())
}

fn limit_table(limit: &FactoryLimit) -> toml::Value {
    let mut scope = toml::Table::new();
    match &limit.scope {
        LimitScope::Milestone { item_id } => {
            scope.insert(KIND_KEY.into(), string("milestone"));
            scope.insert(ITEM_ID_KEY.into(), string(item_id));
        }
        LimitScope::Release { name } => {
            scope.insert(KIND_KEY.into(), string("release"));
            scope.insert(NAME_KEY.into(), string(name));
        }
    }
    let mut row = toml::Table::new();
    row.insert(SCOPE_KEY.into(), toml::Value::Table(scope));
    if let Some(money) = limit.money {
        row.insert(MONEY_KEY.into(), toml::Value::Float(money));
    }
    if let Some(tokens) = limit.tokens {
        // A token count above the TOML integer range cannot be stored; the
        // largest one that can takes its place.
        row.insert(
            TOKENS_KEY.into(),
            toml::Value::Integer(i64::try_from(tokens).unwrap_or(i64::MAX)),
        );
    }
    toml::Value::Table(row)
}

/// PSS-FR-MOQI, PSS-FR-YIKN, PSS-FR-PSOP: validate the record and store it in
/// the `factory` table, in place of the table stored before. A record with a
/// value that is not valid is refused whole and writes nothing. Every other
/// project-public section is carried through unchanged.
pub fn save_factory_settings_to(
    root: &crate::fs::RootFs,
    record: &FactorySettingsRecord,
) -> Result<(), FactorySaveError> {
    validate_factory_record(record).map_err(FactorySaveError::Invalid)?;
    let mut table = load_public(root).map_err(FactorySaveError::Store)?;
    let mut section = toml::Table::new();
    section.insert(AUTONOMY_KEY.into(), string(record.autonomy.as_str()));
    let levels = record
        .item_autonomy
        .iter()
        .map(|m| {
            let mut row = toml::Table::new();
            row.insert(ITEM_ID_KEY.into(), string(&m.item_id));
            row.insert(LEVEL_KEY.into(), string(m.level.as_str()));
            toml::Value::Table(row)
        })
        .collect();
    section.insert(ITEM_AUTONOMY_KEY.into(), toml::Value::Array(levels));
    section.insert(MERGE_RULE_KEY.into(), string(record.merge_rule.as_str()));
    section
        .insert(FEATURE_MERGE_RULES_KEY.into(), feature_rules_value(&record.feature_merge_rules));
    section.insert(SHELF_KEY.into(), shelf_value(&record.shelf));
    if let Some(focus) = &record.focus {
        section.insert(FOCUS_KEY.into(), focus_value(focus));
    }
    // An unset list is an absent key: TOML has no null (HLI-FR-MNWL).
    if let Some(paths) = &record.hld_paths {
        section.insert(
            HLD_PATHS_KEY.into(),
            toml::Value::Array(paths.iter().map(|p| string(p)).collect()),
        );
    }
    let components = record
        .components
        .iter()
        .map(|c| {
            let mut row = toml::Table::new();
            row.insert(NAME_KEY.into(), string(c.name.trim()));
            row.insert(PATH_KEY.into(), string(&c.path));
            toml::Value::Table(row)
        })
        .collect();
    section.insert(COMPONENTS_KEY.into(), toml::Value::Array(components));
    let mut roles = toml::Table::new();
    for (key, slot) in record.roles.slots() {
        if let Some(agent) = slot.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
            roles.insert(key.into(), string(agent));
        }
    }
    section.insert(ROLES_KEY.into(), toml::Value::Table(roles));
    section.insert(
        LIMITS_KEY.into(),
        toml::Value::Array(record.limits.iter().map(limit_table).collect()),
    );
    section.insert(PROOF_OF_DELIVERY_KEY.into(), toml::Value::Boolean(record.proof_of_delivery));
    section.insert(MAINTAINER_ACTS_KEY.into(), toml::Value::Boolean(record.maintainer_acts));
    table.insert(FACTORY_KEY.to_string(), toml::Value::Table(section));
    save_public(root, &table).map_err(FactorySaveError::Store)
}

/// Why a save of the Factory settings wrote nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum FactorySaveError {
    /// PSS-FR-YIKN.
    Invalid(FactorySettingsRefusal),
    /// The store could not be read or written (PSS-FR-10).
    Store(String),
}
