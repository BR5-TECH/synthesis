//! The proof step of a run (`POD-proof-of-delivery.md`; `GRD-graduation.md`
//! GRD-FR-YTVE, GRD-FR-XVUD; `GXD-graduation-execution.md` GXD-FR-KOEX).

use super::*;
use crate::graduation::proof::ProofSwitch;
use crate::graduation::tests::change_runs::commit_all;

mod apply;
mod commands;
mod privacy;
mod status;

/// A proof turn for the run of the id it is given.
type ProofTurn = Box<dyn Fn(&str) -> Turn>;

const PAGE: &str = "<!DOCTYPE html>\n<html><body><h1>Empty state</h1></body></html>\n";

/// A fixture whose proof step is `on`, or reads the project setting (`None`).
fn fixture_with_proof(on: Option<bool>) -> Fixture {
    let fx = Fixture::new();
    fx.app.manage(ProofSwitch(on));
    fx
}

/// A proof turn that writes `content` at the page path of `run_id`.
fn proof_writing(run_id: &str, content: &str) -> Turn {
    Turn::work().writing(&crate::graduation::proof_path(run_id), content)
}

/// A queued run over a task of the project, which the step needs
/// (POD-FR-WMGJ).
fn enqueue_task(fx: &Fixture, stream: &crate::streams::WorkStream, prompt: &str) -> GraduationRun {
    let task = fx.task(&format!("Task of {}", stream.name));
    fx.enqueue_for(stream, prompt, &task)
}

/// The store root of the project of `fx`.
fn store_of(fx: &Fixture) -> crate::fs::RootFs {
    let access = fx.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
    crate::fs::RootFs::new(fx.root(), access)
}

/// The stored proof of the task of `run`.
fn stored_of(fx: &Fixture, run: &GraduationRun) -> Option<crate::tasks::proof::StoredProof> {
    crate::tasks::proof::read_stored_proof(&store_of(fx), &run.input.task_id)
}

/// A stream run of `draft` driven with a work turn, a `ready` review, and
/// `proof`.
fn driven_on(
    fx: &Fixture,
    stream: &crate::streams::WorkStream,
    task: &str,
    proof: impl FnOnce(&str) -> Turn,
) -> (GraduationRun, Arc<ScriptedDispatch>) {
    let run = fx.enqueue_for(stream, "Add the empty state to the panel.", task);
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing(&format!("src/{}.ts", run.id), "1\n"),
        Turn::ready(),
        proof(&run.id),
    ]);
    (fx.drive(&run, dispatch.clone()), dispatch)
}

/// The commit the head of `worktree` stands at.
fn head_of(worktree: &Path) -> git2::Oid {
    let repo = git2::Repository::open(worktree).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    head.id()
}

