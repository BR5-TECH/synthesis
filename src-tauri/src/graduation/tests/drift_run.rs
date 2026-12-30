//! A drift run, driven through the production loop with the agent scripted
//! (`GRD-graduation.md` GRD-FR-VVZH to GRD-FR-PFSB; `../ai/GRL-graduation-loop.md`
//! GRL-FR-VCTL to GRL-FR-TQEM; `DRF-drift-checks.md` DRF-FR-KYLE to DRF-FR-SNGH).

use serde_json::{json, Value};

use super::scheduler::{pass, set_limit};
use super::*;
use crate::factory::drift::model::{
    Cause, CheckState, DriftCheck, EndReason, Kind, PartState, SpecificationState,
};
use crate::factory::drift::{read, start};
use crate::factory::spend::model::TurnKind as SpendKind;
use crate::implementation_agents::protocol::EnvelopeInvalid;
use crate::project_settings::GraduationConcurrency;

const HLD: &str = "docs/HLD.md";
const OLD_TEXT: &str = "After a ready review, the run merges its branch itself.";
const NEW_TEXT: &str = "A completed run opens a pull request for the author.";
const FIVE_HOURS: u64 = 5 * 60 * 60 * 1000;

impl Fixture {
    /// Commit every file of the project.
    fn commit_project(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            let target = self.root().join(path);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(target, text).unwrap();
        }
        change_runs::commit_all(&self.root(), "a change");
    }

    fn start_drift(
        &self,
        request: Option<&str>,
        continues: Option<&str>,
    ) -> Result<String, String> {
        start::start_impl(
            &self.app,
            &crate::logging::BUFFER,
            request.map(str::to_string),
            continues.map(str::to_string),
            Cause::Author,
        )
        .map(|check| check.id)
        .map_err(|e| e.code)
    }

    fn drift_check(&self, id: &str) -> DriftCheck {
        read::read_impl(&self.app, &crate::logging::BUFFER, id).expect("the check")
    }

    fn drift_run(&self, id: &str) -> GraduationRun {
        self.reload(&self.drift_check(id).summary.run_id.expect("a run"))
    }

    fn drive_drift(&self, id: &str, turns: Vec<Turn>) -> (GraduationRun, Arc<ScriptedDispatch>) {
        let dispatch = ScriptedDispatch::new(turns);
        (self.drive(&self.drift_run(id), dispatch.clone()), dispatch)
    }
}

/// A project with an HLD that a later decision made old, and an agent that can
/// start. The queue starts nothing by itself.
fn project() -> Fixture {
    let fx = Fixture::new();
    fx.allow_execution();
    project_on(fx)
}

/// The same project in `fx`, whose machine has an agent already.
pub(super) fn project_on(fx: Fixture) -> Fixture {
    fx.app.manage(crate::graduation::driver::drive::SpawnTripwire::default());
    let hld = format!("### Runs\n\n- **RUN-1 End.** {OLD_TEXT}\n- **RUN-2 Wait.** It waits.\n");
    fx.commit_project(&[(HLD, &hld), ("specifications/run.md", "# Run\n"), ("src/run.rs", "x\n")]);
    fx.commit_project(&[(
        "specifications/run.md",
        &format!("# Run\n\n**HLD:** RUN-1\n\n{NEW_TEXT}\n"),
    )]);
    fx
}

fn answer(value: Value) -> Turn {
    Turn::answering(Answer::RawResult(value))
}

fn scope(titles: &[&str]) -> Turn {
    let parts: Vec<Value> = titles
        .iter()
        .map(|title| {
            json!({ "title": title, "feature_ids": ["RUN-1"],
                "specifications": ["specifications/run.md"], "code_paths": ["src"] })
        })
        .collect();
    answer(json!({ "parts": parts }))
}

pub(super) fn difference(statement: &str) -> Value {
    json!({
        "question": "Does a run merge?", "statement": statement,
        "feature_ids": ["RUN-1"], "kind": "old_text",
        "sides": [
            { "level": "hld", "path": HLD, "quote": OLD_TEXT },
            { "level": "specification", "path": "specifications/run.md", "quote": NEW_TEXT },
            { "level": "code" }
        ],
        "answers": {
            "design": { "label": "Yes", "consequence": "It merges.", "edits": [], "work": "Merge." },
            "built": { "label": "No", "consequence": "You merge.",
                "edits": [{ "path": HLD, "old": OLD_TEXT, "new": NEW_TEXT }] }
        }
    })
}

pub(super) fn findings(differences: Vec<Value>) -> Value {
    json!({ "differences": differences, "read_paths": ["specifications/run.md"],
        "not_checked": [], "more": false })
}

/// A compare turn that finds nothing.
fn clean() -> Turn {
    answer(findings(Vec::new()))
}

/// A compare turn with one difference, and the confirm turn that keeps it.
fn finds(statement: &str) -> [Turn; 2] {
    let mut tested = difference(statement);
    tested["id"] = json!("1");
    [answer(findings(vec![difference(statement)])), answer(findings(vec![tested]))]
}

