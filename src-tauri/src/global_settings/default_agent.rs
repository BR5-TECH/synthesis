//! The default agent record and its model in one project (GSS-FR-MFNJ,
//! GSS-FR-VQCW).

use super::{GlobalSettingsStore, PersistedState};
use crate::agents::default_agent::{take_from_personal, DefaultAgentRecord, ProjectModel};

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

    pub fn save_default_agent_record(&self, record: DefaultAgentRecord) -> Result<(), String> {
        let mut state = self.lock()?;
        state.default_agent = Some(record);
        self.persist(&state)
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
