//! The shapes of spend and limits (`SPL-spend-and-limits.md` contract
//! surface), and the pure sums over the spend records.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::flow_validation::model::{FlowDocument, Hierarchy, Kind};
use crate::project_settings::factory_settings::{FactoryLimit, LimitScope};

/// The currency of the money that a record holds (SPL-FR-MKSC).
pub const USD: &str = "USD";

/// SPL contract surface `Scope`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum SpendScope {
    Project,
    Milestone { item_id: String },
    Release { name: String },
}

impl SpendScope {
    /// The scope of a limit, or `None` for the project scope, which has no
    /// limit (SPL-FR-ZZMH).
    pub fn limit_scope(&self) -> Option<LimitScope> {
        match self {
            Self::Project => None,
            Self::Milestone { item_id } => Some(LimitScope::Milestone { item_id: item_id.clone() }),
            Self::Release { name } => Some(LimitScope::Release { name: name.clone() }),
        }
    }

    pub fn of_limit(scope: &LimitScope) -> Self {
        match scope {
            LimitScope::Milestone { item_id } => Self::Milestone { item_id: item_id.clone() },
            LimitScope::Release { name } => Self::Release { name: name.clone() },
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Milestone { .. } => "milestone",
            Self::Release { .. } => "release",
        }
    }
}

/// SPL-FR-VTQE: the kind of the turn that a record counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnKind {
    Work,
    Review,
    Proof,
    Merge,
    /// SPL-FR-QAOP: a turn of a Factory discussion.
    Discussion,
    /// SPL-FR-CGTX: a turn of a drift run.
    DriftCheck,
}

impl TurnKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Review => "review",
            Self::Proof => "proof",
            Self::Merge => "merge",
            Self::Discussion => "discussion",
            Self::DriftCheck => "drift_check",
        }
    }
}

/// SPL-FR-VTQE, SPL-FR-QAOP: one spend record. A record of a run names the
/// run and the item, and the milestone and the release of the item when the
/// record was written (SPL-FR-KZPE). A record of a discussion names the
/// conversation and no item. It holds no name, prompt, or message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendRecord {
    pub at: String,
    pub turn: TurnKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    /// SPL-FR-MKSC: US dollars that the vendor reported, or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub money: Option<f64>,
}

impl SpendRecord {
    /// SPL-FR-KZPE: whether the record counts in the scope.
    pub fn in_scope(&self, scope: &SpendScope) -> bool {
        match scope {
            SpendScope::Project => true,
            SpendScope::Milestone { item_id } => self.milestone.as_deref() == Some(item_id),
            SpendScope::Release { name } => self.release.as_deref() == Some(name),
        }
    }

    /// The scopes of the record that can hold a limit.
    pub fn limit_scopes(&self) -> Vec<SpendScope> {
        let mut out = Vec::new();
        if let Some(m) = &self.milestone {
            out.push(SpendScope::Milestone { item_id: m.clone() });
        }
        if let Some(r) = &self.release {
            out.push(SpendScope::Release { name: r.clone() });
        }
        out
    }
}

/// SPL contract surface: the tokens of a scope.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
}

/// SPL contract surface: the limit of a scope.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpendLimit {
    #[serde(default)]
    pub money: Option<f64>,
    #[serde(default)]
    pub tokens: Option<u64>,
}

/// SPL contract surface `Spend`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spend {
    pub scope: SpendScope,
    pub tokens: Tokens,
    pub money: Option<f64>,
    pub currency: Option<&'static str>,
    pub runs: usize,
    pub runs_without_money: usize,
    pub limit: Option<SpendLimit>,
    pub reached: bool,
}

/// SPL-FR-ZZMH: the stored limit of a scope.
pub fn limit_of(limits: &[FactoryLimit], scope: &SpendScope) -> Option<SpendLimit> {
    let wanted = scope.limit_scope()?;
    limits
        .iter()
        .find(|l| l.scope == wanted)
        .map(|l| SpendLimit { money: l.money, tokens: l.tokens })
}