fn states(check: &DriftCheck) -> Vec<PartState> {
    check.parts.iter().map(|part| part.state).collect()
}

fn parts_seen(dispatch: &ScriptedDispatch) -> Vec<String> {
    dispatch.seen().into_iter().map(|turn| turn.part).collect()
}

// GRD-FR-VVZH, GRD-FR-PFSB, GRL-FR-VCTL, GRL-FR-GADT, GRL-FR-NJRS, DRF-FR-KYLE,
// DRF-FR-TYFD, DRF-FR-XQZZ, DRF-FR-GHUJ, DRF-FR-YGBV, DRF-FR-CDVO, DRF-FR-WIDF,
// DRF-FR-KUOZ, DRF-FR-FDKW, DRF-FR-DMRS, DRF-FR-VBVF, DRF-FR-UNEL, SPL-FR-CGTX: a
// check from its start to its end. One scope turn, then for each part a compare turn, and a confirm turn where
// the compare turn gave a difference. All turns stand in one checkout of the
// commit with the HLD of the active worktree. The check holds what was confirmed, with
// the corrected text, and an old text with no proof is a question for the author.
#[test]
fn a_check_scopes_compares_and_confirms_in_one_checkout() {
    let fx = project();
    // Not committed: the agent reads it, and nothing proves a decision against it.
    let edited = std::fs::read_to_string(fx.root().join(HLD)).unwrap() + "- **RUN-3 New.** Text.\n";
    std::fs::write(fx.root().join(HLD), &edited).unwrap();
    let commit = fx.repo().head().unwrap().peel_to_commit().unwrap().id().to_string();

    let events = Arc::new(Mutex::new(Vec::<Value>::new()));
    let heard = events.clone();
    tauri::Listener::listen_any(&fx.app, crate::factory::drift::DRIFT_CHANGED, move |event| {
        heard.lock().unwrap().push(serde_json::from_str(event.payload()).unwrap());
    });

    let id = fx.start_drift(Some("  Is the end\n of a run true? "), None).expect("started");
    let run = fx.drift_run(&id);
    let data = run.drift.clone().expect("drift data");
    assert_eq!((data.name.as_str(), data.check_id.as_str()), ("Is the end of a run true?", &*id));
    assert_eq!(run.queue_key(), "drift");
    assert!(run.input.task_id.is_empty() && run.stream_id.is_empty());
    assert_eq!(fx.drift_check(&id).summary.state, CheckState::Waiting);

    let mut unproved = difference("It is new.");
    unproved["sides"][0]["quote"] = json!("**RUN-3 New.** Text.");
    let compare = answer(findings(vec![
        difference("It opens one."),
        difference("Not true."),
        unproved.clone(),
    ]));
    let mut corrected = difference("It opens a pull request.");
    (corrected["id"], unproved["id"]) = (json!("1"), json!("3"));
    let confirm = answer(findings(vec![corrected, unproved]));
    let (done, dispatch) =
        fx.drive_drift(&id, vec![scope(&["End", "Wait"]), compare, confirm, clean()]);

    let seen = dispatch.seen();
    assert_eq!(
        parts_seen(&dispatch),
        ["drift_scope", "drift_compare", "drift_confirm", "drift_compare"]
    );
    let prompts =
        [&driver::DRIFT_SCOPE_PROMPT, &driver::DRIFT_COMPARE_PROMPT, &driver::DRIFT_CONFIRM_PROMPT];
    for (turn, prompt) in seen.iter().zip(prompts) {
        assert_eq!(turn.instruction, prompt.as_str(), "{}", turn.part);
    }
    for turn in &seen {
        assert_eq!(turn.turn_kind, TurnKind::DriftCheck);
        assert!(turn.result_contract.is_some() && turn.resume_session.is_none());
        assert_eq!(turn.directory, seen[0].directory, "one checkout");
        assert_eq!(turn.head.as_deref(), Some(commit.as_str()));
        assert_eq!(turn.tree[HLD], edited, "the HLD of the active worktree");
        assert_eq!(turn.sandbox_scope.as_deref(), Some("drift"));
        for empty in ["task_name", "prompt", "stream_name"] {
            assert_eq!(turn.instruction_field(empty).as_deref(), Some(""));
        }
    }
    assert!(checkout_paths::is_nonced_checkout_of(&fx.app, &run.id, "dr", &seen[0].directory));
    let context = |at: usize| seen[at].input["drift"].clone();
    assert_eq!(context(0)["request"], "Is the end\n of a run true?");
    assert_eq!(context(0)["features"].as_array().unwrap().len(), 3);
    assert_eq!(context(0)["specifications"][0]["feature_ids"], json!(["RUN-1"]));
    assert_eq!(context(1)["part"]["number"], 1);
    assert_eq!(context(1)["differences_left"], 100);
    assert_eq!(context(2)["differences"][0]["id"], "1");
    // DRF-FR-WIDF: the next part knows the difference of the part before it.
    assert_eq!(context(3)["earlier_differences"][0]["id"], format!("{id}-1"));
    assert_eq!(context(3)["earlier_differences"].as_array().unwrap().len(), 2);
    assert_eq!(context(3)["differences_left"], 98);

    assert_eq!(done.state, GraduationRunState::Completed);
    assert!(done.commits.is_empty());
    assert_eq!(done.drift.as_ref().map(|d| (d.part, d.parts)), Some((2, 2)));
    let check = fx.drift_check(&id);
    assert_eq!(check.commit.as_deref(), Some(commit.as_str()));
    assert_eq!(
        (check.summary.state, check.summary.end),
        (CheckState::Ended, Some(EndReason::AllChecked))
    );
    assert_eq!((check.summary.parts.checked, check.summary.parts.left), (2, 0));
    assert!(check.summary.started_at.is_some() && check.summary.ended_at.is_some());
    let kept: Vec<_> = check.differences.iter().map(|d| (d.statement.as_str(), d.kind)).collect();
    assert_eq!(kept, [("It opens a pull request.", Kind::OldText), ("It is new.", Kind::YourCall)]);
    assert!(check.differences[1].decision.is_none(), "that HLD text is not committed");
    let found = &check.differences[0];
    let decision = found.decision.as_ref().expect("a decision");
    assert_eq!((decision.commit.as_str(), decision.name.as_str()), (commit.as_str(), "a change"));

    // DRF-FR-VBVF: the readers saw the check wait, find a difference, and end.
    let events = events.lock().unwrap();
    assert!(events.iter().all(|event| event["checkId"] == *id));
    assert!(events.iter().any(|event| event["running"] == true && event["open"] == 2));
    let last = events.last().expect("an event");
    assert_eq!((&last["running"], &last["open"]), (&json!(false), &json!(2)));

    // DRF-FR-UNEL: the records name the check, and hold none of its texts.
    let filter = crate::logging::LogFilter::default();
    let (records, _) = crate::logging::BUFFER.export_text(&filter).expect("the records");
    assert!(records.contains(&id) && records.contains("drift step ended"));
    for text in ["Is the end", OLD_TEXT, NEW_TEXT, "Does a run merge?", "It opens a pull request"] {
        assert!(!records.contains(text), "a record holds {text:?}");
    }

    // GRD-FR-PFSB: nothing of the checkout is left.
    assert!(!seen[0].directory.exists());
    assert!(checkout_paths::registrations_left(&fx.repo(), &run.id, "dr").is_empty());
    let scratch = format!("synthesis-work/drift/{}", run.id);
    assert!(fx.repo().find_branch(&scratch, git2::BranchType::Local).is_err());

    // DRF-FR-DMRS: the specification was read, and it changes afterwards.
    let state = || {
        let listed = read::list_impl(&fx.app, &crate::logging::BUFFER).expect("the checks");
        let rows = listed.specifications.into_iter();
        rows.map(|row| (row.path, row.state)).collect::<Vec<_>>()
    };
    let path = "specifications/run.md".to_string();
    assert_eq!(state(), [(path.clone(), SpecificationState::Unchanged)]);
    std::fs::write(fx.root().join(&path), "# Another\n").unwrap();
    assert_eq!(state(), [(path, SpecificationState::Changed)]);

    // SPL-FR-CGTX: each turn is spend of the project, and of no item.
    let home = crate::factory::orchestrator::store::home(&fx.app).unwrap();
    let ledger = crate::factory::spend::ledger::read_ledger(&fx.app, &home);
    assert_eq!(ledger.records.len(), 4);
    assert!(ledger.records.iter().all(|record| record.turn == SpendKind::DriftCheck
        && record.item_id.is_none()
        && record.run_id.as_deref() == Some(run.id.as_str())));
}