// POD-FR-JUWC, POD-FR-KCGG, POD-FR-AGCE, POD-FR-IRCO, POD-FR-JZRN, POD-FR-NJGC,
// POD-FR-YQXC, POD-FR-OEND, POD-FR-WEUD, GRD-FR-YTVE, GXD-FR-KOEX: a `ready` review moves the run to
// `proving` after the commit. One `proof` turn runs in the working copy of the
// run. The page is stored beside the task, nothing is committed on the branch,
// and every change of the turn is discarded.
#[test]
fn a_ready_run_stores_the_proof_beside_its_task() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let run = enqueue_task(&fx, &stream, "Add the empty state to the panel.");
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        Turn::ready(),
        proof_writing(&run.id, PAGE).writing("src/stray.ts", "2\n").writing("README.md", "x\n"),
    ]);

    let done = fx.drive(&run, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed);
    let proof = &done.proof;
    assert_eq!(proof.state, ProofState::Saved);
    assert_eq!(proof.task_id.as_deref(), Some(run.input.task_id.as_str()));
    assert_eq!(proof.size, Some(PAGE.len() as u64));
    assert_eq!(proof.error, None);
    let wire = serde_json::to_value(&done).unwrap();
    assert_eq!(wire["proof"]["draftId"], run.input.task_id.as_str());
    let stored = stored_of(&fx, &run).expect("the stored proof");
    assert_eq!(stored.page, PAGE.as_bytes());
    assert_eq!(stored.record.run_id, run.id);
    assert_eq!(stored.record.run_created_at, run.created_at);
    assert_eq!(stored.record.change, None);
    let worktree = stream.worktree();
    let path = format!(".synthesis/proofs/{}.html", run.id);
    assert_eq!(done.commits.len(), 1, "the work commit alone");
    assert_eq!(done.commits[0], head_of(&worktree).to_string());
    // POD-FR-JZRN: the page and the stray file are gone, and the edit is back.
    assert!(!worktree.join(&path).exists());
    assert!(!worktree.join("src/stray.ts").exists());
    assert_eq!(std::fs::read_to_string(worktree.join("README.md")).unwrap(), "seed\n");
    assert_eq!(std::fs::read_to_string(worktree.join("src/panel.ts")).unwrap(), "1\n");

    let proofs = dispatch.of_part("proof");
    // GXD-FR-HAQW, GRL-FR-AXSN: no finding and no conflict is a proof turn's.
    assert!(proofs.iter().all(|turn| turn.addressable_ids.is_empty()));
    assert_eq!(proofs.len(), 1);
    let turn = &proofs[0];
    assert_eq!(turn.turn_kind, TurnKind::Proof);
    assert_eq!(canonical(&turn.directory), canonical(&worktree));
    assert_eq!(turn.result_contract, None);
    assert_eq!(
        turn.instruction_field("prompt").as_deref(),
        Some("Add the empty state to the panel.")
    );
    assert_eq!(turn.path_list("changed_paths"), vec!["src/panel.ts".to_string()]);
    let context = turn.input.get("proof").expect("the proof context");
    assert_eq!(context["output_path"], path.as_str());
    assert_eq!(context["review"][0]["verdict"], "ready");
    let skill = context["skill"].as_str().unwrap();
    assert!(skill.contains("name: proof-of-delivery"));
    assert!(skill.contains("at most 1500 words") && skill.contains("At most 6 on the page"));
    // POD-FR-WEUD: the turn is told that it can run the product, and where its files go.
    assert!(turn.instruction.contains("outside the working copy"));
    // GOB contract surface: the run ends at `done`.
    assert_eq!(done.observability.current_stage, GraduationVisualStage::Done);
}

// POD-FR-YQXC, POD-FR-AGCE, POD-FR-DEGH: a later run that ends with a missing
// page leaves the stored proof. A later saved proof replaces it. The stored
// page is in the input of no turn of the later run.
// POD-FR-TZAV: the page of the later run is about the work of each run of the
// task, and not of the last run alone.
#[test]
fn only_a_later_saved_proof_replaces_the_stored_one() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let task = fx.task("Empty state");
    let first_page = "<!DOCTYPE html><html><body>first-page-mark</body></html>";
    let (first, _) = driven_on(&fx, &stream, &task, |id| proof_writing(id, first_page));
    assert_eq!(first.proof.state, ProofState::Saved);

    let (missing, _) = driven_on(&fx, &stream, &task, |id| proof_writing(id, "Hello."));
    assert_eq!(missing.proof.state, ProofState::Missing);
    assert_eq!(stored_of(&fx, &missing).unwrap().record.run_id, first.id);

    let (third, dispatch) = driven_on(&fx, &stream, &task, |id| proof_writing(id, PAGE));
    let stored = stored_of(&fx, &third).expect("the stored proof");
    assert_eq!(
        (stored.record.run_id.as_str(), stored.page.as_slice()),
        (third.id.as_str(), PAGE.as_bytes())
    );
    let proofs = dispatch.of_part("proof");
    let context = proofs[0].input.get("proof").expect("the proof context");
    assert_eq!(context["task_base_commit"].as_str(), first.base_commit.as_deref());
    assert_ne!(first.base_commit, third.base_commit);
    let mut of_task = [&first, &missing, &third].map(|run| format!("src/{}.ts", run.id));
    of_task.sort();
    assert_eq!(proofs[0].path_list("changed_paths"), of_task);
    // A merge between the runs brings in other work, so the page is about the
    // last run alone.
    let worktree = stream.worktree();
    let repo = git2::Repository::open(&worktree).unwrap();
    let find = |id: &str| repo.find_commit(git2::Oid::from_str(id).unwrap()).unwrap();
    let (tip, beside) = (repo.find_commit(head_of(&worktree)).unwrap(), &first.base_commit);
    let parents = [&tip, &find(beside.as_deref().unwrap())];
    let who = repo.signature().unwrap();
    let merge = repo.commit(None, &who, &who, "merge", &tip.tree().unwrap(), &parents).unwrap();
    let after_merge = crate::graduation::proof::task_base::task_change(
        &fx.app,
        &third,
        &task,
        &worktree,
        &merge.to_string(),
    );
    assert_eq!(Some(&after_merge.base_commit), third.base_commit.as_ref());
    assert_eq!(after_merge.changed_paths, third.checkpoint.changed_paths);
    for turn in dispatch.seen() {
        assert!(!turn.instruction.contains("first-page-mark"), "{}", turn.part);
        let input = serde_json::to_string(&turn.input).unwrap();
        assert!(!input.contains("first-page-mark"), "{}", turn.part);
    }
    assert_eq!(
        crate::graduation::proof::read_proof_impl(&fx.app, &first.id).unwrap_err(),
        "proof_replaced"
    );
}

