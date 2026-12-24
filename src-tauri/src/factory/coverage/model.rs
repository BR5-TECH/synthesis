//! The shapes of `TCV-task-coverage.md` "Contract surface".

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::ticket::{Requirement, RequirementKind};

/// TCV-FR-GRJP: the answer for one requirement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerState {
    Covered,
    Partial,
    NotCovered,
    /// TCV-FR-PVYK: the part holds no requirement, for example a remark.
    AsksNothing,
}

impl AnswerState {
    /// TCV-FR-UNQH: whether the answer leaves something to do.
    pub fn is_open(self) -> bool {
        matches!(self, Self::Partial | Self::NotCovered)
    }
}

/// TCV-FR-UNQH.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageStatus {
    Enough,
    Gaps,
    Cut,
}

impl CoverageStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Enough => "enough",
            Self::Gaps => "gaps",
            Self::Cut => "cut",
        }
    }
}

/// One answer of a report, as the agent composes it. An absent text is blank.
#[derive(Clone, Debug, Deserialize)]
pub struct AnswerArg {
    pub id: String,
    #[serde(flatten)]
    pub body: AnswerBody,
}

/// TCV-FR-GRJP: a requirement that the agent found in the text.
#[derive(Clone, Debug, Deserialize)]
pub struct OtherArg {
    pub text: String,
    #[serde(flatten)]
    pub body: AnswerBody,
}

/// TCV-FR-KGXZ: the state of one answer with its sources and its evidence.
#[derive(Clone, Debug, Deserialize)]
pub struct AnswerBody {
    pub state: AnswerState,
    #[serde(default)]
    pub sources: Option<Vec<String>>,
    #[serde(default)]
    pub evidence: Option<String>,
    #[serde(default)]
    pub missing: Option<String>,
}

/// TCV contract surface `CoverageReport`.
#[derive(Clone, Debug, Deserialize)]
pub struct CoverageReport {
    pub basis: String,
    pub requirements: Vec<AnswerArg>,
    #[serde(default)]
    pub other: Option<Vec<OtherArg>>,
}

/// A checked answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub state: AnswerState,
    pub sources: Vec<String>,
    pub evidence: String,
    pub missing: String,
}

/// The stored answer for one requirement of the ticket.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub id: String,
    pub kind: RequirementKind,
    pub title: String,
    #[serde(flatten)]
    pub checked: Checked,
}

/// The stored answer for an other requirement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherAnswer {
    pub text: String,
    #[serde(flatten)]
    pub checked: Checked,
}

/// TCV-FR-TKSR: a change request of the feature.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRequestName {
    pub id: String,
    /// `draft` or `openspec`.
    pub kind: &'static str,
    pub item_id: Option<String>,
    pub name: String,
}

/// TCV-FR-TKSR: a task or a defect with no change request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotJudged {
    pub item_id: String,
    pub name: String,
}

/// RTC-FR-YEEM: the last result, in short.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LastResult {
    pub status: CoverageStatus,
    pub old: bool,
    pub open: Vec<String>,
}

/// TCV contract surface `CoverageInput`, with the last result of RTC-FR-YEEM.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageInput {
    pub feature_id: String,
    pub name: String,
    pub basis: String,
    pub cut: bool,
    pub requirements: Vec<Requirement>,
    pub change_requests: Vec<ChangeRequestName>,
    pub not_judged: Vec<NotJudged>,
    pub last: Option<LastResult>,
}

/// TCV-FR-OPVQ: the texts that a report rests on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Basis {
    /// The scope fingerprint of the feature.
    pub ticket: String,
    /// `<kind>:<id>` of each change request with the hash of its text, and
    /// `item:<id>` of each item that is not judged, with no hash.
    pub parts: BTreeMap<String, String>,
}

impl Basis {
    /// The one word that a report names.
    pub fn token(&self) -> String {
        let parts = self.parts.iter().map(|(key, hash)| format!("\n{key}:{hash}"));
        crate::fs::sha256_bytes(parts.fold(self.ticket.clone(), |all, p| all + &p).as_bytes())
    }
}

/// TCV-FR-GSUO: the stored result of one feature.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub feature_id: String,
    #[serde(flatten)]
    pub basis: Basis,
    pub status: CoverageStatus,
    pub at: String,
    pub agent: String,
    pub requirements: Vec<Answer>,
    pub other: Vec<OtherAnswer>,
    pub unused: Vec<String>,
    /// TCV-FR-EPRR: the stories file, and the folder of each OpenSpec change.
    #[serde(default)]
    pub rests_on: Vec<String>,
}

impl Record {
    /// RTC-FR-YEEM: the requirements that are not covered: the id of each one of
    /// the ticket, and the text of each one that the agent found.
    pub fn open(&self) -> Vec<String> {
        let ticket = self.requirements.iter().map(|a| (&a.checked, &a.id));
        let found = self.other.iter().map(|o| (&o.checked, &o.text));
        let open = ticket.chain(found).filter(|(checked, _)| checked.state.is_open());
        open.map(|(_, name)| name.clone()).collect()
    }
}

/// TCV contract surface `TaskCoverage`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskCoverage {
    pub feature_id: String,
    pub status: CoverageStatus,
    pub old: bool,
    pub at: String,
    pub agent: String,
    pub requirements: Vec<Answer>,
    pub other: Vec<OtherAnswer>,
    pub unused: Vec<String>,
    pub change_requests: Vec<ChangeRequestName>,
    pub not_judged: Vec<NotJudged>,
}

impl TaskCoverage {
    /// How many answers are not `covered`.
    pub fn gaps(&self) -> usize {
        let other = self.other.iter().map(|o| &o.checked);
        let all = self.requirements.iter().map(|a| &a.checked).chain(other);
        all.filter(|c| c.state.is_open()).count()
    }
}