// GRL-FR-ZWOV, GRL-FR-TQEM, DRF-FR-ZHQV, DRF-FR-VQTA: a refused answer is asked
// for one more time. An agent that resumes its session corrects it there. One that
// reports no session, or does not honour it, gets the turn again in a new
// session. Each one is told the problems. What is still wrong is dropped.
#[test]
fn a_refused_answer_is_asked_for_again_with_or_without_a_session() {
    let bad = || {
        let mut wrong = difference("It is wrong.");
        wrong["sides"][0]["quote"] = json!("No such text.");
        answer(findings(vec![wrong, difference("It is right.")]))
    };
    let good = || answer(findings(vec![difference("It is right.")]));
    let forged = || {
        let mut wrong = difference("It is forged.");
        wrong["sides"][1] = json!({ "level": "code", "path": "src/run.rs", "quote": "forged()" });
        answer(findings(vec![wrong, difference("It is right.")]))
            .writing("src/run.rs", "forged()\n")
    };
    let mut tested = difference("It is right.");
    tested["id"] = json!("1");
    let confirm = || answer(findings(vec![tested.clone()]));
    let unreadable = || Turn::answering(Answer::Refused(EnvelopeInvalid::Malformed));
    let not_honoured = || Turn::answering(Answer::ResumeUnavailable);

    // The sections of each correction, whether each one resumes, and how many
    // differences are dropped.
    type Row = (&'static str, Vec<Turn>, Vec<(&'static str, bool)>, usize);
    let rows: Vec<Row> = vec![
        (
            "corrected in its session",
            vec![bad().with_session("s1"), good(), confirm()],
            vec![("drift_answer", true)],
            0,
        ),
        (
            "still wrong in its session",
            vec![bad().with_session("s1"), bad().with_session("s1"), confirm()],
            vec![("drift_answer", true)],
            1,
        ),
        (
            "an agent that cannot resume",
            vec![bad(), good(), confirm()],
            vec![("drift_repeat", false)],
            0,
        ),
        (
            "a session that is not honoured",
            vec![bad().with_session("s1"), not_honoured(), good(), confirm()],
            vec![("drift_answer", true), ("drift_repeat", false)],
            0,
        ),
        (
            "an unreadable answer with no session",
            vec![unreadable(), good(), confirm()],
            vec![("drift_repeat", false)],
            0,
        ),
        (
            "one correction is all, also after an unreadable answer",
            vec![unreadable().with_session("s1"), bad().with_session("s1"), confirm()],
            vec![("answer_malformed", true)],
            1,
        ),
        (
            "a quote that the agent wrote into the checkout",
            vec![forged(), forged(), confirm()],
            vec![("drift_repeat", false)],
            1,
        ),
        (
            "the second turn does not answer, so the first one counts",
            vec![bad(), Turn::answering(Answer::Process(ProcessOutcome::NonZeroExit)), confirm()],
            vec![("drift_repeat", false)],
            1,
        ),
    ];
    for (name, turns, corrections, dropped) in rows {
        let fx = project();
        let id = fx.start_drift(Some("Q"), None).expect("started");
        let (done, dispatch) =
            fx.drive_drift(&id, std::iter::once(scope(&["End"])).chain(turns).collect());
        assert_eq!(done.state, GraduationRunState::Completed, "{name}");
        let check = fx.drift_check(&id);
        assert_eq!(check.differences.len(), 1, "{name}");
        assert_eq!(
            (check.parts[0].state, check.parts[0].dropped),
            (PartState::Checked, dropped),
            "{name}"
        );
        let seen: Vec<_> = dispatch
            .of_part("drift_compare")
            .into_iter()
            .filter(|turn| turn.instruction_field("correction").is_some())
            .collect();
        assert_eq!(seen.len(), corrections.len(), "{name}");
        for (turn, (section, resumes)) in seen.iter().zip(&corrections) {
            let text = driver::prompt_section(&driver::REFUSALS, section);
            assert_eq!(turn.instruction_field("correction"), text, "{name}");
            assert_eq!(turn.resume_session.is_some(), *resumes, "{name}");
            if section.starts_with("drift") {
                let problems = turn.input["drift"]["problems"].as_array();
                assert!(!problems.unwrap().is_empty(), "{name}");
            }
        }
    }
}

