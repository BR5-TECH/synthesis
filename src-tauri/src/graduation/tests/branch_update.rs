//! A branch update that a work turn asks for, through the production loop
//! (`RBU-run-branch-update.md`, `RBT-request-branch-update-tool.md`). The
//! remote is scripted: it answers the tip of the target branch of the project.

use super::pull_request_support::{bind, Remote};
use super::scripted_turn::Turn;
use super::steering_log::steer;
use super::*;
use crate::graduation::branch_update::probe;
use crate::implementation_agents::SteeringMode;
use crate::tools::author_tools::AuthorDesk;

/// Commit `files` on the branch the project root holds: the target of a run.
fn land(root: &Path, files: &[(&str, &str)]) -> git2::Oid {
    let repo = git2::Repository::open(root).unwrap();
    let mut index = repo.index().unwrap();
    for (path, content) in files {
        std::fs::write(root.join(path), content).unwrap();
        index.add_path(Path::new(path)).unwrap();
    }
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = repo.signature().unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    repo.commit(Some("HEAD"), &signature, &signature, "landed", &tree, &[&head]).unwrap()
}

pub(super) type Answers = Arc<Mutex<Vec<Result<String, String>>>>;

/// A work turn that calls `request_branch_update` and keeps the answer.
pub(super) fn asking(answers: &Answers) -> Turn {
    let answers = answers.clone();
    Turn::work().with_desk(move |desk: Arc<dyn AuthorDesk>| {
        let answers = answers.clone();
        Box::pin(async move {
            assert!(desk.offers_branch_update());
            answers.lock().unwrap().push(desk.request_branch_update());
        })
    })
}

struct Case {
    fx: Fixture,
    stream: crate::streams::WorkStream,
    run: GraduationRun,
    remote: Arc<Remote>,
}

fn case() -> Case {
    let fx = Fixture::new();
    let remote = bind(&fx);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    Case { fx, stream, run, remote }
}

impl Case {
    fn head(&self) -> (Vec<git2::Oid>, git2::Repository, git2::Oid) {
        let repo = git2::Repository::open(&self.stream.worktree_path).unwrap();
        let (parents, id) = {
            let head = repo.head().unwrap().peel_to_commit().unwrap();
            (head.parent_ids().collect(), head.id())
        };
        (parents, repo, id)
    }

    fn committed(&self, path: &str) -> Option<String> {
        let (_, repo, id) = self.head();
        let tree = repo.find_commit(id).unwrap().tree().unwrap();
        let entry = tree.get_path(Path::new(path)).ok()?;
        let blob = repo.find_blob(entry.id()).unwrap();
        Some(String::from_utf8_lossy(blob.content()).into_owned())
    }

    fn seed(&self) -> git2::Oid {
        git2::Oid::from_str(self.run.base_commit.as_deref().unwrap_or_default())
            .unwrap_or_else(|_| self.head().1.head().unwrap().peel_to_commit().unwrap().id())
    }
}

fn updates(seen: &Seen) -> Vec<serde_json::Value> {
    seen.input.get("branch_updates").and_then(|v| v.as_array()).cloned().unwrap_or_default()
}