// POD-FR-LWJV, POD-FR-WMGJ: a run whose task is not in the project makes no
// proof step, and its proof state is `off`.
#[test]
fn a_run_with_no_task_makes_no_proof_step() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let dispatch =
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]);

    let done = fx.drive(&run, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(done.proof.state, ProofState::Off);
    assert!(dispatch.of_part("proof").is_empty());
}

// POD-FR-VSOX, POD-FR-IRCO: a file that is not an HTML document, no file, a
// question, a failed turn, and a refused launch each end the step with a
// missing page. Nothing more is committed and the run is `completed`.
#[test]
fn a_step_with_no_valid_page_records_a_missing_page_and_completes() {
    let cases: Vec<(&str, ProofTurn)> = vec![
        ("not_html", Box::new(|id: &str| proof_writing(id, "Hello, author."))),
        ("file_missing", Box::new(|_: &str| Turn::work().writing("src/stray.ts", "2\n"))),
        (
            "proof_asked_question",
            Box::new(|_: &str| Turn::answering(Answer::Escalate(vec!["Which colour?".into()]))),
        ),
        (
            "turn_failed",
            Box::new(|_: &str| Turn::answering(Answer::Process(ProcessOutcome::NonZeroExit))),
        ),
        (
            "launch_failed",
            Box::new(|_: &str| {
                Turn::answering(Answer::Unlaunchable(TurnFailure::from(
                    crate::tools::agent_exec::AgentExecutionError::IntegrationUnresolved(
                        "no_settings_store".into(),
                    ),
                )))
            }),
        ),
    ];
    for (code, proof_turn) in cases {
        let fx = fixture_with_proof(Some(true));
        let stream = fx.stream("editor");
        let run = enqueue_task(&fx, &stream, "Add the empty state to the panel.");
        let dispatch = ScriptedDispatch::new(vec![
            Turn::work().writing("src/panel.ts", "1\n"),
            Turn::ready(),
            proof_turn(&run.id),
        ]);

        let done = fx.drive(&run, dispatch);

        assert_eq!(done.state, GraduationRunState::Completed, "{code}");
        assert_eq!(done.proof.state, ProofState::Missing, "{code}");
        assert_eq!(done.proof.error.as_deref(), Some(code), "{code}");
        assert_eq!(done.proof.task_id.as_deref(), Some(run.input.task_id.as_str()), "{code}");
        assert!(stored_of(&fx, &run).is_none(), "{code}");
        assert_eq!(done.commits.len(), 1, "{code}: the work commit alone");
        let worktree = stream.worktree();
        assert!(!worktree.join("src/stray.ts").exists(), "{code}");
        let page = worktree.join(crate::graduation::proof_path(&run.id));
        assert!(!page.exists(), "{code}: an invalid page is not left behind");
        // POD-FR-PEOG: a question does not move the run to `awaiting_author`.
        assert!(done.escalation.is_none(), "{code}");
    }
}

// POD-FR-VSOX: a proof turn that reaches the total time limit of the run ends
// the step with a missing page, and the run moves to `completed`.
#[test]
fn a_proof_turn_at_the_total_time_limit_records_a_missing_page() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let mut run = enqueue_task(&fx, &stream, "Add the empty state to the panel.");
    // Less of the total time is left than the stage time limit, so the total
    // time ends the proof turn.
    let stage = crate::graduation::driver::phases::DEFAULT_STAGE_TIME_LIMIT_MS;
    let total = crate::graduation::driver::phases::DEFAULT_TOTAL_TIME_LIMIT_MS;
    run.turn_time_used_ms = total - stage + 60_000;
    crate::graduation::save_run(&fx.app, &mut run).unwrap();
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        Turn::ready(),
        Turn::answering(Answer::Process(ProcessOutcome::Timeout)),
    ]);

    let done = fx.drive(&run, dispatch);

    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(done.proof.state, ProofState::Missing);
    assert_eq!(done.proof.error.as_deref(), Some(crate::graduation::PROOF_TIMED_OUT));
    assert_eq!(done.commits.len(), 1, "the work commit alone");
}

