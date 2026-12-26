//! Tests for the recording of a prompt change proposal (PCP-FR-01 … PCP-FR-09).

use super::accepting::{seal_comment_log, unseal_comment_log};
use super::*;

// ---------------------------------------------------------------------------
// Recording (PCP-FR-01 … PCP-FR-09)
// ---------------------------------------------------------------------------

#[test]
fn a_recording_writes_two_files_beside_the_project_and_touches_no_artifact() {
    // PCP-FR-01, PCP-FR-02, PCP-FR-CNVT.
    let f = Fixture::new();
    let proposal = f.pending();

    assert_eq!(
        f.folder_files(),
        vec![format!("{}.hunks", proposal.id), format!("{}.toml", proposal.id),],
        "a proposal at rest is a record and a hunk document, and nothing else",
    );
    assert_eq!(
        candidate_for_test(&f.root, &proposal.id).unwrap(),
        PROPOSED,
        "the hunks give the proposed text",
    );
    assert_eq!(f.artifact_body(), ORIGINAL, "the artifact is untouched");
    // PCP-FR-02: registered through `ensure_gitignored` when the folder is
    // created, so `git status` never sees a candidate. The entry is **anchored**
    // (FSA-FR-08): unanchored it would also exclude every draft's own
    // `proposals/` folder, which is committed draft-owned storage (per
    // `DRS-draft-storage.md` DRS-FR-04, `DCP-draft-change-proposals.md`
    // DCP-FR-02).
    let ignore = std::fs::read_to_string(f.root.path().join(".synthesis/.gitignore"))
        .expect("the ignore file");
    assert!(
        ignore.lines().any(|line| line.trim() == "/proposals/"),
        "the proposals folder is gitignored: {ignore:?}",
    );
}

#[test]
fn the_folder_comes_into_being_with_the_first_write_that_needs_it() {
    // PCP-FR-01: a project nobody has proposed a change in holds no such folder.
    let f = Fixture::new();
    assert!(!f.dir().exists(), "no folder before the first proposal");
    f.pending();
    assert!(f.dir().is_dir());
}

#[test]
fn an_artifact_carries_one_pending_proposal_at_a_time() {
    // PCP-FR-04, PCP-FR-07.
    let f = Fixture::new();
    let first = f.pending();
    let before = f.discussion().comments.len();

    assert_eq!(
        f.propose("# Review\n\nAnother version entirely.\n"),
        Err(RecordRefusal::ProposalPending),
    );
    assert_eq!(f.folder_files().len(), 2, "no second proposal was written",);
    assert_eq!(f.discussion().comments.len(), before, "the conversation gained no line",);

    f.decline(&first.id).expect("declined");
    f.propose("# Review\n\nAnother version entirely.\n")
        .expect("a decided proposal frees the slot");

    // …and the rule is per artifact.
    let other = "prompts/other.md";
    write_file(&f.root, other, "# Other\n");
    assign(&f.root, &[(PROMPT, ArtifactType::Prompt), (other, ArtifactType::Prompt)]);
    f.propose_against(other, "# Other\n\nBetter.\n").expect("a second artifact has its own slot");
}

#[test]
fn no_tauri_command_records_a_proposal() {
    // PCP-FR-05: the recording path is internal, so no frontend call
    // can forge a proposal or attribute one to an agent.
    const LIB: &str = include_str!("../../lib.rs");
    assert!(
        !LIB.contains("record_prompt_proposal"),
        "the recording path is absent from the handler registry",
    );
    const MODULE: &str = include_str!("../commands.rs");
    let module = MODULE.replace("#[project_scope_macros::blocking_command]", "#[tauri::command]");
    let commands: Vec<&str> = module
        .split("#[tauri::command")
        .skip(1)
        .filter_map(|tail| tail.split("pub fn ").nth(1))
        .filter_map(|tail| tail.split('<').next())
        .filter_map(|name| name.split('(').next())
        .collect();
    assert_eq!(
        commands,
        vec![
            "list_prompt_change_proposals",
            "load_prompt_change_proposal_hunks",
            "accept_prompt_change_hunk",
            "accept_prompt_change_hunks",
            "reject_prompt_change_hunk",
            "set_prompt_change_hunk_discussing",
            "edit_prompt_change_hunk",
            "decline_prompt_change_proposal",
            "complete_prompt_change_decision",
        ],
        "these eight and no route that records or accepts an agent participant",
    );
}