// RBU-FR-LVSE, RBU-FR-NBXR, RBU-FR-TJOG, RBU-FR-CMYD, RBU-FR-FQHN, RBU-FR-ZKPA,
// RBU-FR-KDRL, RBU-FR-JQXU, RBU-FR-SFLC, RBU-FR-PYHM, RBU-FR-MZEC, RBU-FR-IXGU:
// the update comes into a working copy with uncommitted work, the run goes on in
// the same session and pass, and only its own work is reviewed.
#[test]
fn a_work_turn_takes_new_code_of_the_target_and_goes_on() {
    let case = case();
    let seed = case.seed();
    let target = land(&case.fx.root(), &[("target.txt", "new on the target\n")]);
    let answers = Answers::default();
    let dispatch = ScriptedDispatch::new(vec![
        asking(&answers).writing("run.txt", "work of the run\n").with_session("s1"),
        Turn::work(),
        Turn::ready(),
    ]);

    let done = case.fx.drive(&case.run, dispatch.clone());

    assert_eq!(answers.lock().unwrap().as_slice(), &[Ok(case.stream.base_branch.clone())]);
    let work = dispatch.of_part("work");
    assert_eq!(work.len(), 2);
    assert_eq!((work[1].pass, work[1].resume_session.as_deref()), (1, Some("s1")));
    assert_eq!(work[1].tree.get("target.txt").map(String::as_str), Some("new on the target\n"));
    assert_eq!(work[1].tree.get("run.txt").map(String::as_str), Some("work of the run\n"));
    assert_eq!(updates(&work[1])[0]["result"], "updated");
    assert_eq!(work[1].input["changed_paths"], serde_json::json!(["run.txt"]));
    assert_eq!(dispatch.of_part("review")[0].diff_paths, ["run.txt"]);

    assert_eq!(done.branch_updates.len(), 1, "one record of the update");
    assert_eq!(done.branch_updates[0].target_commit, Some(target.to_string()));
    assert_eq!(done.checkpoint.branch_update.requested, None);
    let (parents, repo, head) = case.head();
    assert_eq!(parents, [seed, target], "the commit records the target");
    assert_eq!(case.committed("target.txt").as_deref(), Some("new on the target\n"));
    assert_eq!(case.committed("run.txt").as_deref(), Some("work of the run\n"));

    let original = repo.find_commit(head).unwrap();
    let reverted =
        crate::graduation::commit::revert_in_memory(&repo, &original, &done.commits).unwrap();
    let tree = reverted.tree().unwrap();
    assert!(tree.get_name("target.txt").is_some(), "the target stays");
    assert!(tree.get_name("run.txt").is_none(), "the work of the run goes");
}

// RBU-FR-YIZS, RBU-FR-ATKY, RBU-FR-EBOR, RBU-FR-FQHN: a conflict is not a
// failure, a marker that a `ready` review left is not committed, and a second
// update keeps the resolution.
#[test]
fn a_conflict_is_resolved_and_a_second_update_keeps_the_resolution() {
    let case = case();
    // A commit of the stream that the target does not fit.
    land(Path::new(&case.stream.worktree_path), &[("README.md", "from the stream\n")]);
    land(&case.fx.root(), &[("README.md", "from the target\n")]);
    let answers = Answers::default();
    let root = case.fx.root();
    let dispatch = ScriptedDispatch::new(vec![
        asking(&answers).writing("README.md", "from the run\n"),
        // Leaves the markers, and the review misses them.
        Turn::work(),
        Turn::ready(),
        asking(&answers).writing("README.md", "from both\n").doing(move || {
            land(&root, &[("later.txt", "later\n")]);
        }),
        Turn::work(),
        Turn::ready(),
    ]);

    let done = case.fx.drive(&case.run, dispatch.clone());

    let work = dispatch.of_part("work");
    let marked = work[1].tree.get("README.md").expect("the conflicting file");
    assert!(marked.starts_with("<<<<<<< the work of this run\nfrom the run\n"), "{marked}");
    assert!(marked.contains("from the target\n>>>>>>> the target branch"), "{marked}");
    assert_eq!(updates(&work[1])[0]["conflicting_paths"], serde_json::json!(["README.md"]));
    let review = &dispatch.of_part("review")[0];
    assert_eq!(updates(review)[0]["conflicting_paths"], serde_json::json!(["README.md"]));
    assert_eq!((work[2].pass, work[2].purpose.as_str()), (2, "revise"));
    assert_eq!(work[3].tree.get("README.md").map(String::as_str), Some("from both\n"));
    assert_eq!(work[3].tree.get("later.txt").map(String::as_str), Some("later\n"));
    assert_eq!(updates(&work[3]).len(), 2);
    assert_eq!(done.branch_updates.len(), 2);
    assert_eq!(case.committed("README.md").as_deref(), Some("from both\n"));
    assert_eq!(case.committed("later.txt").as_deref(), Some("later\n"));
    let (_, repo, _) = case.head();
    let first = repo.find_commit(git2::Oid::from_str(&done.commits[0]).unwrap()).unwrap();
    let refused = crate::graduation::commit::revert_in_memory(&repo, &first, &done.commits);
    assert!(format!("{:?}", refused.err()).contains("revert_conflict"));
}

