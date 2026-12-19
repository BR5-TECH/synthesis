//! The reasoning descriptor of an `anthropic` or `openai` model (AAP-FR-HTRQ).
//!
//! The framework's model catalog knows which effort levels each model takes and
//! whether reasoning can be turned off. The descriptor is read from it, so the
//! editor never offers a level that the framework would refuse to send.

use rig::catalog::{Catalog, ModelSpec};
use rig::completion::Effort;

use crate::ai_shared::{ModelOption, ModelReasoning};

/// AAP-FR-HTRQ: the levels of a model that has no catalog entry.
const FALLBACK_EFFORTS: [&str; 3] = ["low", "medium", "high"];

/// Whether `provider` takes its model descriptors from the framework catalog.
pub fn takes_catalog_reasoning(provider: &str) -> bool {
    matches!(provider, "anthropic" | "openai")
}

/// The catalog entry of a model: by exact id or, as the framework looks a model
/// up when it writes a request, as a dated snapshot of a listed id, so
/// `claude-haiku-4-5-20251001` finds `claude-haiku-4-5`. The longest listed
/// prefix before a `-20` wins.
fn catalog_entry(provider: &str, model_id: &str) -> Option<&'static ModelSpec> {
    let catalog = Catalog::builtin();
    catalog.resolve(&format!("{provider}/{model_id}")).or_else(|| {
        model_id
            .match_indices("-20")
            .filter_map(|(at, _)| catalog.resolve(&format!("{provider}/{}", model_id.get(..at)?)))
            .last()
    })
}

fn effort_name(effort: &Effort) -> String {
    effort.as_str().to_string()
}

/// AAP-FR-HTRQ: the descriptor of one model, or `None` where the model takes no
/// effort level.
pub fn catalog_reasoning(provider: &str, model_id: &str) -> Option<ModelReasoning> {
    let mandatory_without_entry = provider == "openai";
    let Some(spec) = catalog_entry(provider, model_id) else {
        return Some(ModelReasoning {
            mandatory: mandatory_without_entry,
            default_enabled: None,
            supported_efforts: Some(FALLBACK_EFFORTS.iter().map(|e| e.to_string()).collect()),
            default_effort: None,
        });
    };
    let support = &spec.reasoning;
    if support.levels.is_empty() {
        return None;
    }
    Some(ModelReasoning {
        mandatory: !support.can_disable,
        default_enabled: None,
        supported_efforts: Some(support.levels.iter().map(effort_name).collect()),
        default_effort: support.default.as_ref().map(effort_name),
    })
}

/// AAP-FR-HTRQ: give every model of the list its descriptor. The reasoning that
/// the list itself reports does not change it.
pub fn with_catalog_reasoning(provider: &str, models: Vec<ModelOption>) -> Vec<ModelOption> {
    models
        .into_iter()
        .map(|m| {
            let reasoning = catalog_reasoning(provider, &m.id);
            m.with_reasoning(reasoning)
        })
        .collect()
}
