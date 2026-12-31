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

impl GlobalSettingsStore {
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