// RBU-FR-VNTA, RBU-FR-OMEF, RBU-FR-UAVE: with nothing new, and with no network,
// no file and no parent changes, and a fourth ask in a row is refused.
#[test]
fn an_update_with_nothing_new_or_no_network_changes_nothing() {
    let case = case();
    let seed = case.seed();
    let answers = Answers::default();
    let offline = {
        let remote = case.remote.clone();
        move |error: Option<&str>| {
            *remote.fetch_error.lock().unwrap() = error.map(str::to_string);
        }
    };
    let online = offline.clone();
    let dispatch = ScriptedDispatch::new(vec![
        asking(&answers).writing("run.txt", "work of the run\n"),
        asking(&answers).doing(move || offline(Some("github_unreachable"))),
        asking(&answers).doing(move || online(None)),
        asking(&answers),
        Turn::ready(),
    ]);

    let done = case.fx.drive(&case.run, dispatch.clone());

    let results: Vec<_> =
        done.branch_updates.iter().map(|u| (u.result, u.failure.as_deref())).collect();
    assert_eq!(
        results,
        [
            (BranchUpdateResult::UpToDate, None),
            (BranchUpdateResult::Failed, Some("github_unreachable")),
            (BranchUpdateResult::UpToDate, None),
        ]
    );
    assert_eq!(
        answers.lock().unwrap()[3],
        Err(crate::graduation::branch_update::IDLE_REFUSAL.to_string())
    );
    let work = dispatch.of_part("work");
    assert_eq!(work[3].tree, work[1].tree, "the failed update changed no file");
    assert_eq!(updates(&work[1])[0]["result"], "up_to_date");
    assert_eq!(updates(&work[2])[1]["failure"], "github_unreachable");
    assert_eq!(case.head().0, [seed], "no target parent");
}

// RBU-FR-TRVF, RBU-FR-LCAZ, RBU-FR-HWTC: a message of the author during a review
// turn goes to a work turn of the same pass, also when the review is ready.
#[test]
fn a_message_during_a_review_goes_to_a_work_turn_before_the_commit() {
    let case = case();
    let seed = case.seed();
    let target = land(&case.fx.root(), &[("target.txt", "new on the target\n")]);
    let answers = Answers::default();
    let (app, run_id) = (case.fx.app.clone(), case.run.id.clone());
    let review = Turn::ready().with_desk(move |desk: Arc<dyn AuthorDesk>| {
        let (app, run_id) = (app.clone(), run_id.clone());
        Box::pin(async move {
            assert!(!desk.offers_branch_update(), "a review turn has no update tool");
            desk.tools_attached();
            steer(&app, &run_id, "pull main", SteeringMode::AfterStep).expect("a steerable turn");
        })
    });
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("run.txt", "work of the run\n").with_session("s1"),
        review,
        asking(&answers),
        Turn::work(),
        Turn::ready(),
    ]);

    let done = case.fx.drive(&case.run, dispatch.clone());

    let work = dispatch.of_part("work");
    assert_eq!(work.len(), 3);
    assert_eq!((work[1].pass, work[1].resume_session.as_deref()), (1, Some("s1")));
    assert_eq!(work[1].tree.get("target.txt"), None, "the review changed no file");
    let steering = work[1].input["author_steering"].as_array().expect("steering");
    assert_eq!(steering[0]["text"], "pull main");
    assert_eq!(steering[0]["turn_kind"], "review");
    assert_eq!(dispatch.of_part("review").len(), 2);
    assert_eq!(done.commits.len(), 1, "one commit, after the second review");
    assert_eq!(case.head().0, [seed, target]);
}

