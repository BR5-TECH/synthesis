//! The proof step of an OpenSpec apply run (`POD-proof-of-delivery.md`
//! POD-FR-LWJV, POD-FR-WMGJ, POD-FR-JGGH).

use super::*;
use crate::graduation::openspec_start::propose_data;
use crate::graduation::proof::status::change_status;
use crate::graduation::proof::ProofStatusState;
use crate::graduation::tests::change_runs::{
    change_fixture, change_stream, start_apply, ALL_DONE, CHANGE,
};

// POD-FR-LWJV, POD-FR-WMGJ, POD-FR-JGGH: an apply run stores its proof beside
// the draft of the propose run that wrote its change, and the stored record
// names the change.
#[test]
fn an_apply_run_stores_the_proof_beside_the_draft_of_its_change() {
    let (fx, _, _) = change_fixture(ALL_DONE);
    fx.app.manage(ProofSwitch(Some(true)));
    let stream = change_stream(&fx, "editor");
    let draft = fx.draft("Add logout");
    let mut proposed = fx.enqueue_for(&stream, "Add a logout button.", &draft);
    proposed.openspec = Some(propose_data(CHANGE));
    proposed.state = GraduationRunState::Completed;
    proposed.commits = vec![head_of(&stream.worktree()).to_string()];
    save_run(&fx.app, &mut proposed).unwrap();
    fx.allow_execution();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let run = start_apply(&fx, &stream).expect("an apply start");
    fx.app.state::<GraduationState>().set_loop_enabled(true);
    let tasks = format!("openspec/changes/{CHANGE}/tasks.md");
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work()
            .writing("src/logout.ts", "1\n")
            .writing(&tasks, "- [x] Add the button\n- [x] Wire the call\n"),
        Turn::ready(),
        proof_writing(&run.id, PAGE),
    ]);

    let done = fx.drive(&run, dispatch);

    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(
        (done.proof.state, done.proof.draft_id.as_deref()),
        (ProofState::Saved, Some(draft.as_str()))
    );
    let stored = crate::drafts::proof::read_stored_proof(&store_of(&fx), &draft).expect("stored");
    assert_eq!((stored.record.run_id, stored.record.change), (run.id, Some(CHANGE.to_string())));
    let shown = change_status(&fx.app, Some(stream.id.as_str()), CHANGE).unwrap();
    assert_eq!((shown.state, shown.draft_id), (ProofStatusState::Saved, Some(draft)));
}
