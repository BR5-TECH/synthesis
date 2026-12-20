//! Accepting the changes of a draft proposal as one batch (DCP-FR-DRYI,
//! DHS-FR-13, DHS-FR-19).

use super::*;
use crate::draft_history::DraftHistorySource;
use crate::draft_proposals::anchors::HunkKind;
use crate::draft_proposals::hunks::{HunkState, ProposedHunk};

fn replace(before: &str, after: &str) -> ProposedHunk {
    ProposedHunk {
        kind: HunkKind::Replace,
        before: Some(before.into()),
        after: Some(after.into()),
        after_text: None,
        lead: None,
        trail: None,
        note: None,
        diagram: false,
        diagram_form: crate::text_hunks::hunks::DiagramForm::default(),
    }
}

/// A proposal of three independent changes to the seeded prompt.
fn three_changes(f: &Fixture) -> (DraftChangeProposal, Vec<String>) {
    let p = f
        .propose_hunks(
            FILE,
            &[
                replace("# Spec", "# Better spec"),
                replace("original", "revised"),
                replace("paragraphs", "sections"),
            ],
        )
        .expect("recorded");
    let ids = p.ledger.iter().map(|row| row.id.clone()).collect();
    (p, ids)
}

impl Fixture {
    fn accept_batch(&self, id: &str, hunk_ids: &[String]) -> Result<DecisionOutcome, String> {
        accept_hunks_in_process(
            &self.handle(),
            &self.root,
            &self.root,
            id,
            hunk_ids,
            None,
            &human(),
        )
    }

    fn history(&self) -> Vec<crate::draft_history::DraftHistoryEntry> {
        crate::draft_history::list_impl(&self.root, &self.draft_id).expect("history").entries
    }

    fn decided_events(seen: &Arc<Mutex<Vec<serde_json::Value>>>) -> usize {
        seen.lock().unwrap().iter().filter(|e| e["cause"] == "decided").count()
    }
}

// DCP-FR-DRYI, DCP-FR-15, DHS-FR-08: a batch of every change writes them all,
// records one version, emits one event, and appends one decision comment.
#[test]
fn a_batch_of_every_change_is_one_acceptance() {
    let f = Fixture::new();
    let (p, ids) = three_changes(&f);
    let comments_before = f.discussion().comments.len();
    let seen = f.watch_proposals();

    let outcome = f.accept_batch(&p.id, &ids).expect("accepted");

    assert_eq!(f.file_body(), "# Better spec\n\nThe revised three sections.\n");
    assert!(outcome.stopped.is_none());
    assert!(outcome.comment_id.is_some());
    assert_eq!(outcome.proposal.state, ProposalState::Accepted);
    assert!(outcome.proposal.ledger.iter().all(|row| row.state == HunkState::Accepted));
    assert_eq!(f.discussion().comments.len(), comments_before + 1);
    let body = f.discussion().comments.last().expect("comment").body.clone();
    assert!(body.contains("3 accepted, 0 rejected"), "{body}");
    assert_eq!(Fixture::decided_events(&seen), 1);
    // The `Original` and the one version the batch produced.
    let history = f.history();
    assert_eq!(history.len(), 2);
    match &history[1].source {
        DraftHistorySource::ProposalAccepted { proposal_id, hunk_id, .. } => {
            assert_eq!(proposal_id, &p.id);
            assert_eq!(hunk_id, &None, "a version of more than one change names none");
        }
        other => panic!("unexpected source {other:?}"),
    }
}