fn pausing(case: &Case) -> impl Fn() + Send + Sync + 'static {
    let (app, run_id) = (case.fx.app.clone(), case.run.id.clone());
    move || {
        crate::graduation::pause_graduation_run(app.clone(), run_id.clone(), Default::default())
            .expect("paused");
    }
}

fn go_on(case: &Case, turns: Vec<Turn>) -> (GraduationRun, Arc<ScriptedDispatch>) {
    // Continue starts no loop of its own, so the scripted one below runs.
    let state = case.fx.app.state::<GraduationState>();
    state.set_loop_enabled(false);
    crate::graduation::continue_graduation_run(
        case.fx.app.clone(),
        case.run.id.clone(),
        Default::default(),
    )
    .expect("continued");
    state.set_loop_enabled(true);
    let dispatch = ScriptedDispatch::new(turns);
    (case.fx.drive(&case.run, dispatch.clone()), dispatch)
}

fn in_worktree(case: &Case, path: &str) -> Option<String> {
    std::fs::read_to_string(Path::new(&case.stream.worktree_path).join(path)).ok()
}

// RBU-FR-TJOG, RBU-FR-ATKY: a stopped turn keeps its request and its work, and a
// stop during the resolution commits no marker.
#[test]
fn a_stopped_run_keeps_its_request_and_commits_no_marker() {
    let case = case();
    land(&case.fx.root(), &[("README.md", "from the target\n")]);
    let answers = Answers::default();
    let asks = asking(&answers).writing("README.md", "from the run\n").doing(pausing(&case));

    let stopped = case.fx.drive(&case.run, ScriptedDispatch::new(vec![asks]));

    assert!(stopped.checkpoint.branch_update.requested.is_some());
    assert_eq!(in_worktree(&case, "README.md").as_deref(), Some("from the run\n"));

    // RBU-FR-PWXD: a run that Continue queued can be paused during the fetch.
    case.remote.during("fetch", pausing(&case));
    let (stopped, _) = go_on(&case, Vec::new());
    assert!(stopped.branch_updates.is_empty());
    assert!(stopped.checkpoint.branch_update.requested.is_some());

    // The pause commits the work of the stopped turn.
    let (before, head) = (stopped.commits.clone(), case.head().2);

    let (stopped, _) = go_on(&case, vec![Turn::work().doing(pausing(&case))]);

    assert_eq!(stopped.branch_updates.len(), 1);
    assert_eq!(stopped.commits, before, "no commit holds a marker");
    let marked = in_worktree(&case, "README.md").expect("the conflicting file");
    assert!(marked.starts_with("<<<<<<< the work of this run\n"), "{marked}");
    assert_eq!(case.head().2, head);
}

/// Start `command` while the write of the update of this run stands. It can
/// run only after the write, and the loop waits for it there.
fn during_the_write(
    case: &Case,
    command: impl FnOnce(tauri::AppHandle<Runtime>, String) + Send + 'static,
) {
    let (app, run_id) = (case.fx.app.clone(), case.run.id.clone());
    let command = Mutex::new(Some(command));
    let started = Mutex::new(None);
    probe::set(&case.run.id, move |at| {
        let held = || app.state::<GraduationState>().is_write_held();
        match at {
            probe::At::Write => {
                let Some(command) = command.lock().unwrap().take() else { return };
                assert!(held(), "no command of the author can run during the write");
                let (app, run_id) = (app.clone(), run_id.clone());
                *started.lock().unwrap() = Some(std::thread::spawn(move || command(app, run_id)));
            }
            probe::At::Recorded => assert!(held(), "nor before the update is recorded"),
            probe::At::Release => {
                if let Some(command) = started.lock().unwrap().take() {
                    command.join().expect("the command of the author");
                }
            }
        }
    });
}

