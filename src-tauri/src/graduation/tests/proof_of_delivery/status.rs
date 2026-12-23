//! The state of the proof that a tab shows, and the source draft of an apply
//! run (`POD-proof-of-delivery.md` POD-FR-COMT, POD-FR-JGGH, POD-FR-REEG,
//! POD-FR-WMGJ).

use super::*;
use crate::drafts::proof::{write_stored_proof, StoredProofRecord};
use crate::graduation::openspec_start::PHASE_PROPOSE;
use crate::graduation::proof::status::{change_status, draft_status};
use crate::graduation::proof::{read_draft_proof_impl, source_draft, ProofStatusState as S};

fn record(run_id: &str, change: Option<&str>) -> StoredProofRecord {
    StoredProofRecord {
        run_id: run_id.into(),
        run_name: "Empty state".into(),
        run_created_at: "2026-12-01T09:00:00Z".into(),
        change: change.map(str::to_string),
        saved_at: "2026-12-01T10:00:00Z".into(),
    }
}

/// Make the fetched `synthesis` branch of a remote hold the proof of `draft`,
/// the folder of a draft below the drafts of the project.
fn fetch_proof(fx: &Fixture, draft: &str, change: Option<&str>) {
    let repo = fx.repo();
    let empty = repo.find_tree(repo.treebuilder(None).unwrap().write().unwrap()).unwrap();
    let mut update = git2::build::TreeUpdateBuilder::new();
    let text = toml::to_string(&record("g-remote", change)).unwrap();
    for (name, content) in [("proof.html", PAGE), ("proof.toml", text.as_str())] {
        let blob = repo.blob(content.as_bytes()).unwrap();
        let path = format!(".synthesis/drafts/{draft}/{name}");
        update.upsert(path, blob, git2::FileMode::Blob);
    }
    let tree = repo.find_tree(update.create_updated(&repo, &empty).unwrap()).unwrap();
    let signature = repo.signature().unwrap();
    let commit = repo.commit(None, &signature, &signature, "synthesis", &tree, &[]).unwrap();
    repo.reference("refs/remotes/origin/synthesis", commit, true, "test").unwrap();
}

/// A saved run record of `draft` on `stream`, with no loop behind it.
fn run_of(
    fx: &Fixture,
    stream: &crate::streams::WorkStream,
    draft: &str,
    edit: impl FnOnce(&mut GraduationRun),
) -> GraduationRun {
    let mut run = fx.enqueue_for(stream, "Add the panel.", draft);
    edit(&mut run);
    save_run(&fx.app, &mut run).unwrap();
    run
}

// POD-FR-COMT, POD-FR-REEG: the status of a draft follows the first rule that
// holds: making, saved, not on this machine, missing, else none.
#[test]
fn the_status_of_a_draft_follows_the_first_rule_that_holds() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let draft = fx.draft("Empty state");
    let status = || draft_status(&fx.app, &draft).unwrap();
    assert_eq!(status(), Default::default());

    let run = run_of(&fx, &stream, &draft, |run| {
        run.state = GraduationRunState::Completed;
        run.proof = ProofRecord::missing(Some(draft.clone()), "turn_failed");
    });
    let missing = status();
    assert_eq!((missing.state, missing.error.as_deref()), (S::Missing, Some("turn_failed")));
    assert_eq!(missing.draft_id.as_deref(), Some(draft.as_str()));

    // POD-FR-COMT: a `completed` run with no restart that holds it makes
    // nothing, and a newer saved proof with no file hides an older missing one.
    run_of(&fx, &stream, &draft, |run| {
        run.state = GraduationRunState::Completed;
        run.proof = ProofRecord::of_state(ProofState::Running, Some(draft.clone()));
    });
    assert_eq!(status().state, S::Missing);
    let mut gone = run_of(&fx, &stream, &draft, |run| {
        run.state = GraduationRunState::Completed;
        run.proof = ProofRecord::saved(&draft, 10);
        run.created_at = "2999-01-01T00:00:00Z".to_string();
    });
    assert_eq!(status(), Default::default());
    gone.proof = ProofRecord::of_state(ProofState::Off, Some(draft.clone()));
    save_run(&fx.app, &mut gone).unwrap();

    // A draft in a folder of drafts is found below that folder.
    fetch_proof(&fx, &format!("area/{draft}"), None);
    assert_eq!(status().state, S::NotHere);
    assert_eq!(read_draft_proof_impl(&fx.app, &draft).unwrap_err(), "proof_not_here");

    write_stored_proof(&store_of(&fx), &draft, PAGE.as_bytes(), &record(&run.id, None)).unwrap();
    let saved = status();
    assert_eq!((saved.state, saved.run_id.clone()), (S::Saved, Some(run.id.clone())));
    assert_eq!(saved.error, None);
    // POD contract surface `ProofStatus`, as the frontend reads it.
    let wire = serde_json::to_value(&saved).unwrap();
    assert_eq!((&wire["state"], &wire["draftId"]), (&"saved".into(), &draft.as_str().into()));
    assert_eq!(wire["runId"], run.id.as_str());
    assert_eq!(serde_json::to_value(S::NotHere).unwrap(), "not_here");

    run_of(&fx, &stream, &draft, |run| {
        run.state = GraduationRunState::Proving;
        run.proof = ProofRecord::of_state(ProofState::Running, Some(draft.clone()));
    });
    assert_eq!(status().state, S::Making);
}

