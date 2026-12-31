//! The remote agent trust of the user-global store (GSS-FR-JQHS). One part of
//! `global_settings.rs`. `RMA-remote-agents.md` decides what the records mean.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::GlobalSettingsStore;

/// RMA-FR-GDYU: the trust of one address: the URL that the author trusted, and
/// each origin that a request and the token can go to.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct RemoteTrust {
    pub url: String,
    #[serde(default)]
    pub origins: Vec<String>,
}

/// RAC-FR-XZPM: the level that the author accepted for one remote agent, with
/// the address URL that it was accepted for.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct AcceptedLevel {
    pub url: String,
    #[serde(default)]
    pub level: String,
}

impl GlobalSettingsStore {
    pub fn load_remote_agent_levels(
        &self,
        key: &str,
    ) -> Result<BTreeMap<String, AcceptedLevel>, String> {
        let state = self.lock()?;
        Ok(Self::slot(&state, key).remote_agent_levels)
    }

    pub fn save_remote_agent_level(
        &self,
        key: &str,
        agent: &str,
        level: AcceptedLevel,
    ) -> Result<(), String> {
        self.update_slot(key, |slot| {
            slot.remote_agent_levels.insert(agent.to_string(), level);
        })
    }

    /// RAC-FR-SBKJ: remove the levels of one address.
    pub fn remove_remote_agent_levels(&self, key: &str, address_id: &str) -> Result<(), String> {
        let prefix = format!("{address_id}/");
        self.update_slot(key, |slot| {
            slot.remote_agent_levels.retain(|agent, _| !agent.starts_with(&prefix));
        })
    }

    pub fn load_remote_agent_trust(
        &self,
        key: &str,
    ) -> Result<BTreeMap<String, RemoteTrust>, String> {
        let state = self.lock()?;
        Ok(Self::slot(&state, key).remote_agent_trust)
    }

    /// Store the trust of one address, or remove it with `None`.
    pub fn save_remote_agent_trust(
        &self,
        key: &str,
        address_id: &str,
        trust: Option<RemoteTrust>,
    ) -> Result<(), String> {
        self.update_slot(key, |slot| match trust {
            Some(trust) => {
                slot.remote_agent_trust.insert(address_id.to_string(), trust);
            }
            None => {
                slot.remote_agent_trust.remove(address_id);
            }
        })
    }
}
