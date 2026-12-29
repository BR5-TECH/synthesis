//! The shapes of a drift check (`DRF-drift-checks.md` contract surface), as the
//! Factory state keeps them and as a surface reads them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::graduation::GraduationRunState;

/// DRF-FR-QDRM: how many differences one check gives at most.
pub const MAX_DIFFERENCES: usize = 100;
/// DRF-FR-KYLE: how long a request may be, in characters.
pub const MAX_REQUEST: usize = 4000;
/// DRF-FR-YIMS: how many of the newest checks are kept.
pub const KEPT_CHECKS: usize = 50;
/// DRF-FR-SNGH: how many failed parts one after the other end the run.
pub const FAILED_IN_A_ROW: usize = 3;
/// DRF-FR-OCRO: the sides of one difference.
pub const MAX_SIDES: usize = 6;

/// DRF-FR-RBJE: who started a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Author,
    Agent,
}

impl Cause {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Author => "author",
            Self::Agent => "agent",
        }
    }
}

/// DRF contract surface: the state of a check. It is that of its run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckState {
    Waiting,
    Running,
    Ended,
    Failed,
    Stopped,
}

impl CheckState {
    /// The state of a check from the state of its run. `ended` is whether the
    /// check stored the reason of its end, for a run that is gone.
    pub fn of(run: Option<GraduationRunState>, ended: bool) -> Self {
        use GraduationRunState as S;
        match run {
            Some(S::Queued) => Self::Waiting,
            Some(state) if state.is_agent_work() => Self::Running,
            Some(S::Completed) => Self::Ended,
            Some(S::Failed) => Self::Failed,
            None if ended => Self::Ended,
            Some(_) | None => Self::Stopped,
        }
    }

    /// Whether the run of the check still works on its parts.
    pub fn goes_on(self) -> bool {
        matches!(self, Self::Waiting | Self::Running)
    }
}

/// DRF-FR-NYEK: why the run of a check ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    AllChecked,
    PageFull,
    TimeLimit,
}

impl EndReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AllChecked => "all_checked",
            Self::PageFull => "page_full",
            Self::TimeLimit => "time_limit",
        }
    }
}

/// DRF-FR-LMSC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartState {
    #[default]
    Waiting,
    Checked,
    PartlyChecked,
    NotChecked,
}

impl PartState {
    /// DRF-FR-NYEK: whether the part was compared, whole or in part.
    pub fn was_checked(self) -> bool {
        matches!(self, Self::Checked | Self::PartlyChecked)
    }
}

/// DRF-FR-GHUJ: what a compare turn could not check, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotChecked {
    pub what: String,
    pub why: String,
}

/// DRF-FR-XQZZ, DRF-FR-LMSC: one part of a check.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub title: String,
    pub feature_ids: Vec<String>,
    pub specifications: Vec<String>,
    pub code_paths: Vec<String>,
    #[serde(default)]
    pub state: PartState,
    /// The code of the failure of a part that is `not_checked`.
    #[serde(default)]
    pub cause: Option<String>,
    /// DRF-FR-ZHQV: the differences that stayed wrong after the correction.
    #[serde(default)]
    pub dropped: usize,
    #[serde(default)]
    pub not_checked: Vec<NotChecked>,
}

/// DRF-FR-XTBT: what a difference needs from the author.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    OldText,
    MissingWork,
    YourCall,
}

/// DRF-FR-OOVH: the level of a side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Hld,
    Specification,
    Code,
}

/// DRF-FR-OOVH: what one level says. A level that says nothing about the
/// subject has no path and no quote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Side {
    pub level: Level,
    #[serde(default)]
    pub path: Option<String>,
    /// The application finds the line itself (DRF-FR-ZHQV), so a number that is
    /// no line in an answer is no fault.
    #[serde(default, deserialize_with = "line_or_none")]
    pub line: Option<usize>,
    #[serde(default, rename = "ref")]
    pub reference: Option<String>,
    #[serde(default)]
    pub quote: Option<String>,
}

fn line_or_none<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<usize>, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    Ok(value.as_u64().and_then(|line| usize::try_from(line).ok()))
}

impl Side {
    /// The path and the quote of a side that speaks.
    pub fn quoted(&self) -> Option<(&str, &str)> {
        Some((self.path.as_deref()?, self.quote.as_deref()?))
    }
}

/// DRF-FR-YBXV: one edit of an HLD file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HldEdit {
    pub path: String,
    #[serde(default)]
    pub heading: Option<String>,
    #[serde(default)]
    pub old: String,
    pub new: String,
}

