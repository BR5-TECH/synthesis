//! HLI-FR-LDDU: `"hld index changed"` on a change of an HLD file. The project
//! watcher (`ASC-artifact-scanning.md` ASC-FR-15) hands each batch of changed
//! paths here, so a write by the application and a write by another process
//! both reach the event. A change of `project.toml` can change the HLD files
//! of the settings, so it emits the event too.

use tauri::{AppHandle, Runtime};

use crate::fs::RootFs;
use crate::project_scope::events::EmitToProject as _;
use crate::project_settings::factory_settings::load_factory_settings_from;
use crate::scanning;

use super::{DEFAULT_HLD_PATH, HLD_INDEX_CHANGED};

/// The project-relative path of the project-public settings.
const PROJECT_TOML: &str = ".synthesis/project.toml";

/// HLI-FR-LDDU: whether a batch of changed project-relative paths touches the
/// index: an HLD file of the settings or a specification (written, created, or
/// removed), or the settings file. Where the settings cannot be read, the HLD file is the
/// default one.
pub fn touches_index(root: &RootFs, changed: &[String]) -> bool {
    if changed.is_empty() {
        return false;
    }
    if changed.iter().any(|p| p == PROJECT_TOML) {
        return true;
    }
    // HLI-FR-MNWL: with the setting unset, the default file counts whether
    // it exists or not, so its creation and its removal both emit.
    let record = load_factory_settings_from(root).unwrap_or_default();
    let files = record.hld_paths.unwrap_or_else(|| vec![DEFAULT_HLD_PATH.to_string()]);
    if changed.iter().any(|p| files.iter().any(|f| f == p)) {
        return true;
    }
    let mut documents = changed.iter().filter(|p| p.ends_with(".md")).peekable();
    if documents.peek().is_none() {
        return false;
    }
    let assignments = scanning::load_assignments(root);
    documents.any(|p| {
        !super::specs::in_openspec_change(p)
            && scanning::classify_path(root, p, &assignments).0
                == Some(scanning::ArtifactType::Spec)
    })
}

/// HLI-FR-LDDU: emit `"hld index changed"` where the batch touches the index, or
/// where the types of the files changed, because the type says which file is a
/// specification.
/// Called from the project watcher.
pub fn note_changed_paths<R: Runtime>(
    app: &AppHandle<R>,
    root: &RootFs,
    changed: &[String],
    types_changed: bool,
) {
    if types_changed || touches_index(root, changed) {
        let _ = app.emit_project(HLD_INDEX_CHANGED, serde_json::json!({}));
    }
}