/// The record and the files of an application that stopped during the write
/// that takes `target` over `seed`.
fn leave_half_written(case: &Case, run: &mut GraduationRun, seed: git2::Oid, target: git2::Oid) {
    let (_, repo, _) = case.head();
    let tree_of = |id: git2::Oid| repo.find_commit(id).unwrap().tree_id().to_string();
    run.checkpoint.branch_update.applying = Some(crate::graduation::record::ApplyingUpdate {
        before_tree: tree_of(seed),
        merged_tree: tree_of(target),
    });
    crate::graduation::runs::save_run(&case.fx.app, run).unwrap();
    std::fs::write(Path::new(&case.stream.worktree_path).join("target.txt"), "half").unwrap();
}

// RBU-FR-CZWN, RBU-FR-BVKT: the launch and a discard each undo a write that did
// not end, while no command can change the run.
#[test]
fn a_launch_and_a_discard_undo_a_write_that_did_not_end() {
    for at_launch in [true, false] {
        let mut case = case();
        let seed = case.seed();
        let target = land(&case.fx.root(), &[("target.txt", "new on the target\n")]);
        if at_launch {
            case.run.state = GraduationRunState::Working;
        }
        let mut run = case.run.clone();
        leave_half_written(&case, &mut run, seed, target);
        let (app, held) = (case.fx.app.clone(), Arc::new(Mutex::new(Vec::new())));
        let seen = held.clone();
        probe::set(&run.id, move |_| {
            seen.lock().unwrap().push(app.state::<GraduationState>().is_write_held());
        });

        if at_launch {
            let queue = crate::graduation::project_queue(&case.fx.app).expect("the queue");
            crate::graduation::sweep_abandoned_runs(&case.fx.app, &queue);
        } else {
            crate::graduation::discard_run_in_process(&case.fx.app, run.id.clone())
                .expect("discarded");
        }

        assert_eq!(held.lock().unwrap().as_slice(), &[true], "at launch: {at_launch}");
        assert_eq!(case.fx.reload(&run.id).checkpoint.branch_update.applying, None);
        assert_eq!(in_worktree(&case, "target.txt"), None, "at launch: {at_launch}");
    }
}

// RBU-FR-BVKT, RBU-FR-CZWN: a discard during the write comes after it, so no
// part of a merge stays and nothing is committed.
#[test]
fn a_discard_during_the_write_leaves_no_partly_done_merge() {
    let case = case();
    let seed = case.seed();
    land(&case.fx.root(), &[("target.txt", "new on the target\n")]);
    during_the_write(&case, |app, run_id| {
        crate::graduation::discard_run_in_process(&app, run_id).expect("discarded");
    });
    let answers = Answers::default();
    let asks = asking(&answers).writing("run.txt", "work of the run\n");

    let done = case.fx.drive(&case.run, ScriptedDispatch::new(vec![asks]));

    assert_eq!(done.state, GraduationRunState::Discarded);
    assert_eq!(done.checkpoint.branch_update.applying, None);
    assert_eq!(done.checkpoint.branch_update.requested, None);
    assert_eq!(in_worktree(&case, "target.txt").as_deref(), Some("new on the target\n"));
    assert_eq!(in_worktree(&case, "run.txt").as_deref(), Some("work of the run\n"));
    let (_, repo, head) = case.head();
    assert_eq!(head, seed);
    assert!(!repo.path().join("synthesis-index.lock").exists());
}

