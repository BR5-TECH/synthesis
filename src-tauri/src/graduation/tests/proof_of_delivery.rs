//! The proof step of a run (`POD-proof-of-delivery.md`; `GRD-graduation.md`
//! GRD-FR-YTVE, GRD-FR-XVUD; `GXD-graduation-execution.md` GXD-FR-KOEX).

use super::*;
use crate::graduation::proof::ProofSwitch;

mod commands;
mod privacy;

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

/// The commit the head of `worktree` stands at.
fn head_of(worktree: &Path) -> git2::Oid {
    let repo = git2::Repository::open(worktree).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    head.id()
}

/// The message and the paths of the head commit of `worktree`.
fn head_commit(worktree: &Path) -> (String, Vec<String>) {
    let repo = git2::Repository::open(worktree).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    let parent = head.parent(0).unwrap();
    let diff = repo
        .diff_tree_to_tree(Some(&parent.tree().unwrap()), Some(&head.tree().unwrap()), None)
        .unwrap();
    let paths = diff
        .deltas()
        .filter_map(|d| d.new_file().path().map(|p| p.to_string_lossy().into_owned()))
        .collect();
    (head.message().unwrap_or_default().to_string(), paths)
}

// POD-FR-JUWC, POD-FR-KCGG, POD-FR-AGCE, POD-FR-IRCO, POD-FR-JZRN, POD-FR-NJGC,
// GRD-FR-YTVE, GXD-FR-KOEX: a `ready` review moves the run to `proving` after
// the commit. One `proof` turn runs in the working copy of the run, and the
// page is committed alone; every other change of the turn is discarded.
#[test]
fn a_ready_run_proves_its_work_and_commits_the_page_alone() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        Turn::ready(),
        proof_writing(&run.id, PAGE).writing("src/stray.ts", "2\n").writing("README.md", "x\n"),
    ]);

    let done = fx.drive(&run, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed);
    let proof = &done.proof;
    assert_eq!(proof.state, ProofState::Saved);
    let path = format!(".synthesis/proofs/{}.html", run.id);
    assert_eq!(proof.path.as_deref(), Some(path.as_str()));
    assert_eq!(proof.size, Some(PAGE.len() as u64));
    assert_eq!(proof.error, None);
    let worktree = stream.worktree();
    assert_eq!(proof.commit.as_deref(), Some(head_of(&worktree).to_string().as_str()));
    assert_eq!(done.commits.len(), 2, "the work commit, then the page commit");
    assert_eq!(done.commits.last(), proof.commit.as_ref());
    let (message, paths) = head_commit(&worktree);
    assert_eq!(message, format!("Proof of delivery: {}", done.input.draft_name));
    assert_eq!(paths, vec![path.clone()]);
    // POD-FR-JZRN: the stray file is gone, and the edited file is back.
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
    assert!(context["skill"].as_str().unwrap().contains("name: proof-of-delivery"));
    assert!(turn.instruction.contains("proof of delivery"));
    // GOB contract surface: the run ends at `done`.
    assert_eq!(done.observability.current_stage, GraduationVisualStage::Done);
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
                Turn::answering(Answer::Unlaunchable(AgentExecutionError::IntegrationUnresolved(
                    "no_settings_store".into(),
                )))
            }),
        ),
    ];
    for (code, proof_turn) in cases {
        let fx = fixture_with_proof(Some(true));
        let stream = fx.stream("editor");
        let run = fx.enqueue(&stream, "Add the empty state to the panel.");
        let dispatch = ScriptedDispatch::new(vec![
            Turn::work().writing("src/panel.ts", "1\n"),
            Turn::ready(),
            proof_turn(&run.id),
        ]);

        let done = fx.drive(&run, dispatch);

        assert_eq!(done.state, GraduationRunState::Completed, "{code}");
        assert_eq!(done.proof.state, ProofState::Missing, "{code}");
        assert_eq!(done.proof.error.as_deref(), Some(code), "{code}");
        assert_eq!(done.proof.commit, None, "{code}");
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
    let mut run = fx.enqueue(&stream, "Add the empty state to the panel.");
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
    assert_eq!(done.proof.commit, None);
    assert_eq!(done.commits.len(), 1, "the work commit alone");
}

// POD-FR-VSOX: a page whose commit fails ends the step with a missing page
// and the code `turn_failed`. Nothing more is committed, and the run moves to
// `completed`.
#[test]
fn a_page_whose_commit_fails_records_a_missing_page() {
    let fx = fixture_with_proof(Some(true));
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let worktree = stream.worktree();
    let git_dir = git2::Repository::open(&worktree).unwrap().path().to_path_buf();
    // A `git` process of the author holds the index while the turn ends, so
    // the commit of the page is refused.
    let lock = git_dir.join("index.lock");
    let held = lock.clone();
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        Turn::ready(),
        proof_writing(&run.id, PAGE).doing(move || std::fs::write(&held, b"").unwrap()),
    ]);

    let done = fx.drive(&run, dispatch);
    let _ = std::fs::remove_file(&lock);

    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(done.proof.state, ProofState::Missing);
    assert_eq!(done.proof.error.as_deref(), Some(crate::graduation::PROOF_TURN_FAILED));
    assert_eq!(done.proof.commit, None);
    assert_eq!(done.commits.len(), 1, "the work commit alone");
    let (message, _) = head_commit(&worktree);
    assert!(!message.starts_with("Proof of delivery"), "{message}");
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
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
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
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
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
    assert_eq!(TurnKind::Proof.selection_key(), "work");
    assert_eq!(TurnKind::Proof.as_str(), "proof");
}