// DCP-FR-DRYI: a batch that leaves a change undecided appends no comment, and
// a batch of one change names that change in its version.
#[test]
fn a_partial_batch_appends_no_comment() {
    let f = Fixture::new();
    let (p, ids) = three_changes(&f);
    let comments_before = f.discussion().comments.len();

    let outcome = f.accept_batch(&p.id, &ids[..1]).expect("accepted");

    assert!(outcome.comment_id.is_none());
    assert_eq!(outcome.proposal.state, ProposalState::Pending);
    assert_eq!(outcome.proposal.counts.accepted, 1);
    assert_eq!(f.discussion().comments.len(), comments_before);
    match &f.history().last().expect("version").source {
        DraftHistorySource::ProposalAccepted { hunk_id, .. } => {
            assert_eq!(hunk_id.as_deref(), Some(ids[0].as_str()));
        }
        other => panic!("unexpected source {other:?}"),
    }
}

// DCP-FR-DRYI, PCP-FR-XTSA: a lost change in the middle stops the batch; the
// change before it lands and the changes from it on stay undecided.
#[test]
fn a_lost_change_stops_the_batch() {
    let f = Fixture::new();
    let (p, ids) = three_changes(&f);
    drafts::save_draft_file_impl(
        &f.root,
        &f.draft_id,
        FILE,
        &ORIGINAL.replace("original", "first"),
    )
    .expect("author edit");

    let outcome = f.accept_batch(&p.id, &ids).expect("partly accepted");

    let stopped = outcome.stopped.expect("stopped");
    assert_eq!(stopped.hunk_id, ids[1]);
    assert_eq!(stopped.error, ERR_ANCHOR_LOST);
    assert_eq!(outcome.proposal.ledger[0].state, HunkState::Accepted);
    assert_eq!(outcome.proposal.ledger[1].state, HunkState::Pending);
    assert_eq!(outcome.proposal.ledger[2].state, HunkState::Pending);
    assert_eq!(f.file_body(), "# Better spec\n\nThe first three paragraphs.\n");
}

// DCP-FR-DRYI, DCP-FR-16, DHS-FR-08: a batch that stops emits one event,
// appends no comment, and records one version that names its one change.
#[test]
fn a_stopped_batch_is_still_one_acceptance() {
    let f = Fixture::new();
    let (p, ids) = three_changes(&f);
    drafts::save_draft_file_impl(
        &f.root,
        &f.draft_id,
        FILE,
        &ORIGINAL.replace("original", "first"),
    )
    .expect("author edit");
    let comments_before = f.discussion().comments.len();
    let seen = f.watch_proposals();

    f.accept_batch(&p.id, &ids).expect("partly accepted");

    assert_eq!(Fixture::decided_events(&seen), 1);
    assert_eq!(f.discussion().comments.len(), comments_before);
    let history = f.history();
    assert_eq!(history.len(), 2, "the Original and one version");
    match &history[1].source {
        DraftHistorySource::ProposalAccepted { hunk_id, .. } => {
            assert_eq!(hunk_id.as_deref(), Some(ids[0].as_str()));
        }
        other => panic!("unexpected source {other:?}"),
    }
}

// PCP-FR-XTSA: a refused first change returns its error and writes nothing:
// no prompt write, no version, and no event.
#[test]
fn a_refused_first_change_writes_nothing() {
    let f = Fixture::new();
    let (p, ids) = three_changes(&f);
    let edited = ORIGINAL.replace("# Spec", "# Notes");
    drafts::save_draft_file_impl(&f.root, &f.draft_id, FILE, &edited).expect("author edit");
    let seen = f.watch_proposals();

    assert_eq!(f.accept_batch(&p.id, &ids).unwrap_err(), ERR_ANCHOR_LOST);

    assert_eq!(f.file_body(), edited);
    assert_eq!(f.reread(&p.id).counts.accepted, 0);
    assert!(f.history().is_empty());
    assert_eq!(Fixture::decided_events(&seen), 0);
}

