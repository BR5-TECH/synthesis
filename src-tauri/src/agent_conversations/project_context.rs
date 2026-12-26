//! AGC-FR-GLOR: the `project_context` section of a turn on the `project` target.

use super::*;

pub const TAG_PROJECT_CONTEXT: &str = "project_context";

/// AGC-FR-GLOR / CVL-FR-06: the tag vocabulary of a project turn.
pub const PROJECT_INPUT_TAGS: [&str; 3] =
    [TAG_PROJECT_CONTEXT, TAG_DISCUSSION_HISTORY, TAG_CURRENT_COMMENT];

/// How many open changes the section names.
const MAX_NAMED_CHANGES: usize = 20;

pub(super) fn project_section(roots: Roots<'_>) -> InputSection {
    let mut attributes = Vec::new();
    if let Some(name) = roots.worktree.path().file_name() {
        attributes.push(("name".to_string(), name.to_string_lossy().into_owned()));
    }
    let branch = crate::git::branches_for(roots.worktree.path())
        .ok()
        .and_then(|branches| branches.into_iter().find(|b| b.is_current));
    if let Some(branch) = branch {
        attributes.push(("branch".to_string(), branch.name));
    }
    let mut changes = crate::drafts::list_drafts_impl(roots.synthesis).drafts;
    changes.retain(|c| c.status == crate::drafts::DraftStatus::Active);
    changes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    let notes = crate::notes::list_all_notes_in(roots.synthesis, roots.store).len();
    let mut lines = vec![format!("Open changes: {}. Notes: {notes}.", changes.len())];
    lines
        .extend(changes.iter().take(MAX_NAMED_CHANGES).map(|c| format!("- {} ({})", c.name, c.id)));
    if changes.len() > MAX_NAMED_CHANGES {
        lines.push(format!("- and {} more", changes.len() - MAX_NAMED_CHANGES));
    }
    sections::section(TAG_PROJECT_CONTEXT, attributes, lines.join("\n"))
}