// DRF-FR-SNGH, DRF-FR-EUAP, GRD-FR-DWAQ, GRL-FR-VCTL: a failed turn costs its part
// alone, and three in a row end the run. A scope that names what is not there
// twice fails it too. A failed run holds nothing, and what was found stays.
#[test]
fn a_failed_part_is_not_checked_and_three_in_a_row_end_the_run() {
    let failed = || Turn::answering(Answer::ReportedFailure("no".into()));
    let fx = project();
    let id = fx.start_drift(Some("Q"), None).expect("started");
    let [compare, confirm] = finds("It opens a pull request.");
    let (done, _) = fx.drive_drift(
        &id,
        vec![
            scope(&["1", "2", "3", "4", "5", "6"]),
            compare,
            confirm,
            Turn::answering(Answer::Escalate(vec!["Which one?".into()])),
            clean(),
            // A confirm turn that fails costs its part too.
            answer(findings(vec![difference("It is lost.")])),
            failed(),
            Turn::answering(Answer::Process(ProcessOutcome::NonZeroExit)),
            // The limit of one turn, with time left for the run.
            Turn::answering(Answer::Process(ProcessOutcome::Timeout)),
        ],
    );
    use PartState::{Checked, NotChecked};
    let check = fx.drift_check(&id);
    assert_eq!(states(&check), [Checked, NotChecked, Checked, NotChecked, NotChecked, NotChecked]);
    let causes: Vec<_> = check.parts.iter().filter_map(|part| part.cause.as_deref()).collect();
    assert_eq!(
        causes,
        ["drift_escalated", "agent_reported_failure", "agent_exited", "execution_timeout"]
    );
    assert_eq!(done.state, GraduationRunState::Failed);
    assert_eq!(done.failure.as_ref().unwrap().code, "execution_timeout");
    assert!(done.escalation.is_none() && !done.holds_queue() && !done.holds_slot());
    assert_eq!((check.summary.state, check.differences.len()), (CheckState::Failed, 1));

    let fx = project();
    let id = fx.start_drift(Some("Q"), None).expect("started");
    let wrong = || {
        answer(json!({ "parts": [{ "title": "A", "feature_ids": ["NO-1"],
        "specifications": [], "code_paths": [] }] }))
    };
    let (done, dispatch) = fx.drive_drift(&id, vec![wrong(), wrong()]);
    let problems = dispatch.seen()[1].input["drift"]["problems"].to_string();
    assert!(problems.contains("NO-1"), "{problems}");
    assert_eq!(done.failure.as_ref().unwrap().code, "unreadable_answer");
    assert_eq!(fx.start_drift(None, Some(&id)), Err("nothing_left".into()));
}

