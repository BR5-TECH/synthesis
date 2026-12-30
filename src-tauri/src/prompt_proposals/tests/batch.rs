//! Tests for accepting the hunks of a prompt change proposal as one batch
//! (PCP-FR-ZIHB, PCP-FR-XTSA, PCP-FR-14).

use super::hunks::hunk;
use super::*;

/// A proposal of three hunks against `ORIGINAL`, and the ids of its hunks.
fn three_hunks(f: &Fixture) -> (PromptChangeProposal, Vec<String>) {
    let recorded = f
        .propose_hunks(&[
            hunk("# Review", "# Careful review", None),
            hunk("Read the file", "Read the whole file", None),
            hunk("file a note", "file two notes", None),
        ])
        .expect("recorded");
    let ids = recorded.ledger.iter().map(|row| row.id.clone()).collect();
    (recorded, ids)
}

const ALL_THREE: &str =
    "# Careful review\n\n## Steps\n\nRead the whole file, summarise it and file two notes.\n";

impl Fixture {
    pub(super) fn accept_batch(
        &self,
        id: &str,
        hunk_ids: &[String],
    ) -> Result<PromptDecisionOutcome, String> {
        let by = human();
        let target = Target::active(&self.root);
        let request = BatchRequest {
            proposal_id: id,
            hunk_ids,
            feedback: None,
            by: &by,
            tells: true,
            target: &target,
        };
        accept_batch(&self.handle(), &self.root, &self.root, request, &self.tracker)
    }

    fn decided_events(seen: &Arc<Mutex<Vec<serde_json::Value>>>) -> usize {
        seen.lock().unwrap().iter().filter(|e| e["cause"] == "decided").count()
    }
}

// PCP-FR-ZIHB, PCP-FR-RSLV: a batch of every hunk writes all of them into the
// file at once, resolves the proposal, and appends one decision comment.
#[test]
fn a_batch_of_every_hunk_writes_them_all_and_resolves_once() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    let comments_before = f.discussion().comments.len();
    let seen = f.watch();

    let outcome = f.accept_batch(&recorded.id, &ids).expect("accepted");

    assert_eq!(f.artifact_body(), ALL_THREE);
    assert!(outcome.resolved);
    assert!(outcome.stopped.is_none());
    assert!(outcome.comment_id.is_some());
    assert_eq!(outcome.proposal.state, PromptProposalState::Accepted);
    assert!(outcome.proposal.ledger.iter().all(|row| row.state == HunkState::Accepted));
    assert_eq!(f.discussion().comments.len(), comments_before + 1, "one decision comment");
    let body = f.discussion().comments.last().expect("comment").body.clone();
    assert!(body.contains("3 accepted, 0 rejected"), "{body}");
    // The commit and the settled record after the comment: the same two events
    // one resolving acceptance of one hunk emits.
    assert_eq!(Fixture::decided_events(&seen), 2);
    assert!(!f.folder_files().iter().any(|n| n.ends_with(".journal") || n.ends_with(".prior")));
}

// PCP-FR-ZIHB, PCP-FR-RSLV: a batch that leaves a hunk undecided appends no
// comment and emits one event.
#[test]
fn a_batch_that_leaves_a_hunk_undecided_emits_one_event_and_no_comment() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    let comments_before = f.discussion().comments.len();
    let seen = f.watch();

    let outcome = f.accept_batch(&recorded.id, &ids[..2]).expect("accepted");

    assert!(!outcome.resolved);
    assert!(outcome.comment_id.is_none());
    assert_eq!(outcome.proposal.counts.accepted, 2);
    assert_eq!(outcome.proposal.ledger[2].state, HunkState::Pending);
    assert_eq!(f.discussion().comments.len(), comments_before);
    assert_eq!(Fixture::decided_events(&seen), 1);
}

