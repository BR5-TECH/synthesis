//! Tests for taking back the last acceptance (PCP-FR-NTEQ, PCP-FR-IYQE,
//! PCP-FR-GKKM, PCP-FR-SEAY, PCP-FR-DVWF).

use super::accepting::{seal_comment_log, unseal_comment_log};
use super::hunks::hunk;
use super::*;

/// A proposal of two hunks against `ORIGINAL`, and the ids of its hunks.
fn two_hunks(f: &Fixture) -> (String, Vec<String>) {
    let recorded = f
        .propose_hunks(&[
            hunk("# Review", "# Careful review", None),
            hunk("file a note", "file two notes", None),
        ])
        .expect("recorded");
    (recorded.id, recorded.ledger.into_iter().map(|row| row.id).collect())
}

impl Fixture {
    pub(super) fn undo(&self, id: &str) -> Result<PromptDecisionOutcome, String> {
        undo_acceptance(&self.handle(), &self.root, &self.root, id, &human(), &self.tracker, true)
    }

    fn undoable(&self, id: &str) -> Option<Vec<String>> {
        let record = read_proposal(&self.root, id).unwrap();
        served(&self.handle(), &self.root, &record).undoable
    }

    fn states(&self, id: &str) -> Vec<HunkState> {
        read_proposal(&self.root, id).unwrap().ledger.iter().map(|row| row.state).collect()
    }
}

// PCP-FR-NTEQ, PCP-FR-IYQE, PCP-FR-SEAY, PCP-FR-DVWF: an undo writes the text
// before the last acceptance, moves only the hunks of that acceptance back to
// `pending`, opens the proposal again, and appends one decision comment. A
// rejection between the two keeps it, and it is done one time.
#[test]
fn an_undo_takes_back_the_last_acceptance_alone() {
    let f = Fixture::new();
    let (id, hunks) = two_hunks(&f);
    f.accept_hunk(&id, &hunks[0]).expect("the first");
    let between = f.artifact_body();
    assert_eq!(f.undoable(&id), Some(vec![hunks[0].clone()]));
    let seen = f.watch();
    let accepted = f.accept_hunk(&id, &hunks[1]).expect("the second");
    let last_event = || seen.lock().unwrap().last().unwrap()["proposal"].clone();
    assert_eq!(last_event()["undoable"], serde_json::json!([hunks[1]]));
    assert_eq!(accepted.proposal.undoable, Some(vec![hunks[1].clone()]));
    assert_eq!(accepted.proposal.state, PromptProposalState::Accepted);
    let comments = f.discussion().comments.len();

    let undone = f.undo(&id).expect("undone");

    assert_eq!(f.artifact_body(), between);
    assert!(!undone.resolved);
    assert_eq!(undone.proposal.state, PromptProposalState::Pending);
    assert_eq!(undone.proposal.decided_at, None);
    assert_eq!(f.states(&id), [HunkState::Accepted, HunkState::Pending]);
    let thread = f.discussion().comments;
    assert_eq!(thread.len(), comments + 1);
    let last = thread.last().unwrap();
    assert_eq!(Some(&last.id), undone.comment_id.as_ref());
    assert!(last.body.starts_with("Undid the accepted change to `prompts/review.md`. 1 edit"));
    assert_eq!(last_event()["state"], "pending");
    assert_eq!(undone.proposal.undoable, None);
    assert_eq!(f.undo(&id).unwrap_err(), ERR_NOTHING_TO_UNDO);
    assert_eq!(f.folder_files(), [format!("{id}.hunks"), format!("{id}.toml")]);

    // The hunk is decided again, and a rejection of another hunk keeps the
    // acceptance before it.
    let g = Fixture::new();
    let (id, hunks) = two_hunks(&g);
    g.accept_hunk(&id, &hunks[0]).expect("accepted");
    assert!(g.reject_hunk(&id, &hunks[1]).expect("rejected").resolved);
    g.undo(&id).expect("undone");
    assert_eq!(g.artifact_body(), ORIGINAL);
    assert_eq!(g.states(&id), [HunkState::Pending, HunkState::Rejected]);
    g.accept_hunk(&id, &hunks[0]).expect("accepted again");
}

// PCP-FR-GKKM, PCP-FR-14: each refusal of an undo writes nothing, and the
// proposal offers no undo that would be refused for the file or for another
// proposal.
#[test]
fn a_refused_undo_writes_nothing() {
    type Prepare = fn(&Fixture, &str, &[String]);
    let cases: [(&str, Prepare, &str); 5] = [
        ("no acceptance", |_, _, _| {}, ERR_NOTHING_TO_UNDO),
        (
            "the author edited the file",
            |f, id, hunks| {
                f.accept_batch(id, hunks).expect("accepted");
                write_file(&f.root, PROMPT, "# Mine\n");
            },
            ERR_FILE_CHANGED,
        ),
        (
            "the file is gone",
            |f, id, hunks| {
                f.accept_batch(id, hunks).expect("accepted");
                std::fs::remove_file(f.root.path().join(PROMPT)).unwrap();
            },
            ERR_FILE_CHANGED,
        ),
        (
            "another proposal is open",
            |f, id, hunks| {
                f.accept_batch(id, hunks).expect("accepted");
                f.pending();
            },
            ERR_PROPOSAL_PENDING,
        ),
        (
            "the conversation is resolved",
            |f, id, hunks| {
                f.accept_batch(id, hunks).expect("accepted");
                f.resolve_conversation();
            },
            comments::ERR_DISCUSSION_RESOLVED,
        ),
    ];
    for (name, prepare, error) in cases {
        let f = Fixture::new();
        let (id, hunks) = two_hunks(&f);
        prepare(&f, &id, &hunks);
        let path = f.root.path().join(PROMPT);
        let world =
            || (std::fs::read(&path).ok(), f.folder_files(), read_proposal(&f.root, &id).unwrap());
        let before = world();
        assert_eq!(f.undo(&id).unwrap_err(), error, "{name}");
        assert_eq!(world(), before, "{name}");
        let offered = f.undoable(&id).is_some();
        assert_eq!(offered, error == comments::ERR_DISCUSSION_RESOLVED, "{name}");
    }
}

