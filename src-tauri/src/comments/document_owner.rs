//! The document owner (CMS-FR-LHUM): one document of the Documents collection,
//! by its document id.
//!
//! Its logs live in the store's `comments/documents/<document-id>/`
//! (CMS-FR-RJWN): `fragments.jsonl` holds every fragment discussion and
//! `discussion.jsonl` every whole-document discussion. A subfolder of the
//! comments folder, so the top-level walk of the artifact logs steps over it.

use super::*;

/// CMS-FR-RJWN: the folder of one document owner, behind the FSA-FR-10 escape
/// gate. CMS-FR-NORF: an id of any other form is refused before it becomes a
/// path.
pub(super) fn document_comments_dir(
    root: &crate::fs::RootFs,
    document_id: &str,
) -> Result<PathBuf, String> {
    if !is_document_id(document_id) {
        return Err(ERR_DOCUMENT_NOT_FOUND.to_string());
    }
    fsa::resolve_under(root, format!("{COMMENTS_REL}/{DOCUMENTS_SUBDIR}/{document_id}"))
        .map_err(|e| e.to_string())
}

/// The events of one log of a document owner. No log yet is no events.
fn read_document_log(root: &crate::fs::RootFs, document_id: &str, name: &str) -> Vec<Event> {
    let Ok(dir) = document_comments_dir(root, document_id) else {
        return Vec::new();
    };
    let Ok(path) = fsa::resolve_under(dir, name) else {
        return Vec::new();
    };
    root.read_text(&path).map(|text| parse_events(&text)).unwrap_or_default()
}

/// CMS-FR-RJWN: every fragment discussion of one document.
pub fn list_document_fragment_discussions_in(
    root: &crate::fs::RootFs,
    document_id: &str,
) -> Vec<Discussion> {
    let events = read_document_log(root, document_id, DOCUMENT_FRAGMENTS_LOG_NAME);
    fold_events_for(FoldTarget::DocumentFragment { document_id }, events)
}

/// CMS-FR-RJWN: every whole-document discussion of one document, in the order
/// they were begun.
pub fn fold_document_discussion(root: &crate::fs::RootFs, document_id: &str) -> Vec<Discussion> {
    let events = read_document_log(root, document_id, DISCUSSION_LOG_NAME);
    fold_events_for(FoldTarget::DocumentDiscussion { document_id }, events)
}

/// CMS-FR-VETN: every document id the store holds conversation storage for, in
/// a stable order. A folder whose name is not a document id is skipped.
pub fn stored_document_owners(root: &crate::fs::RootFs) -> Vec<String> {
    let Ok(dir) = fsa::resolve_under(root, format!("{COMMENTS_REL}/{DOCUMENTS_SUBDIR}")) else {
        return Vec::new();
    };
    let Ok(entries) = root.list_dir(&dir) else {
        return Vec::new();
    };
    let mut ids: Vec<String> =
        entries.into_iter().map(|e| e.name).filter(|name| is_document_id(name)).collect();
    ids.sort();
    ids
}

/// CMS-FR-NORF: a command that receives a document target refuses an id that is
/// not of the document id form, before it resolves a path. Every other target
/// passes.
pub fn require_document_id(target: &DiscussionTarget) -> Result<(), String> {
    match target.document_owner() {
        Some(document_id) if !is_document_id(document_id) => {
            Err(ERR_DOCUMENT_NOT_FOUND.to_string())
        }
        _ => Ok(()),
    }
}

/// CMS-FR-NORF / CMS-FR-GGQZ: a discussion of a document owner is opened only
/// where the id is of the document id form and `in_collection` finds it in the
/// collection of the open project. Every other target passes.
pub fn require_document_owner(
    target: &DiscussionTarget,
    in_collection: impl Fn(&str) -> bool,
) -> Result<(), String> {
    require_document_id(target)?;
    match target.document_owner() {
        Some(document_id) if !in_collection(document_id) => Err(ERR_DOCUMENT_NOT_FOUND.to_string()),
        _ => Ok(()),
    }
}

/// CMS-FR-VETN: every discussion of every stored document owner. The owner is
/// unavailable where its id is not in `available`, the available documents of
/// the collection.
pub(super) fn document_owner_items(
    root: &crate::fs::RootFs,
    available: &std::collections::HashSet<String>,
) -> Vec<DiscussionListItem> {
    let mut out = Vec::new();
    for document_id in stored_document_owners(root) {
        let owner_unavailable = !available.contains(&document_id);
        let target = DiscussionTarget::Document { document_id };
        for discussion in list_discussions_in(root, &target) {
            out.push(DiscussionListItem { discussion, owner_unavailable });
        }
    }
    out
}

/// CMS-FR-61: one document discussion by id alone, by a walk of the stored
/// document owners.
pub(super) fn locate_document_discussion(
    root: &crate::fs::RootFs,
    discussion_id: &str,
) -> Option<Discussion> {
    stored_document_owners(root).into_iter().find_map(|document_id| {
        let target = DiscussionTarget::Document { document_id };
        locate_discussion_of(root, &target, discussion_id)
    })
}