// PCP-FR-XTSA, PCP-FR-ZIHB: a lost hunk in the middle stops the batch. The
// hunk before it is written, and it and the hunk after it stay undecided.
#[test]
fn a_lost_hunk_stops_the_batch_and_keeps_what_came_before() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    // The author rewrote the text of the second hunk.
    write_file(&f.root, PROMPT, &ORIGINAL.replace("Read the file", "Open the file"));

    let outcome = f.accept_batch(&recorded.id, &ids).expect("partly accepted");

    let stopped = outcome.stopped.expect("stopped");
    assert_eq!(stopped.hunk_id, ids[1]);
    assert_eq!(stopped.error, ERR_ANCHOR_LOST);
    assert!(!outcome.resolved);
    assert_eq!(outcome.proposal.ledger[0].state, HunkState::Accepted);
    assert_eq!(outcome.proposal.ledger[1].state, HunkState::Pending);
    assert_eq!(outcome.proposal.ledger[2].state, HunkState::Pending);
    assert_eq!(
        f.artifact_body(),
        "# Careful review\n\n## Steps\n\nOpen the file, summarise it and file a note.\n"
    );
    let wire = serde_json::to_value(read_proposal(&f.root, &recorded.id).unwrap()).unwrap();
    assert_eq!(wire["counts"]["accepted"], 1);
}

// PCP-FR-XTSA: when the first hunk is refused, the call returns its typed
// error, writes nothing, and emits nothing.
#[test]
fn a_refused_first_hunk_writes_nothing() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    let changed = ORIGINAL.replace("# Review", "# Notes");
    write_file(&f.root, PROMPT, &changed);
    let seen = f.watch();

    assert_eq!(f.accept_batch(&recorded.id, &ids).unwrap_err(), ERR_ANCHOR_LOST);

    assert_eq!(f.artifact_body(), changed);
    assert_eq!(read_proposal(&f.root, &recorded.id).unwrap(), recorded);
    assert_eq!(Fixture::decided_events(&seen), 0);
    assert!(!f.folder_files().iter().any(|n| n.ends_with(".journal") || n.ends_with(".prior")));
}

// PCP-FR-XTSA, PCP-FR-18: a hunk decided already stops the batch with its
// typed error, the hunks before it accepted; an unknown first hunk is refused.
#[test]
fn a_decided_or_unknown_hunk_stops_the_batch() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    f.accept_hunk(&recorded.id, &ids[1]).expect("accepted");

    let outcome = f.accept_batch(&recorded.id, &ids).expect("partly accepted");
    let stopped = outcome.stopped.expect("stopped");
    assert_eq!(stopped.hunk_id, ids[1]);
    assert_eq!(stopped.error, ERR_HUNK_ALREADY_DECIDED);
    assert_eq!(outcome.proposal.ledger[0].state, HunkState::Accepted);
    assert_eq!(outcome.proposal.ledger[2].state, HunkState::Pending);

    assert_eq!(
        f.accept_batch(&recorded.id, &["nosuchhunk".to_string()]).unwrap_err(),
        ERR_HUNK_NOT_FOUND
    );
    assert_eq!(f.accept_batch(&recorded.id, &[]).unwrap_err(), ERR_HUNK_NOT_FOUND);
}

// PCP-FR-ZIHB, PCP-FR-ZQAH: a batch also accepts a rejected hunk, as one
// acceptance does, and a resolved proposal refuses a batch.
#[test]
fn a_batch_accepts_a_rejected_hunk_and_a_resolved_proposal_refuses_it() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    f.reject_hunk(&recorded.id, &ids[0]).expect("rejected");

    let outcome = f.accept_batch(&recorded.id, &ids).expect("accepted");
    assert!(outcome.resolved);
    assert_eq!(f.artifact_body(), ALL_THREE);

    assert_eq!(f.accept_batch(&recorded.id, &ids).unwrap_err(), ERR_ALREADY_DECIDED);
}

