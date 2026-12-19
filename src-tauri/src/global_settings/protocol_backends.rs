//! The protocol agent backend registry of the user-global store
//! (GSS-FR-QBNL). One part of `global_settings.rs`.
//!
//! `crate::agent_protocols` owns every rule on a record; this module stores
//! the records as given.

use super::GlobalSettingsStore;
use crate::agent_protocols::ProtocolBackendRecord;

impl GlobalSettingsStore {
    /// GSS-FR-QBNL: the stored backend records. Empty for a store written
    /// before the registry existed.
    pub fn load_protocol_registry(&self) -> Result<Vec<ProtocolBackendRecord>, String> {
        let state = self.lock()?;
        Ok(state.protocol_backends.clone())
    }

    /// GSS-FR-QBNL: replace the whole registry and persist. A whole-list write,
    /// so a removal is not mistaken for an omission.
    pub fn save_protocol_registry(
        &self,
        backends: Vec<ProtocolBackendRecord>,
    ) -> Result<(), String> {
        let mut state = self.lock()?;
        state.protocol_backends = backends;
        self.persist(&state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_protocols::{
        A2aCardSummary, CardInterface, CardSkill, Protocol, StageBinding, Stages, StoredAuth,
        Transport,
    };

    fn record() -> ProtocolBackendRecord {
        let mut auth = StoredAuth::of_kind("oauth_device");
        auth.other.insert("issuer".into(), toml::Value::String("https://id.example".into()));
        ProtocolBackendRecord {
            id: "pab-1".into(),
            name: "Remote coder".into(),
            protocol: Protocol::A2a,
            transport: Transport::A2aJsonrpc,
            url: Some("https://agent.example".into()),
            masked_hint: Some("wxyz".into()),
            warnings: vec!["auth_scheme_mismatch".into()],
            verified_at: Some("2026-12-18T10:00:00Z".into()),
            auth,
            stages: Stages {
                work: Some(StageBinding { skill_id: Some("code".into()) }),
                review: None,
            },
            card: Some(A2aCardSummary {
                name: "Coder".into(),
                streaming: true,
                interface: CardInterface {
                    url: "https://agent.example/rpc".into(),
                    protocol_version: "1.0".into(),
                    tenant: None,
                },
                skills: vec![CardSkill { id: "code".into(), ..CardSkill::default() }],
                ..A2aCardSummary::default()
            }),
            ..ProtocolBackendRecord::default()
        }
    }

    // GSS-FR-QBNL / PAB-FR-TNCH / PAB-FR-QXIR: the registry persists across a
    // reload in the user-global file, an unknown auth kind keeps every field it
    // carries, and the file holds no secret.
    #[test]
    fn protocol_registry_round_trips_through_the_user_global_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthesis.toml");
        let store = GlobalSettingsStore::with_path(path.clone());
        assert!(store.load_protocol_registry().unwrap().is_empty());
        store.save_protocol_registry(vec![record()]).unwrap();

        let reloaded = GlobalSettingsStore::with_path(path.clone());
        assert_eq!(reloaded.load_protocol_registry().unwrap(), vec![record()]);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("oauth_device"));
        assert!(!text.to_lowercase().contains("secret"));

        reloaded.save_protocol_registry(Vec::new()).unwrap();
        let emptied = GlobalSettingsStore::with_path(path);
        assert!(emptied.load_protocol_registry().unwrap().is_empty());
    }
}