/// DRF-FR-LZMS: one of the two answers of a difference, with its effect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub label: String,
    pub consequence: String,
    #[serde(default)]
    pub edits: Vec<HldEdit>,
    #[serde(default)]
    pub work: Option<String>,
}

/// DRF-FR-LZMS: which side is right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerKey {
    Design,
    Built,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answers {
    pub design: Answer,
    pub built: Answer,
}

impl Answers {
    pub fn both(&self) -> [(&'static str, &Answer); 2] {
        [("design", &self.design), ("built", &self.built)]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recommended {
    pub answer: AnswerKey,
    pub reason: String,
}

/// DRF-FR-KUOZ, DRF-FR-FDKW: the decision that a commit proves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub name: String,
    pub commit: String,
    pub at: String,
}

/// DRF contract surface: what became of a difference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DifferenceState {
    #[default]
    Open,
    Decided,
    ToPlan,
    Planned,
    Kept,
}

/// DRF contract surface `Difference`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub id: String,
    pub kind: Kind,
    pub question: String,
    pub statement: String,
    pub feature_ids: Vec<String>,
    pub sides: Vec<Side>,
    #[serde(default)]
    pub decision: Option<Decision>,
    pub answers: Answers,
    #[serde(default)]
    pub recommended: Option<Recommended>,
    #[serde(default)]
    pub state: DifferenceState,
    /// The answer of the author: `design`, `built`, or `keep`.
    #[serde(default)]
    pub answer: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub decided_at: Option<String>,
    pub basis: String,
    /// DRF-FR-KNXC: the HLD edits that the decision wrote. In the Factory state
    /// alone: a surface gets none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub written: Vec<WrittenEdit>,
    /// CTL-FR-YXNG: the call of the author that decided it, for its undo. In the
    /// Factory state alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub act: Option<Act>,
}

/// One entry of a call of `decide_drift`. The order of the acts is the order in which
/// their edits were written.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Act {
    /// The instant of the call in nanoseconds, which no other call has.
    pub call: u64,
    /// The position of the entry in the call.
    pub at: usize,
}

/// DRF-FR-KNXC: one edit as it stands in its file. `after` has as much of the
/// text around it as it needs to stand in the file one time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrittenEdit {
    pub path: String,
    pub before: String,
    pub after: String,
}

impl Difference {
    /// The difference of the contract surface.
    fn shown(&self) -> Difference {
        Difference { written: Vec::new(), act: None, ..self.clone() }
    }

    /// DRF-FR-KNXC: as it was before the author decided it.
    pub fn reopen(&mut self) {
        self.state = DifferenceState::Open;
        (self.answer, self.reason, self.decided_at) = (None, None, None);
        self.act = None;
        self.written.clear();
    }

    /// DRF-FR-ODFD: the hash of the statement, the answers, and their effects.
    /// Each change of one of them writes it again.
    pub fn refresh_basis(&mut self) {
        let text = serde_json::to_string(&(&self.statement, &self.answers)).unwrap_or_default();
        self.basis = crate::fs::sha256_bytes(text.as_bytes());
    }
}

/// One check as the Factory state keeps it. The state of the check is not in
/// it: it is that of the run ([`CheckState::of`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredCheck {
    pub id: String,
    pub request: String,
    pub cause: Cause,
    #[serde(default)]
    pub continues: Option<String>,
    pub run_id: String,
    pub created_at: String,
    /// DRF-FR-TYFD: the commit of the checkout, from the first dispatch.
    #[serde(default)]
    pub commit: Option<String>,
    /// DRF-FR-XQZZ, DRF-FR-IPTN: whether the parts are known.
    #[serde(default)]
    pub scoped: bool,
    #[serde(default)]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub differences: Vec<Difference>,
    #[serde(default)]
    pub end: Option<EndReason>,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub ended_at: Option<String>,
    /// DIB-FR-UZID: when the check got its newest difference.
    #[serde(default)]
    pub found_at: Option<String>,
    /// DRF-FR-TASY: the turns that plan the work, each one until it ends.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plannings: Vec<Planning>,
}

/// DRF-FR-TASY, DRF-FR-CWCD: the turn of the agent that plans the work of a
/// check.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Planning {
    pub comment_id: String,
    pub discussion_id: String,
    #[serde(default)]
    pub turn_id: Option<String>,
    /// The differences that the turn plans.
    pub ids: Vec<String>,
    /// The rows of the plan proposals of the conversation before the turn, by the
    /// proposal.
    #[serde(default)]
    pub rows_before: BTreeMap<String, usize>,
}

