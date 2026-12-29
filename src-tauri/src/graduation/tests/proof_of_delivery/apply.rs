//! The proof step of an OpenSpec apply run (`POD-proof-of-delivery.md`
//! POD-FR-LWJV, POD-FR-WMGJ, POD-FR-JGGH).

use super::*;
use crate::graduation::openspec_start::propose_data;
use crate::graduation::proof::status::change_status;
use crate::graduation::proof::ProofStatusState;
use crate::graduation::tests::change_runs::{
    change_fixture, change_stream, start_apply, ALL_DONE, CHANGE,
};

// POD-FR-LWJV, POD-FR-WMGJ, POD-FR-YQXC, POD-FR-JGGH: an apply run stores its
// proof beside the task of the propose run that wrote its change, and the
// stored record names the change. A run that corrects the apply run, also
// through an earlier correction, replaces that proof.
// POD-FR-TZAV: that proof starts at the apply run.
#[test]
fn an_apply_run_stores_the_proof_beside_the_task_of_its_change() {
    let (fx, _, _) = change_fixture(ALL_DONE);
    fx.app.manage(ProofSwitch(Some(true)));
    let stream = change_stream(&fx, "editor");
    let task = fx.task("Add logout");
    let mut proposed = fx.enqueue_for(&stream, "Add a logout button.", &task);
    proposed.openspec = Some(propose_data(CHANGE));
    proposed.state = GraduationRunState::Completed;
    proposed.commits = vec![head_of(&stream.worktree()).to_string()];
    save_run(&fx.app, &mut proposed).unwrap();
    fx.allow_execution();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let run = start_apply(&fx, &stream).expect("an apply start");
    fx.app.state::<GraduationState>().set_loop_enabled(true);
    let turn_tasks = format!("openspec/changes/{CHANGE}/tasks.md");
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work()
            .writing("src/logout.ts", "1\n")
            .writing(&turn_tasks, "- [x] Add the button\n- [x] Wire the call\n"),
        Turn::ready(),
        proof_writing(&run.id, PAGE),
    ]);

    let done = fx.drive(&run, dispatch);

    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(
        (done.proof.state, done.proof.task_id.as_deref()),
        (ProofState::Saved, Some(task.as_str()))
    );
    let stored = crate::tasks::proof::read_stored_proof(&store_of(&fx), &task).expect("stored");
    let named = Some(CHANGE.to_string());
    assert_eq!((stored.record.run_id, stored.record.change), (run.id.clone(), named.clone()));
    let shown = change_status(&fx.app, Some(stream.id.as_str()), CHANGE).unwrap();
    assert_eq!((shown.state, shown.task_id), (ProofStatusState::Saved, Some(task.clone())));

    let mut corrected = run.id;
    for text in ["Wrong label", "Wrong color"] {
        fx.app.state::<GraduationState>().set_loop_enabled(false);
        let fix = crate::graduation::start_send_back_run(&fx.app, &corrected, text).expect("a run");
        fx.app.state::<GraduationState>().set_loop_enabled(true);
        let dispatch = ScriptedDispatch::new(vec![
            Turn::work().writing("src/logout.ts", text),
            Turn::ready(),
            proof_writing(&fix.id, PAGE),
        ]);
        let driven = fx.drive(&fix, dispatch.clone());
        assert_eq!(driven.proof.task_id.as_deref(), Some(task.as_str()), "{text}");
        // POD-FR-TZAV: the page is about the apply run and its corrections. The
        // propose run ends the series.
        let context = dispatch.of_part("proof")[0].input["proof"].clone();
        assert_eq!(context["task_base_commit"].as_str(), done.base_commit.as_deref(), "{text}");
        assert_ne!(driven.base_commit, done.base_commit, "{text}");
        let stored = crate::tasks::proof::read_stored_proof(&store_of(&fx), &task).unwrap();
        assert_eq!((stored.record.run_id, stored.record.change), (fix.id.clone(), named.clone()));
        let shown = change_status(&fx.app, Some(stream.id.as_str()), CHANGE).unwrap();
        assert_eq!(shown.run_id, Some(fix.id.clone()));
        corrected = fix.id;
    }
}