/// Stage a batch acceptance of the first two hunks that stopped at or after
/// the commit point, as a crash would leave it.
fn stage_batch(f: &Fixture, recorded: &PromptChangeProposal, ids: &[String], committed: bool) {
    let dir = f.dir();
    let prior = std::fs::read(f.root.path().join(PROMPT)).expect("prior");
    let candidate =
        "# Careful review\n\n## Steps\n\nRead the whole file, summarise it and file a note.\n";
    let journal = Journal {
        undo: false,
        landed_at: None,
        prior_resolved_at: None,
        operation_id: new_note_id(),
        proposal_id: recorded.id.clone(),
        artifact_id: PROMPT.into(),
        path: PROMPT.into(),
        prior_sha256: fs::sha256_bytes(&prior),
        candidate_sha256: fs::sha256_bytes(candidate.as_bytes()),
        comment_id: new_note_id(),
        event_id: new_note_id(),
        thread_id: f.thread_id.clone(),
        comment_body: String::new(),
        created_at: now_rfc3339(),
        hunk_id: Some(ids[0].clone()),
        prior_state: HunkState::Pending,
        prior_decided_at: None,
        resolves: false,
        comment_by: human(),
        more: vec![JournalHunk {
            id: ids[1].clone(),
            prior_state: HunkState::Rejected,
            prior_decided_at: Some("2026-01-01T00:00:00Z".into()),
        }],
    };
    std::fs::write(dir.join(format!("{}.prior", recorded.id)), &prior).expect("prior");
    f.root.write_toml_atomic(dir.join(format!("{}.journal", recorded.id)), &journal).unwrap();
    let mut moved = read_proposal(&f.root, &recorded.id).unwrap();
    moved.ledger[0].state = HunkState::Accepted;
    moved.ledger[1].state = HunkState::Accepted;
    ledger::resettle(&mut moved);
    f.root.write_toml_atomic(dir.join(format!("{}.toml", recorded.id)), &moved).unwrap();
    if committed {
        write_file(&f.root, PROMPT, candidate);
    }
}

// PCP-FR-14: a batch acceptance interrupted before its commit point rolls back
// every hunk it names to the row it held before.
#[test]
fn an_interrupted_batch_rolls_back_every_hunk_it_names() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    f.reject_hunk(&recorded.id, &ids[1]).expect("rejected");
    let standing = read_proposal(&f.root, &recorded.id).unwrap();
    stage_batch(&f, &recorded, &ids, false);

    f.list();

    let record = read_proposal(&f.root, &recorded.id).unwrap();
    assert_eq!(record.ledger[0].state, HunkState::Pending);
    assert_eq!(record.ledger[0].decided_at, None);
    assert_eq!(record.ledger[1].state, HunkState::Rejected);
    assert_eq!(record.ledger[1].decided_at.as_deref(), Some("2026-01-01T00:00:00Z"));
    assert_eq!(record.counts, standing.counts);
    assert_eq!(f.artifact_body(), ORIGINAL);
    assert!(!f.folder_files().iter().any(|n| n.ends_with(".journal")));
}

// PCP-FR-14: a batch acceptance interrupted after its commit point settles
// every hunk it names as accepted.
#[test]
fn a_committed_batch_settles_every_hunk_it_names() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    stage_batch(&f, &recorded, &ids, true);
    // Only the record of the first hunk reached disk before the crash.
    let dir = f.dir();
    let mut partial = read_proposal(&f.root, &recorded.id).unwrap();
    partial.ledger[1].state = HunkState::Pending;
    ledger::resettle(&mut partial);
    f.root.write_toml_atomic(dir.join(format!("{}.toml", recorded.id)), &partial).unwrap();

    f.list();

    let record = read_proposal(&f.root, &recorded.id).unwrap();
    assert_eq!(record.ledger[0].state, HunkState::Accepted);
    assert_eq!(record.ledger[1].state, HunkState::Accepted);
    assert_eq!(record.ledger[2].state, HunkState::Pending);
    assert!(!f.folder_files().iter().any(|n| n.ends_with(".journal")));
}

// PCP-FR-14: a journal with no further hunks, as one acceptance and an older
// build write it, reads back with an empty list, and the list is not written.
#[test]
fn a_journal_of_one_hunk_carries_no_further_hunks() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    stage_batch(&f, &recorded, &ids, false);
    let path = f.dir().join(format!("{}.journal", recorded.id));
    let mut journal: Journal = f.root.read_toml(&path).unwrap();
    assert_eq!(journal.hunks().len(), 2);
    journal.more.clear();
    let text = toml::to_string(&journal).unwrap();
    assert!(!text.contains("more"));
    let back: Journal = toml::from_str(&text).unwrap();
    assert_eq!(back.hunks().len(), 1);
    assert_eq!(back.hunks()[0].id, ids[0]);
}

// PCP-FR-ZIHB: a hunk named twice in a batch is applied once.
#[test]
fn a_hunk_named_twice_is_applied_once() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    let named = vec![ids[0].clone(), ids[1].clone(), ids[0].clone(), ids[2].clone()];

    let outcome = f.accept_batch(&recorded.id, &named).expect("accepted");

    assert!(outcome.stopped.is_none());
    assert!(outcome.resolved);
    assert_eq!(f.artifact_body(), ALL_THREE);
}

