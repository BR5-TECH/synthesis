//! The commands of the proof of delivery (`POD-proof-of-delivery.md` contract
//! surface).

use super::*;
use crate::graduation::proof::{publish_proof_impl, read_proof_impl, restart_proof_step_with};

/// A `completed` run of `fx` whose page is missing.
fn missing_run(fx: &Fixture) -> (GraduationRun, crate::streams::WorkStream) {
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        Turn::ready(),
        Turn::work(),
    ]);
    let done = fx.drive(&run, dispatch);
    assert_eq!(done.proof.state, ProofState::Missing);
    (done, stream)
}

fn dispatch_of(
    turns: Vec<Turn>,
) -> Arc<dyn crate::graduation::driver::GraduationDispatch<Runtime>> {
    ScriptedDispatch::new(turns)
}

// POD-FR-FBSH, POD-FR-DZLU: a restart of a missing page makes a new proof step
// on the branch of the run. The run stays `completed`, and the page is saved.
#[test]
fn a_restart_saves_the_page_and_the_run_stays_completed() {
    let fx = fixture_with_proof(Some(true));
    let (run, stream) = missing_run(&fx);
    let dispatch = ScriptedDispatch::new(vec![proof_writing(&run.id, PAGE)]);

    let started = restart_proof_step_with(&fx.app, &run.id, dispatch.clone(), true)
        .expect("the restart is accepted");

    assert_eq!(started.state, GraduationRunState::Completed);
    assert_eq!(started.proof.state, ProofState::Running);
    let done = fx.reload(&run.id);
    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(done.proof.state, ProofState::Saved);
    assert_eq!(done.proof.commit, Some(head_of(&stream.worktree()).to_string()));
    assert_eq!(dispatch.of_part("proof").len(), 1);
    // POD-FR-DZLU: the queue is given back when the step ends.
    assert!(fx.app.state::<GraduationState>().holder_of(&stream.id).is_none());
}

// POD-FR-AKZX: a run whose page is not missing, a run whose branch is gone,
// and a run whose queue another run holds are refused, and nothing changes.
#[test]
fn a_restart_is_refused_where_it_cannot_run() {
    let fx = fixture_with_proof(Some(true));
    let (run, stream) = missing_run(&fx);

    let other_stream = fx.stream("other");
    let other = fx.enqueue(&other_stream, "Add the second panel.");
    let other = fx.drive(
        &other,
        ScriptedDispatch::new(vec![
            Turn::work().writing("src/b.ts", "1\n"),
            Turn::ready(),
            proof_writing(&other.id, PAGE),
        ]),
    );
    assert_eq!(other.proof.state, ProofState::Saved);
    let not_missing = restart_proof_step_with(&fx.app, &other.id, dispatch_of(Vec::new()), true);
    assert_eq!(not_missing.unwrap_err(), "proof_not_missing");

    std::fs::remove_dir_all(other_stream.worktree()).unwrap();
    let mut gone_run = fx.reload(&other.id);
    gone_run.proof = ProofRecord::missing("turn_failed");
    save_run(&fx.app, &mut gone_run).unwrap();
    let gone = restart_proof_step_with(&fx.app, &other.id, dispatch_of(Vec::new()), true);
    assert_eq!(gone.unwrap_err(), "proof_target_gone");

    let unknown = restart_proof_step_with(&fx.app, "g-none", dispatch_of(Vec::new()), true);
    assert_eq!(unknown.unwrap_err(), "run_not_found");

    fx.hold_stream(&stream.id);
    let busy = restart_proof_step_with(&fx.app, &run.id, dispatch_of(Vec::new()), true);
    assert_eq!(busy.unwrap_err(), "queue_busy");
    assert_eq!(fx.reload(&run.id).proof.state, ProofState::Missing);
}

// POD-FR-PVYT: `read_proof` returns the saved page from its commit, and
// refuses a page that is not saved.
#[test]
fn read_proof_returns_the_saved_page_from_its_commit() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let done = fx.drive(
        &run,
        ScriptedDispatch::new(vec![
            Turn::work().writing("src/panel.ts", "1\n"),
            Turn::ready(),
            proof_writing(&run.id, PAGE),
        ]),
    );
    // The working copy changes later; the page is read from its commit.
    std::fs::write(stream.worktree().join(crate::graduation::proof_path(&run.id)), "changed")
        .unwrap();

    let page = read_proof_impl(&fx.app, &done.id).expect("the saved page");

    assert_eq!(page.path, crate::graduation::proof_path(&run.id));
    assert_eq!(page.html, PAGE);
    assert_eq!(page.size, PAGE.len() as u64);
    let wire = serde_json::to_value(&page).unwrap();
    assert_eq!(wire["size"], PAGE.len());
    assert_eq!(read_proof_impl(&fx.app, "g-none").unwrap_err(), "run_not_found");
}

// POD-FR-PVYT, POD-FR-PPPU: a page that is not saved is neither read nor
// published.
#[test]
fn a_missing_page_is_neither_read_nor_published() {
    let fx = fixture_with_proof(Some(true));
    let (run, _) = missing_run(&fx);
    assert_eq!(read_proof_impl(&fx.app, &run.id).unwrap_err(), "proof_not_saved");
    assert_eq!(publish_proof_impl(&fx.app, &run.id).unwrap_err(), "proof_not_saved");
}

// POD-FR-PPPU: a project with no GitHub remote publishes nothing.
#[test]
fn a_publish_with_no_github_remote_is_refused() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let done = fx.drive(
        &run,
        ScriptedDispatch::new(vec![
            Turn::work().writing("src/panel.ts", "1\n"),
            Turn::ready(),
            proof_writing(&run.id, PAGE),
        ]),
    );
    assert_eq!(publish_proof_impl(&fx.app, &done.id).unwrap_err(), "no remote configured");
}
