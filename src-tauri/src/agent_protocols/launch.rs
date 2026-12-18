//! The material of one turn (PAB-FR-OGPT).

use super::*;
use crate::agentic::SecretString;

/// What one turn of a protocol backend needs. It has no `Serialize`, no
/// `Deserialize`, and a `Debug` that renders no secret, no URL, no image, no
/// command, and no env value (PAB-FR-OGPT, PAB-FR-MYFC).
pub struct ProtocolLaunch {
    pub record: ProtocolBackendRecord,
    /// The bearer secret of a `bearer` backend.
    pub bearer: Option<SecretString>,
}

impl std::fmt::Debug for ProtocolLaunch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProtocolLaunch")
            .field("id", &self.record.id)
            .field("protocol", &self.record.protocol)
            .field("transport", &self.record.transport)
            .field("has_bearer", &self.bearer.is_some())
            .finish()
    }
}

/// PAB-FR-OGPT: the record and, for a `bearer` backend, its secret. No Tauri
/// command; only the two executors call it.
pub fn resolve_protocol_backend_launch(
    store: &GlobalSettingsStore,
    secrets: &dyn SecretStore,
    id: &str,
) -> Result<ProtocolLaunch, String> {
    let records = store.load_protocol_registry()?;
    let record = records.into_iter().find(|r| r.id == id).ok_or(ERR_NOT_FOUND)?;
    if !record.auth.is_known() {
        return Err(ERR_AUTH_UNSUPPORTED.into());
    }
    if record.verified_at.is_none() {
        return Err(ERR_NOT_VERIFIED.into());
    }
    let bearer = if record.auth.is_bearer() {
        match secrets.get(&record.id) {
            Ok(Some(secret)) => Some(SecretString::new(secret)),
            Ok(None) => return Err(ERR_TOKEN_MISSING.into()),
            Err(_) => return Err(ERR_KEYCHAIN_UNAVAILABLE.into()),
        }
    } else {
        None
    };
    Ok(ProtocolLaunch { record, bearer })
}
