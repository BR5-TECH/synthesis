//! Reading the files a pass considers (BMI-FR-03, BMI-FR-04, BMI-FR-09, BMI-FR-26, BMI-FR-28).

use crate::project_scope::ProjectStores;
use std::collections::BTreeMap;
use std::path::Path;

use crate::logging::{log_warn, Domain, BUFFER};
use crate::scanning::{Candidate, CandidateStore};

use super::chunking::without_embedded_data;
use super::{documents, Cut, FileRef, IndexId, IndexSet, PassScope, SourceFile, MAX_READ_BYTES};

/// Read every file the pass should consider.
///
/// BMI-FR-03: the artifact half is the scan's candidate list (ASC-FR-17)
/// filtered to the files carrying a resolved type — this module walks no tree
/// of its own and applies no ignore rule of its own, so it inherits ASC-FR-09's
/// exclusions rather than restating them.
///
/// BMI-FR-04: the task half is one file per task of the active worktree —
/// that task's prompt, a task holding exactly one file (DRS-FR-11) — whatever
/// the task's status.
///
/// DSL-FR-19: the skills half is enumerated in full on every pass whatever the
/// scope, because its folders may be gitignored and so invisible to the scan
/// that drives the other two halves. The built-in skills join it on every pass
/// (DSL-FR-ZUFC).
pub(super) fn collect_sources<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &crate::fs::RootFs,
    scope: PassScope,
    previous: &IndexSet,
) -> (Vec<SourceFile>, Vec<crate::skills::SkillDescriptor>, BTreeMap<String, &'static str>) {
    let mut sources = Vec::new();
    if scope.artifacts {
        let candidates = app.project_store::<CandidateStore>().candidates(root);
        for candidate in candidates.iter() {
            let Some(index) = candidate.artifact_type.and_then(IndexId::for_artifact_type) else {
                continue;
            };
            sources.push(read_artifact(root, candidate, index));
        }
    }
    if scope.tasks {
        // BMI-FR-19: one task is one prompt (DRS-FR-11), so the tasks index
        // holds one document per task rather than one per file. An inconsistent
        // task contributes none: nothing under it is the prompt, and choosing a
        // file to index would be choosing one on the author's behalf
        // (DRS-FR-15).
        for summary in crate::tasks::list_tasks_impl(root).tasks {
            let Ok(prompt) = crate::tasks::require_prompt(root, &summary.id) else {
                continue;
            };
            sources.push(read_task_file(root, &summary.id, &prompt));
        }
    }
    if scope.notes {
        // BMI-FR-28: one document per persisted note, and that document is the
        // note's `body`. The bodies arrive already read (BMI-FR-26) — this
        // module performs no read for them, `.synthesis/notes/` being outside
        // what the scan surfaces and the store being the only thing that
        // decides what belongs here (NTC-FR-24).
        sources.extend(collect_notes(root));
    }
    if scope.documents {
        // BMI-FR-WBKZ: the documents arrive already read, on the channel of
        // `DCL-documents-collection.md`; no read is performed here (BMI-FR-26).
        // BMI-FR-MWFJ: a document whose revision the index holds is not read.
        sources.extend(documents::collect_documents(app, &previous.document_revisions()));
    }

    // DSL-FR-13: the skills index's documents are the descriptors themselves,
    // already read — this module performs no read for them (BMI-FR-26).
    let (mut skills, excluded) = crate::skills::enumerate(root);
    // DSL-FR-ZUFC: the built-in skills join every pass, beside the project
    // skills, in the one registry and the one `skills` index. The registry
    // stays in path order (DSL-FR-15): `builtin:` sorts after every project
    // path, which all start with a `.`.
    let (builtin, not_eligible) = crate::skills::enumerate_builtin();
    skills.extend(builtin);
    // DSL-FR-UYMA: the application ships no such skill, and a test of the build
    // fails when one appears; this record is what tells a reader of the Logs
    // panel when it happened anyway. The folder name is the application's own,
    // never user content.
    for folder in not_eligible {
        log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "built-in skill excluded from the index",
            crate::log_fields! { "builtin" => folder },
        );
    }
    skills.sort_by(|a, b| a.path.cmp(&b.path));
    for skill in &skills {
        sources.push(SourceFile {
            index: IndexId::Skills,
            file: FileRef::artifact(skill.path.clone()),
            text: Ok(skill.document()),
            cut: Cut::Markdown,
            revision: None,
        });
    }
    let exclusions: BTreeMap<String, &'static str> =
        excluded.into_iter().map(|e| (e.path, e.reason)).collect();
    (sources, skills, exclusions)
}

/// DSL-FR-ZUFC: the built-in skills, as the `skills` index's documents.
///
/// They come from the binary, so they are known before any pass has read the
/// disk. [`super::Bm25Indexer::mount`] indexes them at once with this, so a new
/// content root holds the built-in skills from its first moment rather than
/// from the end of its first pass.
pub(super) fn builtin_skill_sources() -> (Vec<SourceFile>, Vec<crate::skills::SkillDescriptor>) {
    let skills = crate::skills::enumerate_builtin().0;
    let sources = skills
        .iter()
        .map(|skill| SourceFile {
            index: IndexId::Skills,
            file: FileRef::artifact(skill.path.clone()),
            text: Ok(skill.document()),
            cut: Cut::Markdown,
            revision: None,
        })
        .collect();
    (sources, skills)
}