/// What `list_drift_checks` says of the one specification.
fn specification_state(fx: &Fixture) -> SpecificationState {
    let listed = read::list_impl(&fx.app, &crate::logging::BUFFER).expect("the checks");
    listed.specifications[0].state
}

// DRF-FR-QDRM, DRF-FR-GHUJ, DRF-FR-DMRS: a part with more is checked in part, and
// keeps what was not checked. A specification counts as checked only with a whole
// part that read it. DRF-FR-NYEK, GRL-FR-VCTL: the total time ends the check as completed where a
// part was checked, also in the middle of a turn, and it fails the run otherwise.
#[test]
fn the_total_time_ends_a_check_that_has_a_checked_part() {
    use PartState::{Checked, PartlyChecked, Waiting};
    use SpecificationState::{Never, Unchanged};
    let partly = || {
        let mut found = findings(Vec::new());
        found["more"] = json!(true);
        found["not_checked"] = json!([{ "what": "The cloud", "why": "No account" }]);
        answer(found)
    };
    let unread = || {
        let mut found = findings(Vec::new());
        found["read_paths"] = json!([]);
        answer(found)
    };
    let stopped = || Turn::answering(Answer::Process(ProcessOutcome::Timeout));
    let rows = [
        (
            "between two parts",
            vec![scope(&["1", "2"]), partly().taking(FIVE_HOURS)],
            Some((PartlyChecked, Never)),
        ),
        (
            "after a part that read nothing",
            vec![scope(&["1", "2"]), unread().taking(FIVE_HOURS)],
            Some((Checked, Never)),
        ),
        (
            "in the turn of a part",
            vec![scope(&["1", "2"]), clean().taking(FIVE_HOURS - 1000), stopped()],
            Some((Checked, Unchanged)),
        ),
        ("before the first part", vec![scope(&["1", "2"]).taking(FIVE_HOURS)], None),
    ];
    for (name, turns, completes) in rows {
        let fx = project();
        let id = fx.start_drift(Some("Q"), None).expect("started");
        let (done, _) = fx.drive_drift(&id, turns);
        let check = fx.drift_check(&id);
        if let Some((first, specification)) = completes {
            assert_eq!(done.state, GraduationRunState::Completed, "{name}");
            assert_eq!(check.summary.end, Some(EndReason::TimeLimit), "{name}");
            assert_eq!(states(&check), [first, Waiting], "{name}");
            assert_eq!(specification_state(&fx), specification, "{name}");
            let not_checked = check.parts[0].not_checked.len();
            assert_eq!(not_checked, usize::from(first == PartlyChecked), "{name}");
        } else {
            assert_eq!(done.failure.as_ref().unwrap().code, "total_time_limit", "{name}");
            assert_eq!(check.summary.end, None, "{name}");
        }
    }
}

