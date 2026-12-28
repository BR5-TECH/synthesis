//! The tools that read a change or a note by its id
//! (`SBS-synthesis-branch-storage.md` SBS-FR-VOTB, `TLC-tool-conventions.md`
//! TLC-FR-13).

use super::*;
use crate::agent_conversations::DocumentBudget;
use crate::tools::ToolRefusal;

type Outcome = Result<(), ToolRefusal>;

/// One call of each tool in `session`: its name, and whether it gave a result.
fn calls(
    handle: &tauri::AppHandle<tauri::test::MockRuntime>,
    session: &str,
    change: &str,
) -> [(&'static str, Outcome); 4] {
    let empty = || ToolRefusal::DraftNotFound;
    let read = draft_read::DraftReadTool::new(handle.clone(), session);
    let search = draft_search::DraftSearchTool::new(handle.clone(), session);
    let notes = note_search::NoteSearchTool::new(handle.clone(), session);
    let measure = measure_document::MeasureDocumentTool::new(
        handle.clone(),
        session,
        DocumentBudget::default_window(),
    );
    [
        (
            draft_read::NAME,
            block_on(read.call(draft_read::ReadDraftArgs {
                draft_id: change.into(),
                offset: None,
                limit: None,
            }))
            .map(|_| ()),
        ),
        (
            draft_search::NAME,
            block_on(
                search
                    .call(draft_search::DraftSearchArgs { query: "teardown".into(), limit: None }),
            )
            .and_then(|out| (!out.drafts.is_empty()).then_some(()).ok_or_else(empty)),
        ),
        (
            note_search::NAME,
            block_on(
                notes.call(note_search::NoteSearchArgs { query: "teardown".into(), limit: None }),
            )
            .and_then(|out| (!out.notes.is_empty()).then_some(()).ok_or_else(empty)),
        ),
        (
            measure_document::NAME,
            block_on(measure.call(measure_document::MeasureDocumentArgs {
                path: None,
                draft_id: Some(change.into()),
            }))
            .map(|_| ()),
        ),
    ]
}

// SBS-FR-VOTB, RDT-FR-14, DST-FR-16, NST-FR-15, MDT-FR-OPKM: each tool finds a
// change or a note in a store that the agent session does not reach. It answers
// only while the session is open, and with no project it gives the shared refusal
// and not an empty list.
#[test]
fn a_change_and_a_note_are_read_only_while_the_session_is_open() {
    let fixture = empty_project();
    let (root, _store) = mount_with_store(&fixture.app);
    let session = agent_session(&fixture.app, root.path(), "stored-root");
    let created = crate::drafts::create_draft_at_root(&root, Some("probe")).unwrap().draft;
    let prompt = created.prompt_path.expect("a prompt");
    crate::drafts::save_draft_file_impl(&root, &created.id, &prompt, "# Teardown\n").unwrap();
    crate::notes::create_note_in(
        &root,
        crate::notes::NoteScope::Project,
        "the teardown is slow".into(),
        None,
        None,
        "2026-01-01T00:00:00Z",
    )
    .unwrap();
    fixture.reindex();

    for (tool, outcome) in calls(&fixture.handle(), &session, &created.id) {
        assert_eq!(outcome, Ok(()), "{tool} in an open session");
    }

    fixture.app.state::<crate::fs::FsAccessState>().close_agent_session(&session);
    let closed = closed_project();
    for (state, outcomes) in [
        ("ended session", calls(&fixture.handle(), &session, &created.id)),
        ("no project", calls(closed.handle(), &session, &created.id)),
    ] {
        for (tool, outcome) in outcomes {
            let refusal = outcome.expect_err(tool);
            assert_eq!(refusal, ToolRefusal::NoProjectOpen, "{tool}, {state}");
            assert!(!refusal.retryable(), "no argument opens a project");
        }
    }
}
