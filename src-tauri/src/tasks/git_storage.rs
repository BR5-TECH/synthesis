//! What Git is told about task storage (`DRS-task-storage.md` DRS-FR-DGMI,
//! DRS-FR-KORQ, DRS-FR-BKFG, DRS-FR-PEAY, DRS-FR-NXWO, DRS-FR-ZIVL,
//! DRS-FR-WYIN, DRS-FR-JDRY, DRS-FR-XPQI, DRS-FR-QHHY, DRS-FR-HRIB,
//! DRS-FR-VECL, DRS-FR-AFSU).
//!
//! Three things live here, and all are about the repository rather than about
//! a task:
//!
//! - the tasks root's `.gitattributes`, which marks the append-only JSONL logs
//!   for union merge;
//! - the tasks root's `.gitignore`, which keeps the **private task storage**
//!   of each task out of Git (DRS-FR-JDRY); and
//! - which paths under the tasks root a task-event commit of
//!   `PST-project-storage.md` PST-FR-DQZT may name.
//!
//! This module opens no repository, chooses no moment, and writes no commit
//! message. It hands a task event to the one committer the application has
//! and returns.

use crate::fs as fsa;

use super::proof::{PROOF_PAGE_FILE, PROOF_RECORD_FILE};
use super::{
    ASSETS_DIR, CONVERSATION_FILE, FILES_DIR, HISTORY_DIR, PROPOSALS_DIR, PUBLICATION_FILE,
    RECORD_FILE, TASKS_REL,
};

/// DRS-FR-DGMI: the one entry the tasks root's attributes file carries.
///
/// The pattern carries **no slash**, so Git applies it at every depth beneath
/// the tasks root (DRS-FR-PEAY).
const GITATTRIBUTES_ENTRY: &str = "*.jsonl merge=union";

/// The attributes file, relative to the tasks root.
const GITATTRIBUTES_REL: &str = ".gitattributes";

/// The ignore file, relative to the tasks root (DRS-FR-JDRY).
const GITIGNORE_REL: &str = ".gitignore";

/// DRS-FR-JDRY: a directory name shaped like a generated task id,
/// `<11 hex>-<4 hex>-<8 hex>`, as a Git wildmatch.
///
/// Spelled out one character class at a time, because a pattern that matched
/// any name would ignore a tasks folder the author named `history` or
/// `proposals`, and that folder is the author's (DRS-FR-XPQI).
fn task_id_glob() -> String {
    let hex = "[0-9a-fA-F]";
    format!("{}-{}-{}", hex.repeat(11), hex.repeat(4), hex.repeat(8))
}

/// DRS-FR-JDRY: the entries the tasks root's ignore file carries, one per item
/// of private task storage (DRS-FR-ZIVL).
///
/// The leading `**/` reaches a task at any depth, the root included, because
/// a task may be filed in any tasks folder (DRS-FR-29).
fn gitignore_entries() -> Vec<String> {
    let id = task_id_glob();
    [
        format!("{PROPOSALS_DIR}/"),
        format!("{HISTORY_DIR}/"),
        PUBLICATION_FILE.to_string(),
        CONVERSATION_FILE.to_string(),
    ]
    .into_iter()
    .map(|item| format!("**/{id}/{item}"))
    .collect()
}

/// The entries for single files of the history folder. The entry of the whole
/// folder covers them, so they are removed wherever they stand.
fn retired_entries() -> Vec<String> {
    let id = task_id_glob();
    ["journal.toml", "journal.prior"].map(|file| format!("**/{id}/{HISTORY_DIR}/{file}")).into()
}

/// DRS-FR-DGMI / DRS-FR-JDRY: guarantee the tasks root's `.gitattributes` and
/// `.gitignore` carry their entries, preserving every entry already in them
/// (DRS-FR-BKFG).
///
/// The files are **read every time**. Remembering the roots already done would
/// buy a session in which a file cannot come back: a branch switch, a merge, or
/// a `git clean` removes it, and every later write takes the remembered fast
/// path.
pub fn ensure_git_files(root: &fsa::RootFs) -> Result<(), String> {
    ensure_entries(root, GITATTRIBUTES_REL, &[GITATTRIBUTES_ENTRY.to_string()], &[])?;
    ensure_entries(root, GITIGNORE_REL, &gitignore_entries(), &retired_entries())
}

/// DRS-FR-JDRY / DRS-FR-WYIN: [`ensure_git_files`] for a writer of private
/// task storage, which must not fail because of it.
///
/// A proposal, a history entry, or a publication record that landed is not
/// taken back because the ignore file could not be written. The next write
/// tries again, and until then the private file reads as untracked rather than
/// being committed: no commit of the application names it (DRS-FR-VECL).
pub fn ensure_private_ignored(root: &fsa::RootFs) {
    if ensure_git_files(root).is_err() {
        // A fixed message and no error text: the error names the file it
        // could not write, and a record carries no path (PST-FR-KGRW).
        crate::logging::log_warn(
            &crate::logging::Unpublished,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "task ignore rules not written",
            crate::log_fields! { "reason" => "ensure_failed" },
        );
    }
}