/// DSL-FR-24: emit a `WARN` for each skill exclusion that is new, or whose
/// reason changed, since the previous pass.
///
/// An author who wrote a skill and cannot find it has nowhere else to look, so
/// the record has to exist; but it only needs to exist once per time the
/// exclusion actually arises. The path and the reason only — a `SKILL.md` is
/// user content, its reason is a fixed phrase this application chose, and no
/// part of the file itself belongs in a log record.
pub(super) fn log_skill_exclusions<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    previous: &IndexSet,
    exclusions: &BTreeMap<String, &'static str>,
) {
    for (path, reason) in exclusions {
        if previous.skill_exclusion(path) == Some(*reason) {
            continue;
        }
        log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "skill excluded from the index",
            crate::log_fields! {
                "path" => path.clone(),
                "reason" => *reason,
            },
        );
    }
}

pub(super) fn read_artifact(
    root: &crate::fs::RootFs,
    candidate: &Candidate,
    index: IndexId,
) -> SourceFile {
    let file = FileRef::artifact(candidate.path.clone());
    // BMI-FR-26: resolved through the `FSA-filesystem-access.md` gate rather
    // than joined onto the root, so FSA-FR-10's path-escape rejection binds
    // this read too. A candidate path comes from the scan and should already be
    // inside the root; a plain join would read whatever it pointed at if that
    // ever stopped being true.
    let text = match crate::fs::resolve_under(root, &candidate.path) {
        Ok(abs) => read_bounded(root, &abs),
        Err(e) => Err(format!("refused: {e}")),
    };
    SourceFile { index, file, text, cut: Cut::Markdown, revision: None }
}

/// BMI-FR-28: the `notes` index's documents — one per persisted note, each the
/// note's whole `body`.
///
/// Two kinds of note contribute no document rather than a truncated or a partial
/// one, and each is a skip with a `WARN` on the terms of BMI-FR-09 rather than a
/// failure of the pass: one the store could not read (NTC-FR-14), and one whose
/// stored body nonetheless exceeds the 1 KiB the store bounds a note at
/// (NTC-FR-23) — which a file hand-edited or merged outside the application can
/// still be. An author whose note cannot be found has nowhere else to look, so
/// the record has to exist.
pub(super) fn collect_notes(root: &crate::fs::RootFs) -> Vec<SourceFile> {
    let (documents, skipped) = crate::notes::note_documents(root);
    let mut sources: Vec<SourceFile> = documents
        .into_iter()
        .map(|document| SourceFile {
            index: IndexId::Notes,
            file: FileRef::note(document.note_id),
            text: if document.body.len() > crate::notes::MAX_NOTE_BODY_BYTES {
                Err(format!("exceeds the {}-byte note ceiling", crate::notes::MAX_NOTE_BODY_BYTES))
            } else {
                Ok(document.body)
            },
            cut: Cut::Markdown,
            revision: None,
        })
        .collect();
    sources.extend(skipped.into_iter().map(|skip| SourceFile {
        index: IndexId::Notes,
        file: FileRef::note(skip.note_id),
        text: Err(skip.reason.to_string()),
        cut: Cut::Markdown,
        revision: None,
    }));
    sources
}

pub(super) fn read_task_file(root: &crate::fs::RootFs, task_id: &str, path: &str) -> SourceFile {
    let file = FileRef::task(task_id, path);
    let text = match crate::tasks::task_file_abs_path(root, task_id, path) {
        Ok(abs) => read_bounded(root, &abs),
        Err(e) => Err(e),
    };
    SourceFile { index: IndexId::Tasks, file, text, cut: Cut::Markdown, revision: None }
}

/// BMI-FR-09: a file above the size ceiling, or one that does not decode as
/// UTF-8, contributes no chunks. Both come back as a skip reason rather than as
/// a failure, so the pass carries on and completes.
///
/// The reason names the shape of what was refused — a byte count, a decode
/// failure — never the file's contents, which are user content and belong in no
/// log record.
pub(super) fn read_bounded(root: &crate::fs::RootFs, abs: &Path) -> Result<String, String> {
    // The link itself is inspected rather than its target, and a symlink is
    // never read. `resolve_under` enforces confinement only *syntactically* —
    // it rejects a path that climbs out with `..` — but a symlink sitting
    // inside the root can point anywhere on the machine, and `metadata`/`read`
    // follow it. Indexing through one would put another checkout's bytes, or
    // `/etc`'s, into a chunk attributed to a path under this project, and
    // `search` returns a chunk's text verbatim. This is the same refusal
    // `SCC-search.md`'s content read makes on the identical candidate list.
    let link = match root.file_info(abs) {
        Ok(link) => link,
        Err(e) => return Err(format!("unreadable: {e}")),
    };
    if link.kind == crate::fs::EntryKind::Symlink {
        return Err("refusing to index through a symlink".to_string());
    }
    if link.kind != crate::fs::EntryKind::File {
        return Err("not a regular file".to_string());
    }
    if link.size > MAX_READ_BYTES {
        return Err(format!("exceeds the {MAX_READ_BYTES}-byte ceiling"));
    }
    // A pass holds the text of each file, so the bytes of a picture go before the next read.
    root.read_text(abs).map(reduced).map_err(|e| match e {
        crate::fs::FsError::Utf8 { .. } => "not valid UTF-8 text".to_string(),
        other => format!("unreadable: {other}"),
    })
}

/// BMI-FR-XXQG: `text` with no embedded bytes, in no more memory than it needs.
pub(super) fn reduced(text: String) -> String {
    match without_embedded_data(&text) {
        std::borrow::Cow::Borrowed(_) => text,
        std::borrow::Cow::Owned(mut reduced) => {
            reduced.shrink_to_fit();
            reduced
        }
    }
}