// RBU-FR-BVKT, RBU-FR-SFLC: a pause and a Continue during the write come after
// it, and the next commits keep the files of the target.
#[test]
fn a_pause_and_a_continue_during_the_write_keep_the_merge() {
    let case = case();
    let seed = case.seed();
    let target = land(&case.fx.root(), &[("target.txt", "new on the target\n")]);
    during_the_write(&case, |app, run_id| {
        // The loop that wrote goes on, and Continue must not start another one.
        app.state::<GraduationState>().set_loop_enabled(false);
        crate::graduation::pause_graduation_run(app.clone(), run_id.clone(), Default::default())
            .expect("paused");
        crate::graduation::continue_graduation_run(app, run_id, Default::default())
            .expect("continued");
    });
    let answers = Answers::default();
    let asks = asking(&answers).writing("run.txt", "work of the run\n");

    let queued = case.fx.drive(&case.run, ScriptedDispatch::new(vec![asks]));

    assert_eq!(queued.state, GraduationRunState::Queued);
    assert_eq!(queued.checkpoint.branch_update.applying, None);
    assert_eq!(queued.branch_updates.len(), 1);
    assert_eq!(case.head().0, [seed, target], "the stopped turn commits the merge");

    case.fx.app.state::<GraduationState>().set_loop_enabled(true);
    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    let done = case.fx.drive(&case.run, dispatch.clone());

    // The work is done and committed: the run waits on its pull request.
    assert_eq!(done.state, GraduationRunState::Waiting);
    assert_eq!(
        dispatch.of_part("work")[0].tree.get("target.txt").map(String::as_str),
        Some("new on the target\n")
    );
    assert_eq!(case.committed("target.txt").as_deref(), Some("new on the target\n"));
    assert_eq!(case.committed("run.txt").as_deref(), Some("work of the run\n"));
}

// RBU-FR-PWXD, RBU-FR-CZWN, RBU-FR-BVKT, RBU-FR-SFLC, RBU-FR-JQXU: a pause during the fetch
// writes nothing. A write that did not end is undone before the update, and a
// run that cannot undo it runs no turn. The update alone is committed, and it
// counts as no work of the run.
#[test]
fn an_update_that_did_not_end_is_undone_before_it_runs_again() {
    let case = case();
    let seed = case.seed();
    let target = land(&case.fx.root(), &[("target.txt", "new on the target\n")]);
    let answers = Answers::default();
    case.remote.during("fetch", pausing(&case));

    let mut paused = case.fx.drive(&case.run, ScriptedDispatch::new(vec![asking(&answers)]));

    assert!(paused.checkpoint.branch_update.requested.is_some());
    assert_eq!((in_worktree(&case, "target.txt"), paused.branch_updates.len()), (None, 0));

    leave_half_written(&case, &mut paused, seed, target);
    let (_, repo, _) = case.head();
    let lock = repo.path().join("index.lock");
    std::fs::write(&lock, "").unwrap();

    let (blocked, dispatch) = go_on(&case, Vec::new());

    assert_eq!(
        blocked.blocker.as_ref().map(|blocker| blocker.code.as_str()),
        Some("branch_update_not_restored")
    );
    assert!(dispatch.seen().is_empty());
    assert!(blocked.checkpoint.branch_update.requested.is_some());

    std::fs::remove_file(&lock).unwrap();
    // The lock that a killed process left of its write.
    std::fs::write(repo.path().join("synthesis-index.lock"), "").unwrap();
    let (done, _) = go_on(&case, vec![Turn::work(), Turn::ready()]);

    assert_eq!(case.head().0, [seed, target]);
    assert_eq!(case.committed("target.txt").as_deref(), Some("new on the target\n"));
    assert_eq!(done.checkpoint.changed_paths, Vec::<String>::new());
}

// RBU-FR-HMBQ, RBU-FR-OMEF: an update that would write over an ignored file
// fails and changes nothing.
#[test]
fn an_update_over_an_ignored_file_fails() {
    let case = case();
    let seed = case.seed();
    let exclude = case.fx.root().join(".git/info/exclude");
    let rules = std::fs::read_to_string(&exclude).unwrap_or_default();
    std::fs::write(&exclude, format!("{rules}\nlocal.env\n")).unwrap();
    land(&case.fx.root(), &[("local.env", "from the target\n")]);
    let answers = Answers::default();
    let dispatch = ScriptedDispatch::new(vec![
        asking(&answers).writing("local.env", "the author's\n").writing("run.txt", "work\n"),
        Turn::work(),
        Turn::ready(),
    ]);

    let done = case.fx.drive(&case.run, dispatch);

    assert_eq!(done.branch_updates[0].failure.as_deref(), Some("would_overwrite"));
    assert_eq!(in_worktree(&case, "local.env").as_deref(), Some("the author's\n"));
    assert_eq!(case.head().0, [seed]);
}