// PCP-FR-ZIHB, PCP-FR-12: a file that is no longer a prompt or a doc refuses a
// batch of text hunks, and nothing is written.
#[test]
fn a_file_that_is_no_longer_a_prompt_refuses_a_batch_of_text_hunks() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    assign(&f.root, &[(PROMPT, ArtifactType::Architecture)]);

    assert_eq!(f.accept_batch(&recorded.id, &ids).unwrap_err(), ERR_NOT_A_PROMPT_ARTIFACT);
    assert_eq!(f.artifact_body(), ORIGINAL);
    assert_eq!(read_proposal(&f.root, &recorded.id).unwrap(), recorded);
}

// PCP-FR-XTSA, PCP-FR-18: a withdrawn hunk in the middle stops the batch with
// `hunk_withdrawn`; a withdrawn first hunk is the call's own error.
#[test]
fn a_withdrawn_hunk_stops_the_batch() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    let mut withdrawn = recorded.clone();
    withdrawn.ledger[1].state = HunkState::Withdrawn;
    ledger::resettle(&mut withdrawn);
    f.root.write_toml_atomic(f.dir().join(format!("{}.toml", recorded.id)), &withdrawn).unwrap();

    assert_eq!(f.accept_batch(&recorded.id, &ids[1..]).unwrap_err(), ERR_HUNK_WITHDRAWN);
    assert_eq!(f.artifact_body(), ORIGINAL);

    let outcome = f.accept_batch(&recorded.id, &ids).expect("partly accepted");
    let stopped = outcome.stopped.expect("stopped");
    assert_eq!(stopped.hunk_id, ids[1]);
    assert_eq!(stopped.error, ERR_HUNK_WITHDRAWN);
    assert_eq!(outcome.proposal.ledger[0].state, HunkState::Accepted);
    assert_eq!(outcome.proposal.ledger[2].state, HunkState::Pending);
    assert!(!f.folder_files().iter().any(|n| n.ends_with(".journal") || n.ends_with(".prior")));
}

// PCP-FR-ZIHB: a batch of 150 hunks, two on each line, lands as one write with
// every hunk applied and one event.
#[test]
fn a_batch_of_many_hunks_lands_as_one_write() {
    let f = Fixture::new();
    let body: String = (0..75).map(|n| format!("Rule {n} (A-{n}) and (B-{n}) hold.\n")).collect();
    write_file(&f.root, PROMPT, &body);
    let proposed: Vec<_> = (0..75)
        .flat_map(|n| {
            [hunk(&format!(" (A-{n}) "), " ", None), hunk(&format!(" (B-{n}) "), " ", None)]
        })
        .collect();
    let recorded = f.propose_hunks(&proposed).expect("recorded");
    let ids: Vec<String> = recorded.ledger.iter().map(|row| row.id.clone()).collect();
    assert_eq!(ids.len(), 150);
    let seen = f.watch();

    let outcome = f.accept_batch(&recorded.id, &ids).expect("accepted");

    assert!(outcome.stopped.is_none());
    assert!(outcome.resolved);
    let expected: String = (0..75).map(|n| format!("Rule {n} and hold.\n")).collect();
    assert_eq!(f.artifact_body(), expected);
    assert_eq!(outcome.proposal.counts.accepted, 150);
    assert_eq!(Fixture::decided_events(&seen), 2, "the commit and the settled record");
}

// PCP-FR-ZIHB, PCP-FR-RSLV: after the author rejected a hunk, a batch of the
// rest leaves it rejected, resolves the proposal, and counts it as rejected.
#[test]
fn a_rejected_hunk_stays_rejected_when_the_rest_are_accepted() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    f.reject_hunk(&recorded.id, &ids[1]).expect("rejected");
    let rejected_at = read_proposal(&f.root, &recorded.id).unwrap().ledger[1].decided_at.clone();

    let rest = vec![ids[0].clone(), ids[2].clone()];
    let outcome = f.accept_batch(&recorded.id, &rest).expect("accepted");

    assert!(outcome.resolved);
    assert_eq!(outcome.proposal.ledger[1].state, HunkState::Rejected);
    assert_eq!(outcome.proposal.ledger[1].decided_at, rejected_at);
    assert_eq!(
        f.artifact_body(),
        "# Careful review\n\n## Steps\n\nRead the file, summarise it and file two notes.\n"
    );
    let body = f.discussion().comments.last().expect("comment").body.clone();
    assert!(body.contains("2 accepted, 1 rejected"), "{body}");
}