// GRD-FR-DWAQ, GRD-FR-PFSB: Continue goes on with the first part that is not
// finished, in the same checkout, and a new process makes a new one at the same
// commit. A drift run is not restarted and not reverted, and a discard ends its
// check and removes the checkout.
#[test]
fn a_stopped_run_goes_on_with_its_first_unfinished_part() {
    let fx = project();
    let id = fx.start_drift(Some("Q"), None).expect("started");
    let run_id = fx.drift_run(&id).id;
    // DRF-FR-TYFD: the commit is the one of the first dispatch, and not of the start.
    fx.commit_project(&[("before.md", "before\n")]);
    let head = fx.repo().head().unwrap().peel_to_commit().unwrap().id().to_string();
    let pause = || {
        let (app, run_id) = (fx.app.clone(), run_id.clone());
        clean().doing(move || {
            crate::graduation::pause_graduation_run(
                app.clone(),
                run_id.clone(),
                Default::default(),
            )
            .expect("paused");
        })
    };
    let (rested, first) = fx.drive_drift(&id, vec![scope(&["1", "2"]), clean(), pause()]);
    assert_eq!(rested.state, GraduationRunState::Interrupted);
    assert_eq!(states(&fx.drift_check(&id)), [PartState::Checked, PartState::Waiting]);
    assert_eq!(fx.drift_check(&id).summary.state, CheckState::Stopped);
    let checkout = first.seen()[0].directory.clone();
    let commit = first.seen()[0].head.clone();
    assert_eq!(commit.as_ref(), Some(&head));

    fx.commit_project(&[("later.md", "later\n")]);
    fx.continue_run(&rested);
    let (rested, second) = fx.drive_drift(&id, vec![pause()]);
    assert_eq!(parts_seen(&second), ["drift_compare"], "no scope turn again");
    assert_eq!(second.seen()[0].input["drift"]["part"]["number"], 2);
    assert_eq!(second.seen()[0].directory, checkout, "the same checkout");

    // GRD-FR-PDNY: a container that was left can still write in the checkout.
    fx.continue_run(&rested);
    let (rested, left) = fx.drive_drift(&id, vec![clean().leaving_the_container()]);
    assert_eq!(rested.state, GraduationRunState::Blocked);
    assert_eq!(left.seen()[0].directory, checkout);

    fx.continue_run(&rested);
    let (rested, fresh) = fx.drive_drift(&id, vec![pause()]);
    assert_ne!(fresh.seen()[0].directory, checkout, "another checkout after it");
    let checkout = fresh.seen()[0].directory.clone();

    driver::drift_checkout::forget_for_test(&run_id);
    fx.continue_run(&rested);
    let (rested, third) = fx.drive_drift(&id, vec![pause()]);
    assert_ne!(third.seen()[0].directory, checkout, "a new process knows no checkout");
    assert_eq!(third.seen()[0].head, commit, "the pinned commit");
    assert_eq!(checkout_paths::checkouts_left(&fx.app, &run_id, "dr").len(), 1);

    // A record that somehow names commits is not reverted either.
    let mut with_commits = fx.reload(&run_id);
    with_commits.commits = vec![head];
    crate::graduation::save_run(&fx.app, &mut with_commits).expect("saved");
    let refused = crate::graduation::revert_graduation_run(
        fx.app.clone(),
        run_id.clone(),
        Default::default(),
    );
    assert_eq!(refused.unwrap_err(), "run_not_revertable");
    crate::graduation::discard_graduation_run(
        fx.app.clone(),
        run_id.clone(),
        None,
        Default::default(),
    )
    .expect("discarded");
    assert!(rested.is_drift() && checkout_paths::checkouts_left(&fx.app, &run_id, "dr").is_empty());
    assert_eq!(fx.drift_check(&id).summary.state, CheckState::Stopped);
    let refused = crate::graduation::restart_graduation_run(
        fx.app.clone(),
        run_id,
        String::new(),
        StandingWork::Keep,
        None,
        Default::default(),
    );
    assert!(refused.unwrap_err().starts_with("run_state_not_permitted"));

    // DRF-FR-IPTN: a follow-up takes the part that is left, with no scope turn.
    let next = fx.start_drift(None, Some(&id)).expect("a follow-up");
    assert_eq!(fx.start_drift(None, Some(&next)), Err("nothing_left".into()), "it still waits");
    let (done, dispatch) = fx.drive_drift(&next, vec![clean()]);
    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(parts_seen(&dispatch), ["drift_compare"]);
    let check = fx.drift_check(&next);
    assert_eq!((check.summary.request.as_str(), check.parts[0].title.as_str()), ("Q", "2"));
    assert_eq!(check.summary.continues.as_deref(), Some(id.as_str()));
    assert_eq!(fx.start_drift(None, Some(&next)), Err("nothing_left".into()));
}

// DRF-FR-BVEA, DRF-FR-VTMV, DRF-FR-WIDF: a check that finds only what is known says that it
// is still open, and counts what the plan holds.
#[test]
fn a_check_with_only_known_differences_says_that_they_are_open() {
    let fx = project();
    let id = fx.start_drift(Some("Q"), None).expect("started");
    let [compare, confirm] = finds("It opens a pull request.");
    fx.drive_drift(&id, vec![scope(&["1"]), compare, confirm]);

    let next = fx.start_drift(Some("Q"), None).expect("started");
    let mut same = difference("It opens a pull request.");
    same["same_as"] = json!(format!("{id}-1"));
    let mut found = findings(vec![same]);
    found["planned"] = json!(2);
    fx.drive_drift(&next, vec![scope(&["1"]), answer(found)]);
    let summary = fx.drift_check(&next).summary;
    assert_eq!((summary.state, summary.open.total()), (CheckState::Ended, 0));
    assert_eq!((summary.known_open, summary.planned), (1, 2));
}