// PCP-FR-SEAY, PCP-FR-14: an undo that stopped before its commit point leaves
// the acceptance as it was. One that stopped after it is finished: the hunks
// are pending, and the comment is appended one time.
#[test]
fn an_interrupted_undo_is_settled() {
    for committed in [false, true] {
        let f = Fixture::new();
        let (id, hunks) = two_hunks(&f);
        f.accept_batch(&id, &hunks).expect("accepted");
        let accepted = read_proposal(&f.root, &id).unwrap();
        let after = f.artifact_body();
        let comments = f.discussion().comments.len();
        let file = |ext: &str| f.dir().join(format!("{id}.{ext}"));
        let row = |at: usize| JournalHunk {
            id: hunks[at].clone(),
            prior_state: HunkState::Accepted,
            prior_decided_at: accepted.ledger[at].decided_at.clone(),
        };
        let journal = Journal {
            undo: true,
            landed_at: None,
            prior_resolved_at: accepted.decided_at.clone(),
            operation_id: new_note_id(),
            proposal_id: id.clone(),
            artifact_id: PROMPT.into(),
            path: PROMPT.into(),
            prior_sha256: fs::sha256_bytes(after.as_bytes()),
            candidate_sha256: fs::sha256_bytes(ORIGINAL.as_bytes()),
            comment_id: new_note_id(),
            event_id: new_note_id(),
            thread_id: f.thread_id.clone(),
            comment_body: "Undid it.".into(),
            created_at: now_rfc3339(),
            hunk_id: Some(hunks[0].clone()),
            prior_state: HunkState::Accepted,
            prior_decided_at: row(0).prior_decided_at,
            resolves: true,
            comment_by: human(),
            more: vec![row(1)],
        };
        std::fs::write(file("prior"), &after).unwrap();
        f.root.write_toml_atomic(file("journal"), &journal).unwrap();
        let mut moved = accepted.clone();
        moved.ledger.iter_mut().for_each(|row| {
            row.state = HunkState::Pending;
            row.decided_at = None;
        });
        ledger::resettle(&mut moved);
        moved.comment_owed = true;
        f.root.write_toml_atomic(file("toml"), &moved).unwrap();
        if committed {
            write_file(&f.root, PROMPT, ORIGINAL);
        }

        f.list();
        f.list();

        let record = read_proposal(&f.root, &id).unwrap();
        assert!(!file("journal").exists() && !file("prior").exists(), "{committed}");
        assert_eq!(file("undo").exists(), !committed, "{committed}");
        assert_eq!(f.discussion().comments.len(), comments + usize::from(committed));
        if committed {
            assert_eq!(f.states(&id), [HunkState::Pending, HunkState::Pending]);
            assert!(!record.comment_owed);
        } else {
            assert_eq!(record, accepted, "the acceptance stands");
            f.undo(&id).expect("the undo is still there");
        }
    }
}

// PCP-FR-SEAY, PCP-FR-14: while the comment of an undo is still owed, no
// decision replaces it. The next reconciliation appends it one time.
#[test]
fn an_owed_comment_of_an_undo_is_not_lost() {
    let f = Fixture::new();
    let (id, hunks) = two_hunks(&f);
    f.accept_hunk(&id, &hunks[0]).expect("accepted");
    let comments = f.discussion().comments.len();
    let seal = seal_comment_log(&f);
    assert_eq!(f.undo(&id).unwrap_err(), ERR_ACCEPTANCE_INCOMPLETE);
    assert_eq!(f.artifact_body(), ORIGINAL, "the undo landed");
    for refused in [f.accept_hunk(&id, &hunks[0]), f.accept_batch(&id, &hunks), f.decline(&id)] {
        assert_eq!(refused.unwrap_err(), ERR_ACCEPTANCE_INCOMPLETE);
    }
    unseal_comment_log(&f, seal);
    f.accept_hunk(&id, &hunks[0]).expect("decided again");
    assert_eq!(f.discussion().comments.len(), comments + 1);
}

// PCP-FR-DVWF: at project open a kept acceptance older than 7 days goes, and a
// newer one stays.
#[test]
fn an_old_kept_acceptance_goes_when_the_project_opens() {
    let f = Fixture::new();
    let (id, hunks) = two_hunks(&f);
    f.accept_batch(&id, &hunks).expect("accepted");
    let path = f.dir().join(format!("{id}.undo"));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    for (days, stays) in [(6, true), (8, false)] {
        let at = crate::notes::format_rfc3339_utc(now.as_secs() as i64 - days * 86_400);
        let mut kept: toml::Table = f.root.read_toml(&path).unwrap();
        kept.insert("createdAt".into(), at.into());
        f.root.write_toml_atomic(&path, &kept).unwrap();
        on_content_root_mounted(&f.handle(), &f.root, &f.root);
        assert_eq!(f.undoable(&id).is_some(), stays, "{days} days");
    }
    assert_eq!(f.undo(&id).unwrap_err(), ERR_NOTHING_TO_UNDO);
}