// POD-FR-VSOX, POD-FR-CTEJ: a page that the host cannot store beside the task
// ends the step with a missing page and the code `store_failed`. The run moves
// to `completed`.
#[test]
fn a_page_that_cannot_be_stored_records_store_failed() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let run = enqueue_task(&fx, &stream, "Add the empty state to the panel.");
    // A folder stands where the page goes, so the write is refused.
    let folder = crate::tasks::task_dir(&store_of(&fx), &run.input.task_id).unwrap();
    std::fs::create_dir_all(folder.join("proof.html")).unwrap();
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        Turn::ready(),
        proof_writing(&run.id, PAGE),
    ]);

    let done = fx.drive(&run, dispatch);

    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(done.proof.state, ProofState::Missing);
    assert_eq!(done.proof.error.as_deref(), Some(crate::graduation::PROOF_STORE_FAILED));
    assert_eq!(done.commits.len(), 1, "the work commit alone");
}

// POD-FR-YQXC: a run that the author discards while its proof turn runs stores
// nothing.
#[test]
fn a_run_discarded_during_the_proof_turn_stores_nothing() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let run = enqueue_task(&fx, &stream, "Add the empty state to the panel.");
    let app = fx.app.clone();
    let id = run.id.clone();
    let discarding = proof_writing(&run.id, PAGE).doing(move || {
        crate::graduation::discard_graduation_run(
            app.clone(),
            id.clone(),
            None,
            Default::default(),
        )
        .expect("discarded in proving");
    });
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        Turn::ready(),
        discarding,
    ]);

    let done = fx.drive(&run, dispatch);

    assert_eq!(done.state, GraduationRunState::Discarded);
    assert!(stored_of(&fx, &run).is_none());
}

// POD-FR-NJGC, POD-FR-JZRN: a project that ignores the folder of the page
// still gets the page removed from the working copy.
#[test]
fn a_page_that_the_project_ignores_is_removed() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    std::fs::write(stream.worktree().join(".gitignore"), ".synthesis/proofs/\n").unwrap();
    commit_all(&stream.worktree(), "Ignore the proofs");
    let run = enqueue_task(&fx, &stream, "Add the empty state to the panel.");
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        Turn::ready(),
        proof_writing(&run.id, PAGE),
    ]);

    let done = fx.drive(&run, dispatch);

    assert_eq!(done.proof.state, ProofState::Saved);
    assert!(!stream.worktree().join(crate::graduation::proof_path(&run.id)).exists());
}

// POD-FR-AUVH, POD-FR-LWJV: with the setting off, no run makes a proof step,
// and the run's proof state is `off`.
#[test]
fn the_setting_off_makes_no_proof_step() {
    let fx = fixture_with_proof(None);
    let root = fx.root();
    let access = fx.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
    let store = crate::fs::RootFs::new(root, access);
    let record = crate::project_settings::factory_settings::FactorySettingsRecord {
        proof_of_delivery: false,
        ..Default::default()
    };
    crate::project_settings::factory_settings::save_factory_settings_to(&store, &record).unwrap();
    let stream = fx.stream("editor");
    let run = enqueue_task(&fx, &stream, "Add the empty state to the panel.");
    let dispatch =
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]);

    let done = fx.drive(&run, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(done.proof.state, ProofState::Off);
    assert!(dispatch.of_part("proof").is_empty());
    let wire = serde_json::to_value(&done).unwrap();
    assert_eq!(wire["proof"]["state"], "off");
}

// POD-FR-AUVH: the project setting is on by default.
#[test]
fn the_setting_is_on_by_default() {
    let fx = fixture_with_proof(None);
    assert!(crate::graduation::proof::setting_on(&fx.app));
}