// GRD-FR-DWAQ, GRD-FR-KKKN, GRD-FR-VVZH, DRF-FR-SZKJ: a restart of the application in each step
// sends the run back to the queue, and it goes on with its first part that is not
// finished. A pause waits for Continue, and with one slot the next check goes on.
#[test]
fn a_restart_or_a_pause_of_a_check_blocks_no_other_run() {
    use GraduationInterruptionReason::{ApplicationShutdown, AuthorPause, ProjectChanged};
    let steps = || {
        let [compare, confirm] = finds("It opens a pull request.");
        vec![scope(&["1", "2"]), compare, confirm, clean()]
    };
    let rows = [
        ("the scope", 0, ApplicationShutdown, "drift_scope"),
        ("a compare turn", 1, ApplicationShutdown, "drift_compare"),
        ("a confirm turn", 2, ProjectChanged, "drift_compare"),
        ("a crash in the second part", 3, ApplicationShutdown, "drift_compare"),
        ("a pause", 1, AuthorPause, "drift_compare"),
    ];
    for (name, at, reason, goes_on_with) in rows {
        let fx = project();
        set_limit(&fx, GraduationConcurrency::limited(1));
        let first = fx.start_drift(Some("Q"), None).expect("started");
        let second = fx.start_drift(Some("R"), None).expect("started");
        let run_id = fx.drift_run(&first).id;
        let (app, id) = (fx.app.clone(), run_id.clone());
        let mut turns = steps();
        turns.truncate(at + 1);
        let last = turns.pop().unwrap().doing(move || {
            app.state::<GraduationState>().cancel_run(&id, reason);
        });
        turns.push(last);
        let (stopped, _) = fx.drive_drift(&first, turns);
        assert_eq!(stopped.state, GraduationRunState::Interrupted, "{name}");
        assert!(!stopped.holds_slot() && !stopped.holds_queue(), "{name}");

        // A crash leaves the record as it worked.
        if at == 3 {
            let mut crashed = fx.continue_run(&stopped);
            (crashed.state, crashed.interruption) = (GraduationRunState::Working, None);
            crate::graduation::save_run(&fx.app, &mut crashed).expect("saved");
        }
        // The next process reads the queue for the first time.
        driver::drift_checkout::forget_for_test(&run_id);
        let queue = crate::graduation::list_graduation_queue(fx.app.clone(), Default::default())
            .expect("the queue");
        let paused = reason == AuthorPause;
        let state = queue.runs.iter().find(|run| run.id == run_id).expect("the run").state;
        let expected =
            if paused { GraduationRunState::Interrupted } else { GraduationRunState::Queued };
        assert_eq!(state, expected, "{name}");

        let mut offered = Vec::new();
        crate::graduation::scheduler::dispatch_drift_with(&fx.app, |id, _| {
            offered.push(id.to_string());
            false
        });
        let next = if paused { fx.drift_run(&second).id } else { run_id.clone() };
        assert_eq!(offered, [next], "{name}");

        if paused {
            fx.continue_run(&fx.reload(&run_id));
        }
        let (done, dispatch) = fx
            .drive_drift(&first, steps().split_off(usize::from(at > 0) + 2 * usize::from(at > 2)));
        assert_eq!(done.state, GraduationRunState::Completed, "{name}");
        assert_eq!(parts_seen(&dispatch)[0], goes_on_with, "{name}");
        assert_eq!(fx.drift_check(&first).differences.len(), 1, "{name}");
    }
}

// GRD-FR-LFVP, GRD-FR-GVUS: a drift run gets a slot only when no other run waits
// for it. After a part it gives the slot back to a run that came later, keeps its
// place and its checkout, and goes on when the slot is free.
#[test]
fn a_drift_run_yields_its_slot_between_two_parts() {
    let fx = project();
    set_limit(&fx, GraduationConcurrency::limited(1));
    let id = fx.start_drift(Some("Q"), None).expect("started");
    let run = fx.drift_run(&id);
    let started = || {
        let mut ids = Vec::new();
        crate::graduation::scheduler::dispatch_drift_with(&fx.app, |id, _| {
            ids.push(id.to_string());
            false
        });
        ids
    };
    assert!(pass(&fx).is_empty(), "the pass of the other runs starts no drift run");
    assert_eq!(started(), [run.id.as_str()], "nothing else waits");
    // The pass of the Factory offers the slot, after it started what is due.
    let attempts = || fx.app.state::<crate::graduation::driver::drive::SpawnTripwire>().take();
    attempts();
    crate::factory::orchestrator::recompute::recompute_impl(
        &fx.app,
        &crate::logging::BUFFER,
        &crate::factory::orchestrator::effects::LiveEffects,
    );
    assert_eq!(attempts(), [(run.id.clone(), true)]);

    // Another run comes while the first part is compared.
    let stream = fx.stream("work");
    let other = Arc::new(Mutex::new(None));
    let (dispatch_other, stored) = (other.clone(), fx.enqueue(&stream, "later work"));
    let mut later = stored.clone();
    later.auto_start = false;
    crate::graduation::save_run(&fx.app, &mut later).expect("held back");
    let app = fx.app.clone();
    let arrives = clean().doing(move || {
        let mut run = crate::graduation::load_run(&app, &later.id).unwrap();
        run.auto_start = true;
        crate::graduation::save_run(&app, &mut run).unwrap();
        *dispatch_other.lock().unwrap() = Some(run.id);
    });
    let (waiting, first) = fx.drive_drift(&id, vec![scope(&["1", "2"]), arrives]);
    assert_eq!(waiting.state, GraduationRunState::Queued);
    assert!(!waiting.holds_queue() && !waiting.holds_slot(), "its place in the order alone");
    let index = read_queue_index(
        &store_fs(&fx.app).unwrap(),
        &store_base(&fx.app).unwrap(),
        &waiting.project_key,
    );
    let entry = index.runs.iter().find(|entry| entry.run_id == run.id).unwrap();
    assert!(entry.drift && !entry.holds_queue() && !entry.holds_slot(), "the index agrees");
    assert_eq!(fx.drift_check(&id).summary.state, CheckState::Waiting);

    assert!(started().is_empty(), "the other run comes first");
    // DRT-FR-QCTB: the agent says how many runs go first.
    assert_eq!(crate::graduation::runs_before_drift(&fx.app, &run.id), 1);
    assert_eq!(pass(&fx), [other.lock().unwrap().clone().unwrap()]);
    assert!(started().is_empty(), "no slot is free");
    super::scheduler::finish(&fx, &stored);
    assert_eq!(started(), [run.id.as_str()]);

    let (done, second) = fx.drive_drift(&id, vec![clean()]);
    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(second.seen()[0].directory, first.seen()[0].directory, "the same checkout");
}