// POD-FR-JGGH: the status of a change names the draft of its apply run, or the
// draft whose stored proof names the change, here or on the remote. A send-back
// run that corrects the apply run counts as one.
#[test]
fn the_status_of_a_change_finds_the_draft_of_its_proof() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let status = |change: &str| change_status(&fx.app, Some(stream.id.as_str()), change).unwrap();
    assert_eq!(status("add-panel"), Default::default());

    let remote = fx.draft("Remote");
    fetch_proof(&fx, &remote, Some("add-panel"));
    let found = status("add-panel");
    assert_eq!((found.state, found.draft_id), (S::NotHere, Some(remote)));

    let stored = fx.draft("Stored");
    let applied = record("g-apply", Some("add-panel"));
    write_stored_proof(&store_of(&fx), &stored, PAGE.as_bytes(), &applied).unwrap();
    let found = status("add-panel");
    assert_eq!((found.state, found.draft_id), (S::Saved, Some(stored)));
    assert_eq!(status("other-change").state, S::None);

    // A stored proof that names no change is not the proof of this change.
    let applied_draft = fx.draft("Applied");
    let failed = |draft: &str, at: &'static str| {
        let proof = ProofRecord::missing(Some(draft.to_string()), "turn_failed");
        move |run: &mut GraduationRun| {
            run.openspec = Some(RunOpenSpec::of_phase(PHASE_APPLY, "add-panel"));
            run.state = GraduationRunState::Completed;
            run.proof = proof;
            run.created_at = at.to_string();
        }
    };
    let applied =
        run_of(&fx, &stream, &applied_draft, failed(&applied_draft, "2026-12-01T00:00:00Z"));
    let unnamed = record("g-draft", None);
    write_stored_proof(&store_of(&fx), &applied_draft, PAGE.as_bytes(), &unnamed).unwrap();
    // A newer apply run of the change on another stream does not count.
    let other_stream = fx.stream("elsewhere");
    let other_draft = fx.draft("Elsewhere");
    run_of(&fx, &other_stream, &other_draft, failed(&other_draft, "2026-12-09T00:00:00Z"));
    let found = status("add-panel");
    assert_eq!((found.state, found.draft_id), (S::Missing, Some(applied_draft)));

    let draft = fx.draft("Running");
    run_of(&fx, &stream, &draft, |run| {
        run.sent_back_from_run_id = Some(applied.id.clone());
        run.created_at = "2026-12-05T00:00:00Z".to_string();
        run.state = GraduationRunState::Proving;
        run.proof = ProofRecord::of_state(ProofState::Running, Some(draft.clone()));
    });
    let found = status("add-panel");
    assert_eq!((found.state, found.draft_id), (S::Making, Some(draft)));
}

// POD-FR-WMGJ, POD-FR-LWJV: the source draft of an apply run is the draft of
// the newest propose run of its change that is on its stream, or whose commit
// the head of that stream holds.
#[test]
fn the_source_draft_of_an_apply_run_is_that_of_its_propose_run() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let elsewhere = fx.stream("elsewhere");
    let apply = run_of(&fx, &stream, "", |run| {
        run.openspec = Some(RunOpenSpec::of_phase(PHASE_APPLY, "add-panel"));
    });
    assert_eq!(source_draft(&fx.app, &apply), None, "no propose run");

    let head = head_of(&stream.worktree()).to_string();
    let proposed = |stream: &crate::streams::WorkStream, name: &str, commit: &str, at: &str| {
        let draft = fx.draft(name);
        let run = run_of(&fx, stream, &draft, |run| {
            run.openspec = Some(RunOpenSpec::of_phase(PHASE_PROPOSE, "add-panel"));
            run.state = GraduationRunState::Completed;
            run.commits = vec![commit.to_string()];
            run.created_at = at.to_string();
        });
        (draft, run)
    };
    proposed(&elsewhere, "Not held", &"a".repeat(40), "2026-12-03T00:00:00Z");
    let repo = git2::Repository::open(elsewhere.worktree()).unwrap();
    std::fs::write(elsewhere.worktree().join("other.txt"), "x\n").unwrap();
    commit_all(&elsewhere.worktree(), "Work of another stream");
    let apart = repo.head().unwrap().peel_to_commit().unwrap().id().to_string();
    proposed(&elsewhere, "Apart", &apart, "2026-12-04T00:00:00Z");
    assert_eq!(source_draft(&fx.app, &apply), None, "no commit that the stream holds");

    // The head moves on, so the commit of the propose run is an ancestor.
    std::fs::write(stream.worktree().join("later.txt"), "x\n").unwrap();
    commit_all(&stream.worktree(), "Later work");
    let (held, _) = proposed(&elsewhere, "Held", &head, "2026-12-01T00:00:00Z");
    assert_eq!(source_draft(&fx.app, &apply), Some(held.clone()));

    // The head holds the commit that landed the work of the run.
    let (landed, mut run) = proposed(&elsewhere, "Landed", &apart, "2026-12-02T00:00:00Z");
    run.landings = vec![crate::graduation::Landing {
        branch: "main".into(),
        commit: head.clone(),
        at: "2026-12-02T00:00:00Z".into(),
    }];
    save_run(&fx.app, &mut run).unwrap();
    assert_eq!(source_draft(&fx.app, &apply), Some(landed));
    run.commits.clear();
    save_run(&fx.app, &mut run).unwrap();
    assert_eq!(source_draft(&fx.app, &apply), Some(held.clone()), "a run with no commit");

    let (own, mut run) = proposed(&stream, "Own", &"b".repeat(40), "2026-12-02T00:00:00Z");
    assert_eq!(source_draft(&fx.app, &apply), Some(own), "the newest one");

    run.state = GraduationRunState::Discarded;
    save_run(&fx.app, &mut run).unwrap();
    assert_eq!(source_draft(&fx.app, &apply), Some(held), "a discarded run does not count");
}