// POD-FR-HERX, GRD-FR-MDQZ, GRD-FR-KSMB: a pause during the proof turn rests
// the run `interrupted`. Continue resumes at the proof step: no work turn and
// no review run again.
#[test]
fn a_paused_proof_step_resumes_at_the_proof_step() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let run = enqueue_task(&fx, &stream, "Add the empty state to the panel.");
    let app = fx.app.clone();
    let id = run.id.clone();
    let paused = Turn::work().doing(move || {
        let stored = crate::graduation::load_run(&app, &id).unwrap();
        assert_eq!(stored.state, GraduationRunState::Proving);
        assert_eq!(stored.proof.state, ProofState::Running);
        assert_eq!(stored.observability.current_stage, GraduationVisualStage::Review);
        crate::graduation::pause_graduation_run(app.clone(), id.clone(), Default::default())
            .expect("paused in proving");
    });
    let first = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        Turn::ready(),
        paused,
    ]);

    let rested = fx.drive(&run, first);

    assert_eq!(rested.state, GraduationRunState::Interrupted);
    assert_eq!(
        rested.interruption.as_ref().map(|i| i.reason),
        Some(GraduationInterruptionReason::AuthorPause)
    );
    assert_eq!(rested.checkpoint.resume_part.as_deref(), Some("proof"));
    assert_eq!(rested.proof.state, ProofState::Pending);
    assert!(rested.holds_queue() && rested.holds_slot());

    let continued = fx.continue_run(&rested);
    let dispatch = ScriptedDispatch::new(vec![proof_writing(&run.id, PAGE)]);
    let done = fx.drive(&continued, dispatch.clone());

    assert_eq!(dispatch.turns_taken(), 1);
    assert_eq!(dispatch.seen()[0].part, "proof");
    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(done.proof.state, ProofState::Saved);
    assert_eq!(done.checkpoint.resume_part, None);
}

// GRD-FR-XVUD: on the first read after launch, a run in `proving` with no
// loop behind it moves to `interrupted` and resumes at the proof step.
#[test]
fn a_run_left_proving_at_launch_resumes_at_the_proof_step() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let mut run = fx.enqueue(&stream, "Add the empty state to the panel.");
    run.state = GraduationRunState::Proving;
    run.dispatched = true;
    save_run(&fx.app, &mut run).unwrap();

    let queue = project_queue(&fx.app).expect("the queue");
    sweep_abandoned_runs(&fx.app, &queue);

    let swept = fx.reload(&run.id);
    assert_eq!(swept.state, GraduationRunState::Interrupted);
    assert_eq!(
        swept.interruption.as_ref().map(|i| i.reason),
        Some(GraduationInterruptionReason::ExecutionAbandoned)
    );
    assert_eq!(swept.checkpoint.resume_part.as_deref(), Some("proof"));
}

// GRD-FR-QJHM, GRD-FR-BNTC, GRD-FR-KSMB, GOB contract surface: `proving` is
// agent work that holds the queue and a slot, stands at the review stage, and
// is entered from `reviewing` or `queued` alone.
#[test]
fn proving_is_agent_work_entered_from_the_review_or_the_queue() {
    use GraduationRunState as S;
    assert_eq!(S::Proving.as_str(), "proving");
    assert!(S::Proving.is_agent_work() && S::Proving.holds_queue() && S::Proving.holds_slot());
    assert!(!S::Proving.is_terminal());
    for (from, allowed) in [
        (S::Reviewing, true),
        (S::Queued, true),
        (S::Working, false),
        (S::Interrupted, false),
        (S::Completed, false),
    ] {
        assert_eq!(
            crate::graduation::transitions::enters_agent_work_from(from, S::Proving),
            allowed,
            "{from:?}"
        );
    }
    assert!(!crate::graduation::transitions::enters_agent_work_from(S::Proving, S::Working));
    assert!(!crate::graduation::transitions::enters_agent_work_from(S::Proving, S::Reviewing));
    let mut observed = GraduationObservability::default();
    observed.apply_state(S::Proving, false);
    assert_eq!(observed.current_stage, GraduationVisualStage::Review);
    assert_eq!(observed.stage_condition, GraduationStageCondition::Active);
}

// POD-FR-SMGR, GXD-FR-KOEX: the proof turn is spent as a turn of its own kind,
// and the executor resolves it with the `work` selections.
#[test]
fn the_proof_turn_is_its_own_kind_resolved_as_work() {
    let run = GraduationRun::new_for_test("g1", "d1", "2026-12-01T09:00:00Z");
    assert_eq!(
        crate::factory::spend::turn::turn_kind(&run, "proof"),
        crate::factory::spend::model::TurnKind::Proof
    );
    assert_eq!(TurnKind::Proof.role().as_str(), "work");
    assert_eq!(TurnKind::Proof.as_str(), "proof");
}
