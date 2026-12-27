//! AGC-FR-HFLM, FDS-FR-VZME: the `factory_context` section of a turn on a
//! `factory` target. The builder of AGC-FR-05 adds the section with its first
//! line, and the dispatch fills it with the entries of the Sees list of the
//! target and of the selection of the trigger comment, each with its text. The
//! section holds no text of a source file (FDS-FR-QVZL).

use super::*;

/// AGC-FR-HFLM: the tag of the material of a **factory** turn, in its live part.
pub const TAG_FACTORY_CONTEXT: &str = "factory_context";

/// AGC-FR-HFLM / CVL-FR-06: the tag vocabulary of a factory turn.
pub const FACTORY_INPUT_TAGS: [&str; 3] =
    [TAG_DISCUSSION_HISTORY, TAG_CURRENT_COMMENT, TAG_FACTORY_CONTEXT];

/// The first line of the `factory_context` section.
pub(super) const FACTORY_CONTEXT_LINE: &str =
    "This thread discusses a surface of the Factory. What you see on it follows.";

/// AGC-FR-HFLM: the section as the builder adds it, before the dispatch
/// fills it.
pub(super) fn factory_context_section(discussion: &Discussion) -> InputSection {
    let mut attributes = vec![("thread_id".to_string(), discussion.id.clone())];
    if let DiscussionTarget::Factory { surface, subject } = &discussion.target {
        attributes.push(("surface".to_string(), surface.as_str().to_string()));
        if let Some(subject) = subject {
            attributes.push(("subject".to_string(), subject.clone()));
        }
    }
    sections::section(TAG_FACTORY_CONTEXT, attributes, FACTORY_CONTEXT_LINE.to_string())
}

/// FDS-FR-ZAOO: the selection of the comment that started the turn.
fn selection_of(discussion: &Discussion, trigger: Option<&str>) -> comments::FactorySelection {
    trigger
        .and_then(|id| discussion.comments.iter().find(|c| c.id == id))
        .and_then(|c| c.selection.clone())
        .unwrap_or_default()
}

/// AGC-FR-HFLM, FDS-FR-VZME: fill the `factory_context` section with the
/// entries of the Sees list. The list and the section come from one assembly.
pub(super) fn extend_factory_material<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    trigger: Option<&str>,
    sections: &mut [InputSection],
) {
    let Some((surface, subject)) = origin.factory_target() else { return };
    let Some(section) = sections.iter_mut().find(|s| s.tag == TAG_FACTORY_CONTEXT) else {
        return;
    };
    let selection =
        resolve_origin(roots, origin).map(|d| selection_of(&d, trigger)).unwrap_or_default();
    let effects = crate::factory::orchestrator::effects::LiveEffects;
    let reader = crate::factory::discussions::sees::Reader::new(app, &effects);
    let entries =
        crate::factory::discussions::sees::assemble(&reader, surface, subject, &selection);
    let text = crate::factory::discussions::sees::section_text(&entries);
    let (body, truncated) = sections::bounded(format!("{FACTORY_CONTEXT_LINE}\n\n{text}"));
    section.body = body;
    section.truncated = truncated;
    logging::log_debug(
        app,
        &logging::BUFFER,
        &[Domain::Ai],
        "factory context for a turn",
        log_fields! {
            "surface" => surface.as_str(),
            "entries" => entries.len(),
            "truncated" => truncated,
        },
    );
}