// PCP-FR-16: a resolved discussion refuses a batch before anything is written.
#[test]
fn a_resolved_discussion_refuses_a_batch_and_writes_nothing() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    f.resolve_conversation();
    let seen = f.watch();

    assert_eq!(f.accept_batch(&recorded.id, &ids).unwrap_err(), comments::ERR_DISCUSSION_RESOLVED);
    assert_eq!(f.artifact_body(), ORIGINAL);
    assert_eq!(read_proposal(&f.root, &recorded.id).unwrap(), recorded);
    assert_eq!(Fixture::decided_events(&seen), 0);
}

// PCP-FR-14: a batch is refused while an acceptance of the proposal runs.
#[test]
fn a_batch_is_refused_while_an_acceptance_runs() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    let _running = try_acceptance_slot(&recorded.id).expect("slot");

    assert_eq!(f.accept_batch(&recorded.id, &ids).unwrap_err(), ERR_ACCEPTANCE_IN_PROGRESS);
    assert_eq!(f.artifact_body(), ORIGINAL);
    assert_eq!(read_proposal(&f.root, &recorded.id).unwrap(), recorded);
}

// PCP-FR-14: a batch whose file write fails at the commit point puts every
// named hunk back to its prior row, a rejected one included, and leaves no
// journal.
#[cfg(unix)]
#[test]
fn a_failed_write_rolls_back_every_hunk_of_the_batch() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    f.reject_hunk(&recorded.id, &ids[1]).expect("rejected");
    let standing = read_proposal(&f.root, &recorded.id).unwrap();
    let dir = f.root.path().join("prompts");
    let restore = std::fs::metadata(&dir).unwrap().permissions();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();

    let result = f.accept_batch(&recorded.id, &ids);
    // Restored before any assertion, so a failing one leaves no locked folder.
    std::fs::set_permissions(&dir, restore).unwrap();
    let refused = result.expect_err("the write cannot land");

    assert_eq!(refused, ERR_WRITE_FAILED);
    assert_eq!(f.artifact_body(), ORIGINAL);
    let after = read_proposal(&f.root, &recorded.id).unwrap();
    assert_eq!(after.ledger, standing.ledger);
    assert!(!after.comment_owed);
    assert!(!f.folder_files().iter().any(|n| n.ends_with(".journal") || n.ends_with(".prior")));
}

// PCP-FR-ZIHB, PCP-FR-HLDQ, PCP-FR-RSLV: the author's full mix — one hunk
// rejected, one held for discussion, one pending. A batch of the held and the
// pending hunk accepts both, leaves the rejected one as it was, and resolves
// the proposal.
#[test]
fn a_batch_of_the_rest_accepts_a_held_hunk_and_keeps_the_rejected_one() {
    let f = Fixture::new();
    let (recorded, ids) = three_hunks(&f);
    f.reject_hunk(&recorded.id, &ids[0]).expect("rejected");
    hold_hunk_impl(&f.root, &recorded.id, &ids[1], true).expect("held");
    let rejected = read_proposal(&f.root, &recorded.id).unwrap().ledger[0].clone();

    let outcome = f.accept_batch(&recorded.id, &ids[1..]).expect("accepted");

    assert!(outcome.stopped.is_none());
    assert!(outcome.resolved);
    assert_eq!(outcome.proposal.ledger[0], rejected, "the rejected row is untouched");
    assert_eq!(outcome.proposal.ledger[1].state, HunkState::Accepted);
    assert_eq!(outcome.proposal.ledger[2].state, HunkState::Accepted);
    assert_eq!(
        f.artifact_body(),
        "# Review\n\n## Steps\n\nRead the whole file, summarise it and file two notes.\n"
    );
    let body = f.discussion().comments.last().expect("comment").body.clone();
    assert!(body.contains("2 accepted, 1 rejected"), "{body}");
}
