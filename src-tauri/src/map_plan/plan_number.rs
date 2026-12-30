//! MPR-FR-MNTY: the name of a plan item in a row, and the kind of the delivery
//! source that a proposal records.
//!
//! A GitHub source names an issue or a milestone by its number. A `file`
//! source names a Flow item by its id. On the wire the value is a JSON number
//! for GitHub and a JSON string for a Flow, so a proposal stored before the
//! Flow source reads as it did.

use serde::{Deserialize, Serialize};

/// MPR-FR-MNTY: the kind of the delivery source at the recording of a
/// proposal. A proposal stored before the field is a GitHub proposal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanSource {
    #[default]
    Github,
    File,
    /// MPR-FR-GRQW: no plan was available. The rows are standalone tasks alone.
    None,
}

impl PlanSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::File => "file",
            Self::None => "none",
        }
    }
}

/// MPR-FR-MNTY: a GitHub number or a Flow item id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PlanNumber {
    Number(u64),
    Id(String),
}

impl PlanNumber {
    /// The GitHub number, or `None` for a Flow item id.
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Number(n) => Some(*n),
            Self::Id(_) => None,
        }
    }

    /// The id of the plan item of an issue, on both sources.
    pub fn item_id(&self) -> String {
        match self {
            Self::Number(n) => crate::delivery::github::plan::issue_id(*n),
            Self::Id(id) => id.clone(),
        }
    }

    /// The id of the plan item of a milestone, on both sources.
    pub fn milestone_item_id(&self) -> String {
        match self {
            Self::Number(n) => crate::delivery::github::plan::milestone_id(*n),
            Self::Id(id) => id.clone(),
        }
    }

    /// The Flow item id, or `None` for a GitHub number.
    pub fn as_id(&self) -> Option<&str> {
        match self {
            Self::Number(_) => None,
            Self::Id(id) => Some(id),
        }
    }
}

impl From<u64> for PlanNumber {
    fn from(n: u64) -> Self {
        Self::Number(n)
    }
}

impl From<&str> for PlanNumber {
    fn from(id: &str) -> Self {
        Self::Id(id.to_string())
    }
}

impl From<String> for PlanNumber {
    fn from(id: String) -> Self {
        Self::Id(id)
    }
}

impl PartialEq<u64> for PlanNumber {
    fn eq(&self, other: &u64) -> bool {
        self.as_u64() == Some(*other)
    }
}

impl std::fmt::Display for PlanNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number(n) => write!(f, "{n}"),
            Self::Id(id) => f.write_str(id),
        }
    }
}

/// A plan item named by the model: an integer for GitHub, a string for a Flow
/// item id. A negative integer stays as the model sent it, so a refusal can
/// repeat it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum ItemArg {
    Int(i64),
    Text(String),
}

impl ItemArg {
    /// The integer of a GitHub number. A string of digits counts too.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            Self::Text(text) => text.trim().parse().ok(),
        }
    }

    /// The text of a Flow item id. An integer is read as its digits.
    pub fn as_id(&self) -> String {
        match self {
            Self::Int(n) => n.to_string(),
            Self::Text(text) => text.trim().to_string(),
        }
    }
}

impl std::fmt::Display for ItemArg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Int(n) => write!(f, "{n}"),
            Self::Text(text) => f.write_str(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MPR-FR-MNTY: a GitHub number is a JSON number and a Flow item id is a
    /// JSON string. A proposal with no source is a GitHub proposal.
    #[test]
    fn a_plan_number_is_a_number_for_github_and_a_string_for_a_flow() {
        assert_eq!(serde_json::to_value(PlanNumber::from(7)).unwrap(), serde_json::json!(7));
        assert_eq!(serde_json::to_value(PlanNumber::from("t3")).unwrap(), serde_json::json!("t3"));
        let back: PlanNumber = serde_json::from_value(serde_json::json!("m1")).unwrap();
        assert_eq!(back.as_id(), Some("m1"));
        let back: PlanNumber = serde_json::from_value(serde_json::json!(12)).unwrap();
        assert_eq!(back, 12);
        assert_eq!(PlanSource::default(), PlanSource::Github);
        assert_eq!(serde_json::to_value(PlanSource::File).unwrap(), serde_json::json!("file"));
        assert_eq!(serde_json::to_value(PlanSource::None).unwrap(), serde_json::json!("none"));
        let arg: ItemArg = serde_json::from_value(serde_json::json!(-3)).unwrap();
        assert_eq!(arg.as_i64(), Some(-3));
        let arg: ItemArg = serde_json::from_value(serde_json::json!("f2")).unwrap();
        assert_eq!(arg.as_id(), "f2");
        assert_eq!(arg.as_i64(), None);
    }
}
