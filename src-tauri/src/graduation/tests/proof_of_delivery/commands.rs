//! The commands of the proof of delivery (`POD-proof-of-delivery.md` contract
//! surface).

use super::*;
use crate::graduation::proof::{
    publish_proof_impl, read_proof_impl, read_task_proof_impl, restart_proof_step_with,
};

/// A `completed` run of `fx` whose page is missing.
fn missing_run(fx: &Fixture) -> (GraduationRun, crate::streams::WorkStream) {
    let stream = fx.stream("editor");
    let run = enqueue_task(fx, &stream, "Add the empty state to the panel.");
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

/// A `completed` run of `fx` over a task of its own, whose page is saved.
fn saved_run(fx: &Fixture, name: &str) -> (GraduationRun, crate::streams::WorkStream) {
    let stream = fx.stream(name);
    let task = fx.task(&format!("Task of {name}"));
    let (done, _) = driven_on(fx, &stream, &task, |id| proof_writing(id, PAGE));
    assert_eq!(done.proof.state, ProofState::Saved);
    (done, stream)
}

// POD-FR-FBSH, POD-FR-DZLU, POD-FR-COMT: a restart of a missing page makes a
// new proof step on the branch of the run. The status is `making` while the
// turn runs. The run keeps its state, and the stored proof is written.
// GRD-FR-DPQX: a `waiting` run is the same as a `completed` run here.
#[test]
fn a_restart_stores_the_page_and_the_run_keeps_its_state() {
    for state in [GraduationRunState::Completed, GraduationRunState::Waiting] {
        restart_stores_the_page(state);
    }
}

fn restart_stores_the_page(state: GraduationRunState) {
    let fx = fixture_with_proof(Some(true));
    let (mut run, stream) = missing_run(&fx);
    run.state = state;
    save_run(&fx.app, &mut run).unwrap();
    let app = fx.app.clone();
    let task = run.input.task_id.clone();
    let older = crate::tasks::proof::StoredProofRecord {
        run_id: "g-older".into(),
        run_name: "older".into(),
        run_created_at: "2000-01-01T00:00:00Z".into(),
        change: None,
        saved_at: "2000-01-01T00:00:00Z".into(),
    };
    crate::tasks::proof::write_stored_proof(&store_of(&fx), &task, b"<html>old</html>", &older)
        .unwrap();
    // POD-FR-JZRN: the work of the author in the stream, not committed.
    let worktree = stream.worktree();
    std::fs::write(worktree.join("README.md"), "author edit\n").unwrap();
    std::fs::write(worktree.join("notes.txt"), "author note\n").unwrap();
    let during = Arc::new(Mutex::new(None));
    let seen = during.clone();
    let turn = proof_writing(&run.id, PAGE).writing("src/stray.ts", "2\n").doing(move || {
        *seen.lock().unwrap() =
            Some(crate::graduation::proof::status::task_status(&app, &task).unwrap().state);
    });
    let dispatch = ScriptedDispatch::new(vec![turn]);

    let started = restart_proof_step_with(&fx.app, &run.id, dispatch.clone(), true)
        .expect("the restart is accepted");

    assert_eq!(started.state, state);
    assert_eq!(started.proof.state, ProofState::Running);
    let done = fx.reload(&run.id);
    assert_eq!(done.state, state);
    assert_eq!(done.proof.state, ProofState::Saved);
    assert_eq!(*during.lock().unwrap(), Some(crate::graduation::proof::ProofStatusState::Making));
    let stored = stored_of(&fx, &run).unwrap();
    assert_eq!((stored.record.run_id, stored.page), (run.id.clone(), PAGE.as_bytes().to_vec()));
    assert_eq!(done.commits, vec![head_of(&worktree).to_string()]);
    let read = |path: &str| std::fs::read_to_string(worktree.join(path)).unwrap();
    assert_eq!(
        (read("README.md"), read("notes.txt")),
        ("author edit\n".into(), "author note\n".into())
    );
    assert!(!worktree.join("src/stray.ts").exists());
    assert_eq!(dispatch.of_part("proof").len(), 1);
    // POD-FR-DZLU: the queue is given back when the step ends.
    assert!(fx.app.state::<GraduationState>().holder_of(&stream.id).is_none());
}

// POD-FR-AGCE, POD-FR-TZAV: a restarted step on a branch that holds the work of
// a later run is about the work of its own task.
#[test]
fn a_restart_is_not_about_the_work_of_a_later_run() {
    let fx = fixture_with_proof(Some(true));
    let (first, stream) = missing_run(&fx);
    let (second, _) = driven_on(&fx, &stream, &first.input.task_id, |_| Turn::work());
    assert_eq!(second.proof.state, ProofState::Missing);
    let other = fx.task("Another task");
    let (later, _) = driven_on(&fx, &stream, &other, |id| proof_writing(id, PAGE));
    assert_eq!(later.commits, vec![head_of(&stream.worktree()).to_string()]);
    let dispatch = ScriptedDispatch::new(vec![proof_writing(&second.id, PAGE)]);

    restart_proof_step_with(&fx.app, &second.id, dispatch.clone(), true).expect("accepted");

    let turn = &dispatch.of_part("proof")[0];
    let context = &turn.input["proof"];
    assert_eq!(context["work_commit"].as_str(), second.commits.last().map(String::as_str));
    assert_eq!(context["task_base_commit"].as_str(), first.base_commit.as_deref());
    let mut of_task = vec!["src/panel.ts".to_string(), format!("src/{}.ts", second.id)];
    of_task.sort();
    assert_eq!(turn.path_list("changed_paths"), of_task);
}

// POD-FR-JZRN, POD-FR-VSOX: where the host cannot read what differs from the
// head, the restart starts no turn and discards nothing.
#[test]
fn a_restart_with_an_unreadable_working_copy_starts_no_turn() {
    let fx = fixture_with_proof(Some(true));
    let (run, stream) = missing_run(&fx);
    let worktree = stream.worktree();
    std::fs::write(worktree.join("notes.txt"), "author note\n").unwrap();
    let index = git2::Repository::open(&worktree).unwrap().path().join("index");
    std::fs::write(index, "not an index").unwrap();
    let dispatch = ScriptedDispatch::new(Vec::new());

    restart_proof_step_with(&fx.app, &run.id, dispatch.clone(), true).expect("accepted");

    let done = fx.reload(&run.id);
    assert_eq!(done.proof.error.as_deref(), Some(crate::graduation::PROOF_LAUNCH_FAILED));
    assert_eq!(dispatch.turns_taken(), 0);
    assert!(worktree.join("notes.txt").exists());
}

// POD-FR-AKZX: a run whose page is not missing, a run whose branch is gone,
// whose task is gone, or whose task holds a newer proof, and a run whose
// queue another run holds are refused, and nothing changes.
#[test]
fn a_restart_is_refused_where_it_cannot_run() {
    let fx = fixture_with_proof(Some(true));
    let (run, stream) = missing_run(&fx);
    let refusal =
        |id: &str| restart_proof_step_with(&fx.app, id, dispatch_of(Vec::new()), true).unwrap_err();
    let make_missing = |id: &str, task: &str| {
        let mut run = fx.reload(id);
        run.proof = ProofRecord::missing(Some(task.to_string()), "turn_failed");
        save_run(&fx.app, &mut run).unwrap();
    };

    let (other, other_stream) = saved_run(&fx, "other");
    assert_eq!(refusal(&other.id), "proof_not_missing");

    make_missing(&other.id, "no-such-task");
    assert_eq!(refusal(&other.id), "proof_no_task");

    let newer = crate::tasks::proof::StoredProofRecord {
        run_id: "g-newer".into(),
        run_name: "newer".into(),
        run_created_at: "2999-01-01T00:00:00Z".into(),
        change: None,
        saved_at: "2999-01-01T00:00:00Z".into(),
    };
    let task = &other.input.task_id;
    crate::tasks::proof::write_stored_proof(&store_of(&fx), task, PAGE.as_bytes(), &newer).unwrap();
    make_missing(&other.id, task);
    assert_eq!(refusal(&other.id), "proof_superseded");

    std::fs::remove_dir_all(other_stream.worktree()).unwrap();
    assert_eq!(refusal(&other.id), "proof_target_gone");

    assert_eq!(refusal("g-none"), "run_not_found");

    fx.hold_stream(&stream.id);
    assert_eq!(refusal(&run.id), "queue_busy");
    assert_eq!(fx.reload(&run.id).proof.state, ProofState::Missing);
}

// POD-FR-PVYT, POD-FR-QNZY: the page is read from the task, by run and by
// task. A read by task needs no branch. A task with no proof has none.
#[test]
fn the_stored_page_is_read_by_run_and_by_task() {
    let fx = fixture_with_proof(Some(true));
    let (done, stream) = saved_run(&fx, "editor");
    std::fs::remove_dir_all(stream.worktree()).unwrap();

    let page = read_proof_impl(&fx.app, &done.id).expect("the stored page");

    assert_eq!(page.html, PAGE);
    assert_eq!(page.run_id, done.id);
    let wire = serde_json::to_value(&page).unwrap();
    assert_eq!(wire["size"], PAGE.len());
    assert_eq!(wire["runId"], done.id.as_str());
    assert!(wire["runName"].is_string());
    assert_eq!(read_task_proof_impl(&fx.app, &done.input.task_id), Ok(page));
    let empty = fx.task("No proof");
    assert_eq!(read_task_proof_impl(&fx.app, &empty).unwrap_err(), "proof_not_saved");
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
    let (done, _) = saved_run(&fx, "editor");
    assert_eq!(publish_proof_impl(&fx.app, &done.id).unwrap_err(), "no remote configured");
}