// PCP-FR-XTSA, DCP-FR-17: an accepted change stops the batch with
// `hunk_already_decided`; an unknown or empty list is refused; a rejected
// change is accepted as one acceptance accepts it.
#[test]
fn decided_unknown_and_rejected_changes_in_a_batch() {
    let f = Fixture::new();
    let (p, ids) = three_changes(&f);
    f.reject_hunk(&p.id, &ids[0]).expect("rejected");
    f.accept_hunk(&p.id, &ids[1]).expect("accepted");

    let outcome = f.accept_batch(&p.id, &ids).expect("partly accepted");
    let stopped = outcome.stopped.expect("stopped");
    assert_eq!(stopped.hunk_id, ids[1]);
    assert_eq!(stopped.error, ERR_HUNK_ALREADY_DECIDED);
    assert_eq!(outcome.proposal.ledger[0].state, HunkState::Accepted, "a rejected change lands");

    assert_eq!(f.accept_batch(&p.id, &["nosuch".to_string()]).unwrap_err(), ERR_HUNK_NOT_FOUND);
    assert_eq!(f.accept_batch(&p.id, &[]).unwrap_err(), ERR_HUNK_NOT_FOUND);
    let rest = f.accept_batch(&p.id, &ids[2..]).expect("accepted");
    assert_eq!(rest.proposal.state, ProposalState::Accepted);
    assert_eq!(f.accept_batch(&p.id, &ids[2..]).unwrap_err(), ERR_ALREADY_DECIDED);
}

// DHS-FR-13, DHS-FR-19: a batch acceptance interrupted before its commit point
// reconciles every change it names back to the row it held before, and leaves
// a change outside it as it stands.
#[test]
fn an_interrupted_batch_restores_every_change_it_names() {
    let f = Fixture::new();
    let (p, ids) = three_changes(&f);
    f.reject_hunk(&p.id, &ids[1]).expect("rejected");
    f.accept_hunk(&p.id, &ids[2]).expect("accepted");
    // A rejection from the past, so a restore that kept a fresh stamp shows.
    let mut past = f.reread(&p.id);
    past.ledger[1].decided_at = Some("2026-01-01T00:00:00Z".into());
    f.root
        .write_toml_atomic(f.proposals_dir().join(format!("{}.toml", p.id)), &past)
        .expect("record");
    let prompt_before = f.file_body();
    let standing = f.reread(&p.id);
    crate::draft_history::stage_hunks_prepared_for_test(
        &f.root,
        &f.draft_id,
        &standing,
        &[&ids[0], &ids[1]],
        &human(),
    )
    .expect("staged");
    assert_eq!(f.reread(&p.id).counts.accepted, 3, "the crash left both moved");

    crate::draft_history::reconcile(&f.handle(), &f.root, &f.root, &f.draft_id)
        .expect("reconciled");

    let after = f.reread(&p.id);
    assert_eq!(after.ledger[0].state, HunkState::Pending);
    assert_eq!(after.ledger[0].decided_at, None);
    assert_eq!(after.ledger[1].state, HunkState::Rejected);
    assert_eq!(after.ledger[1].decided_at.as_deref(), Some("2026-01-01T00:00:00Z"));
    assert_eq!(f.file_body(), prompt_before, "the prompt is as it was");
    let hist = drafts::draft_dir(&f.root, &f.draft_id).unwrap().join(drafts::HISTORY_DIR);
    assert!(!hist.join("journal.toml").exists());
    assert!(!hist.join("journal.prior").exists());
    assert_eq!(after.ledger[2].state, HunkState::Accepted, "an earlier decision stands");
    assert_eq!(after.state, ProposalState::Pending);
}

// DCP-FR-DRYI: a change named twice in a batch is applied once.
#[test]
fn a_change_named_twice_is_applied_once() {
    let f = Fixture::new();
    let (p, ids) = three_changes(&f);
    let named = vec![ids[1].clone(), ids[1].clone(), ids[0].clone(), ids[2].clone()];

    let outcome = f.accept_batch(&p.id, &named).expect("accepted");

    assert!(outcome.stopped.is_none());
    assert_eq!(outcome.proposal.state, ProposalState::Accepted);
    assert_eq!(f.file_body(), "# Better spec\n\nThe revised three sections.\n");
}