#[test]
fn a_recording_posts_one_comment_carrying_one_prompt_proposal_attachment() {
    // PCP-FR-05, CMS-FR-66.
    let f = Fixture::new();
    let before = f.discussion().comments.len();
    let proposal = f.pending();

    let thread = f.discussion();
    assert_eq!(thread.comments.len(), before + 1);
    let posted = thread.comments.last().expect("the agent's comment");
    assert_eq!(posted.id, proposal.comment_id);
    assert_eq!(
        posted.body, "The instructions bury the important step.",
        "the body is the rationale and nothing else",
    );
    assert_eq!(posted.attachments.len(), 1);
    match &posted.attachments[0] {
        comments::Attachment::PromptProposal { proposal_id, artifact_id, path, .. } => {
            assert_eq!(proposal_id, &proposal.id);
            assert_eq!(artifact_id, PROMPT);
            assert_eq!(path, PROMPT);
        }
        other => panic!("expected a prompt proposal reference, got {other:?}"),
    }
    assert_eq!(posted.author, agent(), "posted through the agent write path");
    assert_eq!(proposal.thread_id, f.thread_id);
}

#[test]
fn a_recording_whose_append_fails_leaves_nothing_behind() {
    // PCP-FR-06: a resolved thread is the append that cannot happen.
    let f = Fixture::new();
    f.resolve_conversation();
    let before = f.discussion().comments.len();
    assert_eq!(f.propose(PROPOSED), Err(RecordRefusal::ThreadResolved));
    assert!(f.folder_files().is_empty(), "neither the record nor the candidate remains",);
    assert_eq!(f.discussion().comments.len(), before);
}

