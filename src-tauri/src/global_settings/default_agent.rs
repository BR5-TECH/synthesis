//! The default agent record and its model in one project (GSS-FR-MFNJ,
//! GSS-FR-VQCW).

use super::{GlobalSettingsStore, PersistedState};
use crate::agents::default_agent::{take_from_personal, DefaultAgentRecord, ProjectModel};
use crate::agents::AgentIdentity;

/// AGR-FR-GOFG: the one-time import. Answers whether the store changed.
pub(super) fn import_default_agent(state: &mut PersistedState) -> bool {
    if state.default_agent.is_some() {
        return false;
    }
    state.default_agent = take_from_personal(&mut state.agents);
    state.default_agent.is_some()
}

impl GlobalSettingsStore {
    pub fn load_default_agent_record(&self) -> Result<Option<DefaultAgentRecord>, String> {
        Ok(self.lock()?.default_agent.clone())
    }

    /// AGR-FR-KILA: the identity stays, whatever `record` holds. A record can come
    /// from another installation, and that one has an identity of its own.
    pub fn save_default_agent_record(&self, record: DefaultAgentRecord) -> Result<(), String> {
        let mut state = self.lock()?;
        let identity = state.default_agent.take().map(|own| own.identity).unwrap_or_default();
        state.default_agent = Some(DefaultAgentRecord { identity, ..record });
        self.persist(&state)
    }

    /// AGR-FR-KILA.
    pub fn load_default_agent_identity(&self) -> Result<Option<AgentIdentity>, String> {
        let state = self.lock()?;
        Ok(state.default_agent.as_ref().and_then(|record| AgentIdentity::parse(&record.identity)))
    }

    /// AGR-FR-RKST: keep the identity, and leave the choices of the author alone.
    pub fn save_default_agent_identity(&self, identity: &AgentIdentity) -> Result<(), String> {
        let mut state = self.lock()?;
        state.default_agent.get_or_insert_default().identity = identity.as_str().to_string();
        let kept = self.persist(&state);
        if let Err(reason) = &kept {
            super::log_store_error(
                "the identity of the default agent could not be written to the settings",
                crate::log_fields! { "error" => reason },
            );
        }
        kept
    }

    pub fn load_default_agent_model(&self, key: &str) -> Result<Option<ProjectModel>, String> {
        let state = self.lock()?;
        Ok(Self::slot(&state, key).default_agent_model.clone())
    }

    pub fn save_default_agent_model(
        &self,
        key: &str,
        choice: Option<ProjectModel>,
    ) -> Result<(), String> {
        self.update_slot(key, |slot| slot.default_agent_model = choice)
    }
}