/// Append each missing entry to one file beneath the tasks root, leaving the
/// rest of it exactly as it was.
fn ensure_entries(
    root: &fsa::RootFs,
    rel: &str,
    entries: &[String],
    retired: &[String],
) -> Result<(), String> {
    let root = &root.synthesis_root();
    let path = fsa::resolve_under(root, format!("{TASKS_REL}/{rel}")).map_err(|e| e.to_string())?;
    let existing = match root.read_text(&path) {
        Ok(text) => text,
        Err(fsa::FsError::NotFound { .. }) => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let missing: Vec<&String> = entries
        .iter()
        .filter(|entry| !existing.lines().any(|line| line.trim() == entry.as_str()))
        .collect();
    let has_retired = existing.lines().any(|line| retired.iter().any(|r| line.trim() == r));
    if missing.is_empty() && !has_retired {
        return Ok(());
    }
    let mut updated: String = if has_retired {
        existing
            .lines()
            .filter(|line| !retired.iter().any(|r| line.trim() == r))
            .map(|line| format!("{line}\n"))
            .collect()
    } else {
        existing
    };
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    for entry in missing {
        updated.push_str(entry);
        updated.push('\n');
    }
    root.write_text_atomic(&path, &updated).map_err(|e| e.to_string())
}

/// DRS-FR-ZIVL / DRS-FR-VECL: whether a path beneath the tasks root is one a
/// task-event commit for `task_id` may name.
///
/// `rel` is relative to `.synthesis/drafts/`. The tasks root's two Git files
/// are named by every event. Inside a task, an event names the **committed
/// task storage** of that one task alone — `draft.toml`, `files/`, and
/// `assets/` — wherever the task is filed, so a task moved between folders
/// has both of its locations named. A deletion names every path under that
/// task's folder but a transient one, which is how a private file an earlier
/// build committed reaches the repository as a deletion (DRS-FR-PIWL).
pub fn is_task_event_rel(rel: &str, task_id: &str, deletion: bool) -> bool {
    let Some(owned) = segments_of(rel) else {
        return false;
    };
    let segments: Vec<&str> = owned.iter().map(String::as_str).collect();
    match segments.as_slice() {
        [] => false,
        [GITATTRIBUTES_REL] | [GITIGNORE_REL] => true,
        _ => (0..segments.len().saturating_sub(1)).any(|index| {
            segments[index] == task_id && {
                let rest = &segments[index + 1..];
                if deletion {
                    !rest.iter().any(|name| is_transient_name(name))
                } else {
                    is_committed_inside_task(rest)
                }
            }
        }),
    }
}

/// A path's segments, in one spelling, or `None` for a path that climbs out.
fn segments_of(rel: &str) -> Option<Vec<String>> {
    let rel = rel.replace('\\', "/");
    let segments: Vec<String> = rel
        .split('/')
        .filter(|segment| !segment.is_empty() && *segment != ".")
        .map(str::to_string)
        .collect();
    if segments.iter().any(|segment| segment == "..") {
        return None;
    }
    Some(segments)
}

/// DRS-FR-ZIVL: whether a name is one of the transient ones this application
/// writes on its way to a durable file.
///
/// The atomic write's `.<name>.tmp.<pid>.<nanos>`, recognised by the predicate
/// the scan already recognises it by, and the `.<name>.synthesis-rename` a
/// case-only rename parks an entry under (`crate::tasks`).
fn is_transient_name(name: &str) -> bool {
    crate::scanning::is_atomic_tmp_name(name)
        || (name.starts_with('.') && name.ends_with(".synthesis-rename"))
}

/// DRS-FR-ZIVL: whether a path inside one task's folder is **committed task
/// storage**: the record, the prompt, the images, and the stored proof. The proposals, the
/// history, the publication store, and the conversation log are private task
/// storage and are named by no commit but a deletion (DRS-FR-WYIN).
fn is_committed_inside_task(rest: &[&str]) -> bool {
    if rest.iter().any(|name| is_transient_name(name)) {
        return false;
    }
    match rest {
        [] => false,
        [RECORD_FILE | PROOF_PAGE_FILE | PROOF_RECORD_FILE] => true,
        [folder, rest @ ..] => !rest.is_empty() && matches!(*folder, FILES_DIR | ASSETS_DIR),
    }
}

#[cfg(test)]
mod tests;
