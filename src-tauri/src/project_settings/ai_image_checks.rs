//! The AI image checks of the project-local store (PSS-FR-KWIM): one entry per
//! provider, normalised base URL, and model id, with the result of the last
//! image check of that model (`AAP-ai-api-integrations.md` AAP-FR-VKMX).

use serde::{Deserialize, Serialize};

use super::{load_local, update_local};

/// PSS-FR-KWIM: the key of the section in `.synthesis/local.toml`.
pub const AI_IMAGE_CHECKS_KEY: &str = "aiImageChecks";

/// AAP-FR-QDLE: what an image check found.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ImageCheckResult {
    Supported,
    Unsupported,
}

/// The `ModelImageCheck` of the AAP contract surface: the stored result of one
/// image check.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelImageCheck {
    pub provider: String,
    pub base_url: String,
    pub model_id: String,
    pub result: ImageCheckResult,
    pub checked_at: String,
    /// AAP-FR-HNRT: false where the author stops images for this model.
    /// Always false for `unsupported`.
    pub images_enabled: bool,
}

impl ModelImageCheck {
    /// Whether this entry is the one of that provider, base URL, and model.
    pub fn is_for(&self, provider: &str, base_url: &str, model_id: &str) -> bool {
        self.provider == provider && self.base_url == base_url && self.model_id == model_id
    }
}

/// PSS-FR-KWIM: the stored image checks. An entry of another shape is ignored
/// and costs only itself.
pub fn load_ai_image_checks(root: &crate::fs::RootFs) -> Vec<ModelImageCheck> {
    entries(load_local(root).get(AI_IMAGE_CHECKS_KEY))
}

fn entries(section: Option<&toml::Value>) -> Vec<ModelImageCheck> {
    section
        .and_then(toml::Value::as_array)
        .map(|list| list.iter().filter_map(|v| v.clone().try_into().ok()).collect())
        .unwrap_or_default()
}

/// AAP-FR-QDLE: store `check` in place of the entry of the same key.
pub fn save_ai_image_check(
    root: &crate::fs::RootFs,
    check: &ModelImageCheck,
) -> Result<(), String> {
    change_ai_image_checks(root, |checks| {
        checks.retain(|c| !c.is_for(&check.provider, &check.base_url, &check.model_id));
        checks.push(check.clone());
        Ok(())
    })
}

/// AAP-FR-HNRT: set `images_enabled` of the stored `supported` entry of that
/// key. `Ok(None)` where no such entry is stored, and nothing is written then.
pub fn set_ai_image_check_enabled(
    root: &crate::fs::RootFs,
    provider: &str,
    base_url: &str,
    model_id: &str,
    enabled: bool,
) -> Result<Option<ModelImageCheck>, String> {
    let mut changed = None;
    change_ai_image_checks(root, |checks| {
        let Some(check) = checks.iter_mut().find(|c| {
            c.is_for(provider, base_url, model_id) && c.result == ImageCheckResult::Supported
        }) else {
            return Err(NOTHING_TO_CHANGE.to_string());
        };
        check.images_enabled = enabled;
        changed = Some(check.clone());
        Ok(())
    })
    .or_else(|e| if e == NOTHING_TO_CHANGE { Ok(()) } else { Err(e) })?;
    Ok(changed)
}

/// An internal marker that stops `update_local` before it writes anything.
const NOTHING_TO_CHANGE: &str = "ai_image_check_nothing_to_change";

/// PSS-FR-GHXF: one read-modify-write of the section. Entries of another shape
/// are dropped on the write, and every other section stays as it is.
fn change_ai_image_checks(
    root: &crate::fs::RootFs,
    change: impl FnOnce(&mut Vec<ModelImageCheck>) -> Result<(), String>,
) -> Result<(), String> {
    update_local(root, |config| {
        let mut checks = entries(config.get(AI_IMAGE_CHECKS_KEY));
        change(&mut checks)?;
        let value = toml::Value::try_from(&checks)
            .map_err(|e| format!("failed to encode the ai image checks: {e}"))?;
        config.insert(AI_IMAGE_CHECKS_KEY.to_string(), value);
        Ok(())
    })
}