// PPC-FR-DKUP, PPC-FR-TOFM, PCP-FR-06: a recording of two files makes one
// proposal for each and one comment with both, in the given order. A file that
// is refused is named by its place, and a comment that can not be appended
// removes every file of the recording.
#[test]
fn a_recording_of_two_files_is_one_act() {
    const OTHER: &str = "prompts/another.md";
    let f = Fixture::new();
    write_file(&f.root, OTHER, "# Another\n");
    assign(&f.root, &[(PROMPT, ArtifactType::Prompt), (OTHER, ArtifactType::Prompt)]);
    let record = |second: &str, text: &str| {
        let document = |artifact_id, text| ProposedDocument {
            artifact_id,
            change: ProposedChange::Content(text),
        };
        let documents = [document(PROMPT, PROPOSED), document(second, text)];
        let (thread_id, agent) = (&f.thread_id, &agent());
        let new = NewPromptProposals { documents: &documents, rationale: "why", agent, thread_id };
        record_prompt_proposals(&f.handle(), &f.root, &f.root, new)
    };
    let before = f.discussion().comments.len();
    let refused = |index, refusal| Err(DocumentRefusal { index, refusal });
    assert_eq!(record("none.md", "x"), refused(Some(1), RecordRefusal::ArtifactNotFound));
    assert_eq!(record(OTHER, "# Another\n"), refused(Some(1), RecordRefusal::NoChange));
    assert_eq!(record(PROMPT, "x"), refused(None, RecordRefusal::NotRecorded));
    let seal = seal_comment_log(&f);
    let failed = record(OTHER, "# A better one\n");
    unseal_comment_log(&f, seal);
    assert_eq!(failed, refused(None, RecordRefusal::NotRecorded));
    assert!(f.folder_files().is_empty(), "{:?}", f.folder_files());
    assert_eq!(f.discussion().comments.len(), before);

    let recorded = record(OTHER, "# A better one\n").expect("recorded");
    let thread = f.discussion().comments;
    assert_eq!(thread.len(), before + 1);
    let named: Vec<(&str, &str)> = thread
        .last()
        .unwrap()
        .attachments
        .iter()
        .map(|a| match a {
            Attachment::PromptProposal { proposal_id, path, .. } => (&**proposal_id, &**path),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(named, [(&*recorded[0].id, PROMPT), (&*recorded[1].id, OTHER)]);
    assert!(recorded.iter().all(|r| r.comment_id == thread.last().unwrap().id));
}

#[test]
fn a_recording_whose_candidate_cannot_be_written_appends_nothing() {
    // PCP-FR-06 second clause / PCP-FR-06: a call that could not write the
    // candidate appends no comment, and the folder holds nothing from it.
    let f = Fixture::new();
    let before = f.discussion().comments.len();
    let synthesis = f.root.path().join(".synthesis");
    let restore = std::fs::metadata(&synthesis).expect("dir").permissions();
    let mut sealed = restore.clone();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        sealed.set_mode(0o500);
    }
    #[cfg(not(unix))]
    sealed.set_readonly(true);
    std::fs::set_permissions(&synthesis, sealed).expect("seal");

    let refused = f.propose(PROPOSED);
    std::fs::set_permissions(&synthesis, restore).expect("unseal");

    assert_eq!(refused, Err(RecordRefusal::NotRecorded));
    assert_eq!(f.discussion().comments.len(), before, "no comment was appended");
    assert!(f.folder_files().is_empty());
    assert_eq!(f.artifact_body(), ORIGINAL);
}

#[test]
fn two_recordings_racing_one_artifact_leave_exactly_one_proposal() {
    // PCP-FR-04: the check and the writes that follow it are **serialised per
    // artifact**, because several turns are in flight at once (AGC-FR-03) and
    // two agents asked about one file can otherwise both pass the check —
    // leaving the project holding two undecided proposals, of which only one is
    // reachable from any surface while the other holds the slot.
    let f = Fixture::new();
    let outcomes: Vec<Result<PromptChangeProposal, RecordRefusal>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|n| {
                let handle = f.handle();
                let root = f.root.clone();
                let thread_id = f.thread_id.clone();
                scope.spawn(move || {
                    record_prompt_proposal(
                        &handle,
                        &root,
                        &root,
                        NewPromptProposal {
                            artifact_id: PROMPT,
                            change: ProposedChange::Content(&format!("# Review\n\nVersion {n}.\n")),
                            rationale: "why",
                            agent: &agent(),
                            thread_id: &thread_id,
                        },
                    )
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("joined")).collect()
    });

    let recorded: Vec<&PromptChangeProposal> =
        outcomes.iter().filter_map(|o| o.as_ref().ok()).collect();
    assert_eq!(recorded.len(), 1, "exactly one was recorded: {outcomes:?}");
    assert!(
        outcomes.iter().any(|o| o == &Err(RecordRefusal::ProposalPending)),
        "and the other found the slot taken: {outcomes:?}",
    );
    assert_eq!(
        list_proposals_impl(&f.root, PROMPT).len(),
        1,
        "so the artifact holds one proposal and not two",
    );
    assert_eq!(f.discussion().comments.len(), 2, "and the conversation gained one line",);
}

#[test]
fn a_recording_refuses_a_target_that_is_missing_or_not_a_prompt() {
    // PCP-FR-07, PCP-FR-08.
    let f = Fixture::new();
    write_file(&f.root, "specifications/ui/EDT-editor.md", "# Editor\n");
    write_file(&f.root, "notes/plain.md", "just text\n");
    assign(
        &f.root,
        &[(PROMPT, ArtifactType::Prompt), ("specifications/ui/EDT-editor.md", ArtifactType::Spec)],
    );

    assert_eq!(
        f.propose_against("specifications/ui/EDT-editor.md", "# Editor\n\nBetter.\n"),
        Err(RecordRefusal::NotAPromptArtifact),
        "a file of another type",
    );
    assert_eq!(
        f.propose_against("notes/plain.md", "different\n"),
        Err(RecordRefusal::NotAPromptArtifact),
        "and a file the scan surfaces with no resolved type",
    );
    assert_eq!(
        f.propose_against("prompts/gone.md", "anything\n"),
        Err(RecordRefusal::ArtifactNotFound),
    );
    assert!(
        !f.root.path().join("prompts/gone.md").exists(),
        "PCP-FR-08: no route here creates a file",
    );
    assert!(f.folder_files().is_empty());

    // A candidate differing from the artifact only in its line endings changes
    // nothing on disk, so it is nothing to decide.
    let crlf = ORIGINAL.replace('\n', "\r\n");
    assert_eq!(f.propose(&crlf), Err(RecordRefusal::NoChange));
}

#[test]
fn an_empty_candidate_is_a_change_like_any_other() {
    // PCP-FR-14 / PCP-FR-07, PCP-FR-CNVT.
    let f = Fixture::new();
    let proposal = f.propose("").expect("an empty candidate is recorded");
    assert_eq!(proposal.state, PromptProposalState::Pending);
    assert_eq!(proposal.hunk_count, 1, "one hunk removes the whole text");
    assert_eq!(f.artifact_body(), ORIGINAL);
    assert_eq!(candidate_for_test(&f.root, &proposal.id).unwrap(), "");

    f.accept(&proposal.id).expect("accepted");
    assert_eq!(f.artifact_body(), "", "the file is emptied");
    assert!(f.root.path().join(PROMPT).is_file(), "and still exists as a file of the project",);

    // …and an empty candidate against an already-empty prompt is the ordinary
    // no-change refusal rather than a rule of its own.
    assert_eq!(f.propose(""), Err(RecordRefusal::NoChange));
}

#[test]
fn a_converted_candidate_keeps_its_text_and_the_write_settles_the_line_endings() {
    // PCP-FR-CNVT, PCP-FR-ZQAH.
    let f = Fixture::new();
    let odd = "# Review   \n\n\t  indented\n\nno final newline";
    let proposal = f.propose(odd).expect("recorded");
    assert_eq!(candidate_for_test(&f.root, &proposal.id).unwrap(), odd);

    // The project's convention is what the write applies, and it applies it to
    // the artifact rather than to the candidate.
    crate::project_settings::save_project_config_to(
        &f.root,
        crate::project_settings::ProjectConfig {
            line_endings: crate::project_settings::LineEndings::Crlf,
            draft_template: None,
            ..Default::default()
        },
    )
    .expect("convention");
    // PCP-FR-CNVT: the text converts into one hunk for each run of changed
    // lines, and accepting every hunk lands the whole text.
    let rows = read_proposal(&f.root, &proposal.id).expect("record").ledger;
    assert!(rows.len() > 1, "the changed lines are separate hunks");
    for row in rows {
        f.decide_hunk(&proposal.id, Decision::Accept, Some(&row.id), None).expect("accepted");
    }
    let landed = f.artifact_body();
    assert!(landed.contains("# Review   \r\n"), "trailing space survives");
    assert!(landed.contains("\t  indented"), "indentation survives");
    assert!(!landed.ends_with('\n'), "a missing final newline survives");
    let hunks = load_hunks_impl(&f.root, &proposal.id).unwrap();
    assert_eq!(hunks.hunks[0].after.as_deref(), Some("# Review   \n"), "the hunk is what it was");
}

#[test]
fn a_list_returns_every_proposal_most_recently_created_first() {
    // PCP-FR-10.
    let f = Fixture::new();
    let mut ids = Vec::new();
    for n in 0..4 {
        let proposal = f.propose(&format!("# Review {n}\n")).expect("recorded");
        // `created_at` is second-granular, so four proposals recorded inside one
        // second would tie and the order would be the tie-break's rather than
        // the one under test. Restamped so the sort key is actually exercised.
        let mut record = read_proposal(&f.root, &proposal.id).expect("record");
        record.created_at = format!("2026-01-0{}T00:00:00Z", n + 1);
        f.root
            .write_toml_atomic(f.dir().join(format!("{}.toml", proposal.id)), &record)
            .expect("restamp");
        ids.push(proposal.id.clone());
        if n < 3 {
            f.decline(&proposal.id).expect("declined");
        }
    }
    let listed: Vec<String> = f.list().into_iter().map(|p| p.id).collect();
    ids.reverse();
    assert_eq!(listed, ids, "most recently created first, all four states");
    // PCP-FR-10: reads records and never a hunk document, so a long history
    // costs a list no more than a single proposal does.
    const MODULE: &str = include_str!("../../prompt_proposals.rs");
    let list_body = MODULE
        .split("pub fn list_proposals_impl")
        .nth(1)
        .expect("the list")
        .split("\n}")
        .next()
        .expect("its body");
    assert!(!list_body.contains("CONTENT_EXT"), "a list reads no candidate: {list_body}",);
    assert!(!list_body.contains("HUNKS_EXT"), "a list reads no hunks: {list_body}",);
}

#[test]
fn a_recording_accepts_a_project_document() {
    // PPC-FR-06, PCP-FR-07, PCP-FR-BITD: a file of the Document type and an HLD
    // file of any type are targets as a prompt is, and the files of every other
    // type stay refused.
    let f = Fixture::new();
    write_file(&f.root, "guides/intro.md", "# Intro\n");
    write_file(&f.root, "guides/CLAUDE.md", "# Rules\n");
    crate::scanning::assign(&f.root, "guides", ArtifactType::Doc, crate::scanning::Scope::Folder)
        .unwrap();

    let recorded = f.propose_against("guides/intro.md", "# Intro\n\nClearer.\n");
    assert!(recorded.is_ok(), "a project document takes a proposal: {recorded:?}");
    // An inferred type below a Document folder wins over it (ASC-FR-06).
    assert_eq!(
        f.propose_against("guides/CLAUDE.md", "# Rules\n\nMore.\n"),
        Err(RecordRefusal::NotAPromptArtifact),
    );
    write_file(&f.root, "docs/HLD.md", "# HLD\n");
    write_file(&f.root, "docs/other.md", "# Other\n");
    assert_eq!(
        f.propose_against("docs/other.md", "# Other\n\nMore.\n"),
        Err(RecordRefusal::NotAPromptArtifact),
    );
    // An HLD that came with the repository has no type. One of an HLD file is
    // open at a time, so each case has its own project.
    for (artifact_type, taken) in
        [(None, true), (Some(ArtifactType::Spec), true), (Some(ArtifactType::Architecture), false)]
    {
        let f = Fixture::new();
        write_file(&f.root, "docs/HLD.md", "# HLD\n");
        if let Some(artifact_type) = artifact_type {
            assign(&f.root, &[("docs/HLD.md", artifact_type)]);
        }
        let recorded = f.propose_against("docs/HLD.md", "# HLD\n\nClearer.\n");
        assert_eq!(recorded.is_ok(), taken, "{artifact_type:?}: {recorded:?}");
    }
}