/// SPL-FR-HYLY: whether the tokens or the money are at or above a limit.
pub fn is_reached(tokens: Tokens, money: Option<f64>, limit: Option<&SpendLimit>) -> bool {
    let Some(limit) = limit else { return false };
    let by_tokens = limit.tokens.is_some_and(|t| tokens.input.saturating_add(tokens.output) >= t);
    let by_money = limit.money.is_some_and(|m| money.is_some_and(|spent| spent >= m));
    by_tokens || by_money
}

/// SPL-FR-TNGS, SPL-FR-HYLY: the spend of a scope from the records. A total
/// is the sum of the records, so it never shows spend that a vendor did not
/// report.
pub fn spend_of(records: &[SpendRecord], scope: &SpendScope, limits: &[FactoryLimit]) -> Spend {
    let mut tokens = Tokens::default();
    let mut money: Option<f64> = None;
    let mut runs: HashSet<&str> = HashSet::new();
    let mut without_money: HashSet<&str> = HashSet::new();
    for record in records.iter().filter(|r| r.in_scope(scope)) {
        tokens.input = tokens.input.saturating_add(record.input);
        tokens.output = tokens.output.saturating_add(record.output);
        if let Some(m) = record.money {
            money = Some(money.unwrap_or(0.0) + m);
        }
        if let Some(run) = record.run_id.as_deref() {
            runs.insert(run);
            if record.money.is_none() {
                without_money.insert(run);
            }
        }
    }
    let limit = limit_of(limits, scope);
    Spend {
        scope: scope.clone(),
        tokens,
        money,
        currency: money.map(|_| USD),
        runs: runs.len(),
        runs_without_money: without_money.len(),
        reached: is_reached(tokens, money, limit.as_ref()),
        limit,
    }
}

/// SPL-FR-HYLY: each scope with a limit that is reached.
pub fn reached_scopes(records: &[SpendRecord], limits: &[FactoryLimit]) -> Vec<SpendScope> {
    limits
        .iter()
        .map(|l| SpendScope::of_limit(&l.scope))
        .filter(|scope| spend_of(records, scope, limits).reached)
        .collect()
}

/// SPL-FR-KZPE: the milestone and the release of an item. The milestone is
/// the nearest milestone ancestor and the release is the release of that
/// milestone. A defect that names a release belongs to it directly and has no
/// milestone (FGV-FR-ZUMC).
pub fn scopes_of(doc: &FlowDocument, item_id: &str) -> (Option<String>, Option<String>) {
    let Some(item) = doc.items.iter().find(|i| i.id == item_id) else { return (None, None) };
    if item.kind == Kind::Defect && item.release.is_some() {
        return (None, item.release.clone());
    }
    let hierarchy = Hierarchy::new(&doc.items);
    let milestone = std::iter::once(item_id)
        .chain(hierarchy.ancestors(item_id))
        .find(|id| hierarchy.kind(id) == Some(Kind::Milestone))
        .and_then(|id| doc.items.iter().find(|i| i.id == id));
    (milestone.map(|m| m.id.clone()), milestone.and_then(|m| m.release.clone()))
}

/// FOR-FR-OEMA, SPL-FR-VSIM: the items whose milestone or release limit is
/// reached.
pub fn gated_items(doc: &FlowDocument, reached: &[SpendScope]) -> HashSet<String> {
    if reached.is_empty() {
        return HashSet::new();
    }
    doc.items
        .iter()
        .filter(|i| matches!(i.kind, Kind::Task | Kind::Defect))
        .filter(|i| {
            let (milestone, release) = scopes_of(doc, &i.id);
            reached.iter().any(|scope| match scope {
                SpendScope::Milestone { item_id } => milestone.as_deref() == Some(item_id),
                SpendScope::Release { name } => release.as_deref() == Some(name),
                SpendScope::Project => false,
            })
        })
        .map(|i| i.id.clone())
        .collect()
}