/// DRF-FR-DMRS: the last check of one specification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecificationCheck {
    pub commit: String,
    pub text_hash: String,
    pub at: String,
}

/// DRF-FR-YIMS, DRF-FR-DMRS: the drift part of the Factory state of one
/// project. The checks stand in the order of their start.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub checks: Vec<StoredCheck>,
    #[serde(default)]
    pub specifications: BTreeMap<String, SpecificationCheck>,
}

impl DriftFile {
    pub fn check(&self, id: &str) -> Option<&StoredCheck> {
        self.checks.iter().find(|c| c.id == id)
    }

    pub fn check_mut(&mut self, id: &str) -> Option<&mut StoredCheck> {
        self.checks.iter_mut().find(|c| c.id == id)
    }
}

/// The counts of the parts of a check. `left` is what a follow-up check
/// continues (DRF-FR-LMSC).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct PartCounts {
    pub total: usize,
    pub checked: usize,
    pub left: usize,
}

/// The open differences of a check by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCounts {
    pub old_text: usize,
    pub missing_work: usize,
    pub your_call: usize,
}

impl OpenCounts {
    pub fn total(self) -> usize {
        self.old_text + self.missing_work + self.your_call
    }
}

/// DRF contract surface `DriftCheckSummary`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftCheckSummary {
    pub id: String,
    pub request: String,
    pub cause: Cause,
    pub continues: Option<String>,
    pub run_id: String,
    pub state: CheckState,
    pub end: Option<EndReason>,
    pub parts: PartCounts,
    pub open: OpenCounts,
    pub to_plan: usize,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
}

/// DRF contract surface `DriftCheck`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftCheck {
    pub summary: DriftCheckSummary,
    pub commit: Option<String>,
    pub parts: Vec<Part>,
    pub differences: Vec<Difference>,
}

/// DRF-FR-DMRS: whether a specification changed since its last check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecificationState {
    Never,
    Changed,
    Unchanged,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SpecificationRow {
    pub path: String,
    pub state: SpecificationState,
}

/// DRF contract surface: the answer of `"list drift checks"`, the newest check
/// first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DriftChecks {
    pub checks: Vec<DriftCheckSummary>,
    pub specifications: Vec<SpecificationRow>,
}

/// DRF-FR-VBVF: the payload of `"drift changed"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftChanged {
    pub check_id: String,
    pub running: bool,
    pub open: usize,
}

impl StoredCheck {
    pub fn part_counts(&self) -> PartCounts {
        let checked = self.parts.iter().filter(|p| p.state == PartState::Checked).count();
        PartCounts { total: self.parts.len(), checked, left: self.parts.len() - checked }
    }

    pub fn open_counts(&self) -> OpenCounts {
        let mut counts = OpenCounts::default();
        for found in self.differences.iter().filter(|d| d.state == DifferenceState::Open) {
            match found.kind {
                Kind::OldText => counts.old_text += 1,
                Kind::MissingWork => counts.missing_work += 1,
                Kind::YourCall => counts.your_call += 1,
            }
        }
        counts
    }

    pub fn summary(&self, run: Option<GraduationRunState>) -> DriftCheckSummary {
        DriftCheckSummary {
            id: self.id.clone(),
            request: self.request.clone(),
            cause: self.cause,
            continues: self.continues.clone(),
            run_id: self.run_id.clone(),
            state: CheckState::of(run, self.end.is_some()),
            end: self.end,
            parts: self.part_counts(),
            open: self.open_counts(),
            to_plan: self.count_in(DifferenceState::ToPlan),
            started_at: self.started_at.clone(),
            ended_at: self.ended_at.clone(),
        }
    }

    pub fn view(&self, run: Option<GraduationRunState>) -> DriftCheck {
        DriftCheck {
            summary: self.summary(run),
            commit: self.commit.clone(),
            parts: self.parts.clone(),
            differences: self.differences.iter().map(Difference::shown).collect(),
        }
    }

    pub fn difference(&self, id: &str) -> Option<&Difference> {
        self.differences.iter().find(|d| d.id == id)
    }

    pub fn difference_mut(&mut self, id: &str) -> Option<&mut Difference> {
        self.differences.iter_mut().find(|d| d.id == id)
    }

    pub fn count_in(&self, state: DifferenceState) -> usize {
        self.differences.iter().filter(|d| d.state == state).count()
    }

    /// DRF-FR-YIMS: whether the check holds something that the author still
    /// needs, so it is kept however old it is.
    pub fn is_needed(&self) -> bool {
        use DifferenceState as S;
        self.differences.iter().any(|d| matches!(d.state, S::Open | S::Kept | S::ToPlan))
    }
}
