//! The identity of an agent (AGR-FR-KILA): what a memory belongs to.

use serde::Serialize;

/// AGR-FR-KILA: a random UUID that names one agent of one installation. It comes
/// from no name and from no id of the registry.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct AgentIdentity(String);

impl AgentIdentity {
    pub fn random() -> AgentIdentity {
        AgentIdentity(uuid::Uuid::new_v4().to_string())
    }

    /// `None` for a text that is no UUID, a nickname and an agent id included.
    pub fn parse(text: &str) -> Option<AgentIdentity> {
        let uuid = uuid::Uuid::try_parse(text.trim()).ok().filter(|uuid| !uuid.is_nil())?;
        Some(AgentIdentity(uuid.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // AGR-FR-KILA.
    #[test]
    fn an_identity_is_a_uuid_and_never_a_name() {
        let (one, two) = (AgentIdentity::random(), AgentIdentity::random());
        assert_ne!(one, two);
        assert_eq!(AgentIdentity::parse(&one.as_str().to_uppercase()), Some(one));
        for name in ["", "gerald", "Gerald", "00000000-0000-0000-0000-000000000000"] {
            assert_eq!(AgentIdentity::parse(name), None, "{name}");
        }
    }
}