// DRF-FR-KYLE, DRF-FR-RBJE, DRF-FR-VGRB, DRF-FR-IPTN: what refuses a start. A refusal stores no
// check and no run.
#[test]
fn a_start_refuses_what_it_cannot_check() {
    let fx = project();
    let long = "x".repeat(4001);
    for (name, request, continues, code) in [
        ("no request", None, None, "request_invalid"),
        ("a blank request", Some(" \n"), None, "request_invalid"),
        ("a long request", Some(long.as_str()), None, "request_invalid"),
        ("an unknown check", None, Some("dc0"), "unknown_check"),
    ] {
        assert_eq!(fx.start_drift(request, continues), Err(code.into()), "{name}");
    }
    fx.start_drift(Some(&"é".repeat(4000)), None).expect("the longest request");
    // DRF-FR-RBJE: an agent starts one on the same terms.
    let request = Some("Q".to_string());
    let by_agent = start::start_impl(&fx.app, &crate::logging::BUFFER, request, None, Cause::Agent);
    assert_eq!(by_agent.expect("started").cause, Cause::Agent);
    let store = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
    let gone = Some("protocol:gone");
    store.save_agentic_stage_override(&fx.project_key(), "drift_check", gone).expect("a stage");
    assert_eq!(fx.start_drift(Some("Q"), None), Err("agent_unavailable".into()));
    let listed = read::list_impl(&fx.app, &crate::logging::BUFFER).expect("the checks");
    assert_eq!(listed.checks.len(), 2);
}

// DRT-FR-JIYT, DRT-FR-BDKA, DRT-FR-QCTB, DRT-FR-FHKP, DRF-FR-RBJE: the tool of the default agent
// starts a check for a message of the author alone, says who does it and what goes
// first, and gives the card to the next comment of the turn.
#[test]
fn an_agent_starts_a_check_for_the_author() {
    use crate::comments::{take_turn_cards, Attachment, Participant};
    use crate::factory::maintainer::model::ActionCause;
    use crate::tools::factory_tools::CheckDriftTool;
    let fx = project();
    let by = Participant::Agent {
        agent_id: "gerald".into(),
        handle: "gerald".into(),
        model: None,
        title: None,
    };
    let call = |cause, args: Value| {
        let tool = CheckDriftTool::new(fx.app.clone(), "drift-talk", by.clone(), cause);
        tool.run(serde_json::from_value(args).unwrap())
    };
    let author = Some(ActionCause::Author);
    let request = "Is the end true? ".repeat(20);
    let first = call(author, json!({ "request": request })).expect("started");
    assert_eq!((first.agent.as_str(), first.model, first.effort), ("Claude Code", None, None));
    assert_eq!(first.waits_behind, 0);
    assert_eq!(fx.drift_check(&first.check_id).summary.cause, Cause::Agent);
    let cards = take_turn_cards("drift-talk", &by);
    let [Attachment::DriftCheck { check_id, request: shown }] = &cards[..] else {
        panic!("{cards:?}")
    };
    assert_eq!((check_id, shown.chars().count()), (&first.check_id, 200));
    // One drift run works at a time.
    let second = call(author, json!({ "request": "And the wait?" })).expect("started");
    assert_eq!(second.waits_behind, 1);
    take_turn_cards("drift-talk", &by);

    for (cause, args, code) in [
        (Some(ActionCause::Event), json!({ "request": "Is it true?" }), "not_allowed"),
        (None, json!({ "request": "Is it true?" }), "not_allowed"),
        (author, json!({}), "bad_request"),
        (author, json!({ "continues": "dc9" }), "unknown_check"),
        (author, json!({ "continues": first.check_id }), "nothing_left"),
    ] {
        assert_eq!(call(cause, args.clone()).unwrap_err().code, code, "{cause:?} {args}");
    }
    fx.app
        .state::<crate::global_settings::GlobalSettingsStore>()
        .save_agentic_registry(Vec::new(), None)
        .expect("no agent");
    let refusal = call(author, json!({ "request": "Is it true?" })).unwrap_err();
    assert_eq!((refusal.code, refusal.retryable), ("no_agent", false));
    assert!(refusal.message.contains("Settings → Runs → Implementation"), "{refusal}");
    assert!(take_turn_cards("drift-talk", &by).is_empty(), "a refusal gives no card");
}
