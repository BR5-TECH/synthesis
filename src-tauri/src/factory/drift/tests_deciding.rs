//! What the author does with the differences, on an open project: the answers, the
//! undo, the plan of the work, and the turn at the end of a check.

use std::sync::Mutex;

use tauri::Manager as _;

use super::deciding::{
    decide_impl, question_impl, undo_impl, DriftAnswer, DriftResult, GivenAnswer,
};
use super::ending::{end_body, tells_the_agent};
use super::model::{
    Answer, AnswerKey, Answers, Area, Behavior, Cause, Difference, DifferenceState as S, EndReason,
    HldEdit, Kind, Level, Part, PartState, Recommended, Side, StoredCheck,
};
use super::planning::{on_project_opened, on_turn_ended, plan_body, plan_impl, PlanTurns};
use super::revising::{revise_impl, Revision};
use super::rewriting::{self, rewrite_impl};
use super::run_side::on_run_changed;
use super::{load_home, read::read_impl, update};
use crate::agent_conversations::{AgentTurn, ConversationOrigin};
use crate::comments::{self, Discussion, DiscussionTarget, Participant};
use crate::conversation::answering::{is_for_agent_alone, DRIFT_LEAD};
use crate::conversation::{decisions, DecisionKind, DecisionOutcome};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::inbox::accept::AcceptResult;
use crate::factory::orchestrator::store::home;
use crate::factory::orchestrator::tests_fake::flow_harness;
use crate::graduation::GraduationRunState;
use crate::logging::BUFFER;
use crate::prompt_proposals::{list_proposals_impl, PromptProposalState};

type Mock = tauri::test::MockRuntime;

pub(crate) const HLD: &str = "docs/HLD.md";
pub(crate) const TEXT: &str = "# HLD\n\n- **A-1 End.** The run merges its branch.\n- **A-2 Wait.** It waits.\n- **A-3 Stop.** It stops.\n";

pub(crate) struct World {
    pub(crate) h: Harness,
}

pub(crate) fn edit(old: &str, new: &str) -> HldEdit {
    HldEdit { path: HLD.into(), heading: None, old: old.into(), new: new.into() }
}

/// The answer `built` writes `edits`, and the answer `design` gives work.
pub(crate) fn difference(id: &str, edits: Vec<HldEdit>) -> Difference {
    let answer = |edits, work: Option<&str>| Answer {
        label: "L".into(),
        consequence: "C.".into(),
        edits,
        work: work.map(str::to_string),
    };
    let mut found = Difference {
        id: id.into(),
        kind: Kind::OldText,
        question: "Secret question?".into(),
        statement: format!("Secret statement of {id}."),
        feature_ids: vec!["A-1".into()],
        sides: vec![Side {
            level: Level::Code,
            path: Some("src/run.rs".into()),
            line: Some(1),
            reference: None,
            quote: Some("fn end()".into()),
        }],
        behaviors: Vec::new(),
        gap: None,
        decision: None,
        answers: Answers {
            design: answer(Vec::new(), Some("Secret work.")),
            built: answer(edits, None),
        },
        recommended: None,
        state: S::Open,
        answer: None,
        reason: None,
        decided_at: None,
        basis: String::new(),
        rewriting: false,
        written: Vec::new(),
        act: None,
    };
    found.refresh_basis();
    found
}

/// A check whose time was over after one of its two parts.
pub(crate) fn stored(id: &str, cause: Cause, differences: Vec<Difference>) -> StoredCheck {
    let part = |state| Part { title: "P".into(), state, ..Part::default() };
    StoredCheck {
        id: id.into(),
        area: Area::Built,
        run_id: Some("g1".into()),
        parts: vec![part(PartState::Checked), part(PartState::Waiting)],
        differences,
        end: Some(EndReason::TimeLimit),
        found_at: Some("2026-12-29T10:00:00Z".into()),
        ..StoredCheck::of_design("Is it\n true?".into(), cause)
    }
}

pub(crate) fn store_check(app: &tauri::AppHandle<Mock>, check: StoredCheck) {
    update(&home(app).unwrap(), |file| {
        file.checks.push(check);
        Ok(())
    })
    .unwrap();
}

impl World {
    pub(crate) fn new(differences: Vec<Difference>) -> World {
        let h = flow_harness();
        h.handle().manage(crate::global_settings::GlobalSettingsStore::in_memory());
        h.write(HLD, TEXT);
        let w = World { h };
        w.add_check("dc1", Cause::Agent, differences);
        w
    }

    /// Three differences with one edit each.
    pub(crate) fn usual() -> World {
        World::new(vec![
            difference("d1", vec![edit("merges its branch", "opens a pull request")]),
            difference("d2", vec![edit("It waits.", "It waits for you.")]),
            difference("d3", vec![edit("It stops.", "It stops and says why.")]),
        ])
    }

    pub(crate) fn app(&self) -> tauri::AppHandle<Mock> {
        self.h.handle()
    }

    fn add_check(&self, id: &str, cause: Cause, differences: Vec<Difference>) {
        store_check(&self.app(), stored(id, cause, differences));
    }

    fn check(&self) -> StoredCheck {
        load_home(&self.app()).unwrap().1.check("dc1").cloned().unwrap()
    }

    pub(crate) fn states(&self) -> Vec<S> {
        self.check().differences.iter().map(|d| d.state).collect()
    }

    pub(crate) fn hld(&self) -> String {
        self.h.root().read_text(HLD).unwrap()
    }

    /// Decide with the basis that the check holds now.
    pub(crate) fn decide(&self, answers: &[(&str, GivenAnswer)]) -> Vec<String> {
        let check = self.check();
        let basis = |id: &str| check.difference(id).map(|d| d.basis.clone()).unwrap_or_default();
        let answers: Vec<DriftAnswer> = answers
            .iter()
            .map(|(id, answer)| DriftAnswer {
                id: id.to_string(),
                answer: *answer,
                basis: basis(id),
                reason: Some("  Because. ".into()),
            })
            .collect();
        codes(decide_impl(&self.app(), &BUFFER, "dc1", &answers).unwrap())
    }

    fn undo(&self, ids: &[&str]) -> Vec<String> {
        let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        codes(undo_impl(&self.app(), &BUFFER, "dc1", &ids).unwrap())
    }

    /// The Dashboard conversation, without its opening line.
    fn talk(&self) -> Vec<comments::Comment> {
        let floor = DiscussionTarget::floor();
        let thread = crate::factory::discussions::open_impl(&self.app(), &BUFFER, &floor).unwrap();
        thread.comments.into_iter().skip(1).collect()
    }

    fn entries(&self) -> Vec<decisions::DecisionEntry> {
        decisions::read(&self.h.machine_store())
    }

    fn proposals(&self) -> Vec<PromptProposalState> {
        list_proposals_impl(&self.h.machine_store(), HLD).iter().map(|p| p.state).collect()
    }
}

fn codes(results: Vec<DriftResult>) -> Vec<String> {
    let code = |one: DriftResult| match (one.result, one.error) {
        (AcceptResult::Applied, None) => "applied".to_string(),
        (AcceptResult::Refused, Some(error)) => error.code,
        other => panic!("{other:?}"),
    };
    results.into_iter().map(code).collect()
}

// DRF-FR-OKNP, DRF-FR-FGMR, DRF-FR-JMAO, DRF-FR-JFGW, DRF-FR-JBVR, CTL-FR-YXNG,
// PCP-FR-TFQW: one call decides each difference on its own. The edits of one file are
// one accepted proposal, and the act is one entry with counts. The conversation gets
// one line, which only the agent reads.
#[test]
fn one_call_decides_each_difference_on_its_own() {
    use GivenAnswer::{Built, Design, Keep, Later};
    let w = World::usual();
    let second = vec![edit("# HLD", "# The HLD")];
    let more = ["d4", "d5", "d6"].map(|id| difference(id, second.clone()));
    update(&home(&w.app()).unwrap(), |file| {
        file.checks[0].differences.extend(more);
        Ok(())
    })
    .unwrap();
    let given = [("d1", Built), ("d2", Built), ("d3", Design), ("d4", Keep), ("d5", Later)];
    assert_eq!(w.decide(&given), ["applied"; 5]);

    assert_eq!(w.states(), [S::Decided, S::Decided, S::ToPlan, S::Kept, S::Open, S::Open]);
    let expected = TEXT
        .replace("merges its branch", "opens a pull request")
        .replace("It waits.", "It waits for you.");
    assert_eq!(w.hld(), expected);
    assert_eq!(w.proposals(), [PromptProposalState::Accepted]);
    let check = w.check();
    let reasons: Vec<_> = check.differences.iter().map(|d| d.reason.as_deref()).collect();
    assert_eq!(reasons, [None, None, None, Some("Because."), None, None]);
    // The surface does not see what the undo needs.
    let shown = read_impl(&w.app(), &BUFFER, "dc1").unwrap();
    assert!(shown.differences.iter().all(|d| d.written.is_empty() && d.act.is_none()));
    assert_eq!(shown.summary.to_plan, 1);

    let talk = w.talk();
    assert_eq!(talk.len(), 1, "{talk:?}");
    assert!(is_for_agent_alone(&talk[0]));
    let words =
        "4 differences of a drift check: the HLD changed in 2 places, 1 to build, 1 can stay";
    assert!(talk[0].body.contains(&format!("The author decided {words}.")), "{}", talk[0].body);
    let entries = w.entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        (entries[0].kind, entries[0].outcome, entries[0].words.as_str()),
        (DecisionKind::Drift, DecisionOutcome::Done, format!("You decided {words}").as_str())
    );

    // CTL-FR-BIEO: an act that decides nothing writes no entry.
    assert_eq!(w.decide(&[("d5", Later)]), ["applied"]);
    assert_eq!(w.entries().len(), 1);

    // DRF-FR-UNEL.
    let filter = crate::logging::LogFilter::default();
    let (records, _) = BUFFER.export_text(&filter).expect("the records");
    assert!(records.contains("decide_drift"));
    for text in ["Secret", "opens a pull request", "Because."] {
        assert!(!records.contains(text), "a record holds {text:?}");
    }
}

// DRF-FR-OKNP, DRF-FR-ODFD, DRF-FR-FGMR, DRF-FR-WKPN: a refusal names its error and stops no other
// entry. An entry whose edits do not all fit writes none of them.
#[test]
fn a_refused_answer_stops_no_other_one() {
    let w = World::new(vec![
        difference("old basis", vec![edit("It waits.", "x")]),
        difference("half", vec![edit("It waits.", "x"), edit("No such text.", "y")]),
        difference("same place", vec![edit("It stops.", "It ends.")]),
        difference("taken place", vec![edit("It stops.", "It halts.")]),
        // DRF-FR-WKPN: the text that a call wrote before the application stopped.
        difference(
            "written before",
            vec![edit("The run opens one.", "The run merges its branch.")],
        ),
        difference("planned", Vec::new()),
        difference("kept", Vec::new()),
    ]);
    update(&home(&w.app()).unwrap(), |file| {
        let found = &mut file.checks[0].differences;
        (found[5].state, found[6].state) = (S::Planned, S::Kept);
        Ok(())
    })
    .unwrap();
    let check = w.check();
    let given = |id: &str, basis: &str| DriftAnswer {
        id: id.into(),
        answer: GivenAnswer::Built,
        basis: basis.into(),
        reason: None,
    };
    let now = |id: &str| given(id, &check.difference(id).unwrap().basis);
    let answers = [
        given("old basis", "0"),
        given("none", ""),
        now("half"),
        now("same place"),
        now("taken place"),
        now("written before"),
        now("same place"),
        now("planned"),
        now("kept"),
    ];
    let results = decide_impl(&w.app(), &BUFFER, "dc1", &answers).unwrap();
    // DRF-FR-BXQE: also inside one call.
    let by: Vec<_> =
        results.iter().map(|one| serde_json::to_value(&one.error).unwrap()["by"].clone()).collect();
    assert_eq!((by[2].as_str(), by[4].as_str()), (Some("other"), Some("answer")));
    assert_eq!(
        codes(results),
        [
            "difference_changed",
            "unknown_difference",
            "text_changed",
            "applied",
            "text_changed",
            "applied",
            "difference_changed",
            "already_planned",
            "difference_changed",
        ]
    );
    let ended = TEXT.replace("It stops.", "It ends.");
    assert_eq!(w.hld(), ended);
    assert_eq!(w.undo(&["written before"]), ["applied"]);
    assert_eq!(w.hld(), ended.replace("The run merges its branch.", "The run opens one."));
    let unknown = decide_impl(&w.app(), &BUFFER, "dc9", &[]).unwrap_err();
    assert_eq!(unknown.code, "unknown_check");
}

// DRF-FR-FGMR, PCP-FR-04: a proposal that waits on the file refuses each entry with an
// edit of it, and not the others.
#[test]
fn a_proposal_that_waits_refuses_the_edits_of_its_file() {
    let w = World::usual();
    crate::factory::inbox::tests_accept::propose_hld_change(&w.h);
    let before = w.hld();
    let given = [("d1", GivenAnswer::Built), ("d2", GivenAnswer::Design)];
    assert_eq!(w.decide(&given), ["proposal_pending", "applied"]);
    assert_eq!(w.states(), [S::Open, S::ToPlan, S::Open]);
    assert_eq!(w.hld(), before);
}

// DRF-FR-FGMR, DRF-FR-KNXC, PCP-FR-RDSM: a main branch with no confirmation refuses each
// entry that writes the HLD, and not the others. An undo passes the same check.
#[test]
fn an_unconfirmed_main_branch_refuses_the_edits() {
    use GivenAnswer::{Built, Design};
    let w = World::usual();
    let repo = git2::Repository::open(w.h.dir.path()).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    let tree = repo.find_tree(repo.index().unwrap().write_tree().unwrap()).unwrap();
    let by = git2::Signature::now("Test", "test@example.com").unwrap();
    repo.commit(Some("HEAD"), &by, &by, "seed", &tree, &[]).unwrap();
    assert_eq!(w.decide(&[("d3", Built)]), ["applied"], "with no guard yet");
    let before = w.hld();
    w.app().manage(crate::git::write_guard::commands::WriteGuardState::offline());
    w.app().manage(crate::github_tokens::GithubTokens::default());
    let refused = "main_branch_write_unconfirmed";
    assert_eq!(w.decide(&[("d1", Built), ("d2", Design)]), [refused, "applied"]);
    assert_eq!(w.undo(&["d3", "d2"]), [refused, "applied"]);
    assert_eq!(w.states(), [S::Open, S::Open, S::Decided]);
    assert_eq!(w.hld(), before);
}

// DRF-FR-KNXC, DRF-FR-WKPN, CTL-FR-AXKT: an undo takes the edits back and opens the difference. The
// entry of a call is undone when nothing of the call stands any more.
#[test]
fn an_undo_takes_the_edits_back() {
    use GivenAnswer::{Built, Design, Keep};
    let w = World::new(vec![
        difference("d1", vec![edit("merges its branch", "opens a pull request")]),
        // Its edit stands on the text of the first one.
        difference("d2", vec![edit("opens a pull request", "opens a pull request for you")]),
        difference("d3", vec![edit("- **A-3 Stop.** It stops.\n", "")]),
        difference("d4", Vec::new()),
        // Work too, and an edit that stands on the new text of the edit before it.
        {
            let edits = vec![edit("# HLD", "# The HLD"), edit("# The HLD", "# The whole HLD")];
            let mut found = difference("d5", Vec::new());
            found.answers.design.edits = edits;
            found.refresh_basis();
            found
        },
        // The same edit as the one of the first one, which wrote it.
        difference("d6", vec![edit("merges its branch", "opens a pull request")]),
    ]);
    assert_eq!(w.decide(&[("d1", Built)]), ["applied"]);
    let (written, proposals) = (w.hld(), w.proposals());
    assert_eq!(w.decide(&[("d6", Built)]), ["applied"]);
    assert_eq!(w.proposals(), proposals, "nothing is written again");
    assert_eq!((w.undo(&["d6"]), w.hld()), (vec!["applied".to_string()], written));
    assert_eq!((w.undo(&["d1"]), w.hld()), (vec!["applied".to_string()], TEXT.to_string()));

    let w = World::new(w.check().differences);
    assert_eq!(w.decide(&[("d1", Built), ("d2", Built), ("d3", Built)]), ["applied"; 3]);
    assert_eq!(w.decide(&[("d4", Keep), ("d5", Design)]), ["applied"; 2]);
    assert!(w.hld().starts_with("# The whole HLD\n") && w.states()[4] == S::ToPlan);

    // The second one was written over the text of the first one.
    assert_eq!(w.undo(&["d1", "d3"]), ["text_changed", "applied"]);
    assert_eq!(w.entries().len(), 2, "two answers of the first call still stand");
    assert_eq!(w.undo(&["d1", "d2", "d1", "none"]), ["applied", "applied", "unknown_difference"]);
    assert_eq!(w.undo(&["d4", "d5"]), ["applied"; 2]);
    assert_eq!(w.hld(), TEXT);
    assert_eq!(w.states(), [S::Open; 6]);
    let check = w.check();
    assert!(check.differences.iter().all(|d| d.answer.is_none() && d.decided_at.is_none()));
    let entries = w.entries();
    let undone: Vec<_> = entries.iter().map(|e| e.undoes.as_deref()).collect();
    assert_eq!(undone, [None, None, Some(&*entries[0].id), Some(&*entries[1].id)]);

    // The author changed the new text, and another one is planned.
    assert_eq!(w.decide(&[("d1", Built), ("d4", Design)]), ["applied"; 2]);
    w.h.write(HLD, &w.hld().replace("opens a pull request", "opens one"));
    update(&home(&w.app()).unwrap(), |file| {
        file.checks[0].differences[3].state = S::Planned;
        Ok(())
    })
    .unwrap();
    assert_eq!(w.undo(&["d1", "d4"]), ["text_changed", "already_planned"]);
    assert_eq!(w.states()[..4], [S::Decided, S::Open, S::Open, S::Planned]);
}

// DRF-FR-AQZK: the author does not agree with the proposed answer.
#[test]
fn a_questioned_difference_is_for_the_author_alone() {
    let w = World::usual();
    let check = question_impl(&w.app(), &BUFFER, "dc1", "d1").unwrap();
    assert_eq!((check.summary.open.old_text, check.summary.open.your_call), (2, 1));
    assert_eq!(w.decide(&[("d1", GivenAnswer::Keep)]), ["applied"]);
    for (id, code) in [("d1", "difference_changed"), ("d9", "unknown_difference")] {
        assert_eq!(question_impl(&w.app(), &BUFFER, "dc1", id).unwrap_err().code, code);
    }
}

/// Turns that start with the id `turn-1`, or not at all.
#[derive(Default)]
pub(crate) struct FakeTurns {
    pub(crate) refuses: bool,
    pub(crate) over: bool,
    pub(crate) started: Mutex<Vec<String>>,
}

impl PlanTurns<Mock> for FakeTurns {
    fn start(
        &self,
        _: &tauri::AppHandle<Mock>,
        thread: &Discussion,
        comment_id: &str,
    ) -> Result<String, String> {
        let comment = thread.comments.iter().find(|c| c.id == comment_id).expect("the comment");
        assert!(is_for_agent_alone(comment));
        self.started.lock().unwrap().push(comment.body.clone());
        if self.refuses {
            return Err("slot_agent_unavailable".into());
        }
        Ok("turn-1".into())
    }

    fn is_over(&self, _: &tauri::AppHandle<Mock>, _: &str) -> bool {
        self.over
    }
}

/// A turn of the Dashboard conversation.
pub(crate) fn floor_turn(w: &World, id: &str) -> AgentTurn {
    let floor = DiscussionTarget::floor();
    let thread = crate::factory::discussions::open_impl(&w.app(), &BUFFER, &floor).unwrap();
    let calls = serde_json::json!([]);
    let turn = crate::agent_servers::fake_desk::turn(id, &thread.id, "delivered", calls);
    AgentTurn { origin: ConversationOrigin::of(&thread), ..turn }
}

/// The agent proposes one task in the Dashboard conversation.
fn propose_task(w: &World) {
    use crate::map_plan::{MapPlanRow, NewTaskFields, ProposalComment, RowFields, RowState};
    let floor = DiscussionTarget::floor();
    let thread = crate::factory::discussions::open_impl(&w.app(), &BUFFER, &floor).unwrap();
    let fields =
        NewTaskFields { name: "Build it".into(), body: "Build.\n".into(), ..Default::default() };
    let row = MapPlanRow {
        key: "r".into(),
        fields: RowFields::NewTask(fields),
        state: RowState::Waiting,
        blocked_by: None,
        error: None,
        result: None,
        progress: None,
    };
    let author = Participant::Agent {
        agent_id: crate::agents::DEFAULT_AGENT_ID.into(),
        handle: "gerald".into(),
        model: None,
        title: None,
    };
    let comment = ProposalComment { body: "One task.".into(), author, spoken_original: None };
    let origin = ConversationOrigin::of(&thread);
    crate::map_plan::record_map_plan_proposal(&w.app(), &origin, vec![row], comment)
        .expect("a proposal");
}

// DRF-FR-TASY, DRF-FR-CWCD, DRF-FR-WIDF: the work goes to the agent in one comment, and stays
// planned only where its turn made a proposal.
#[test]
fn work_stays_planned_only_with_a_proposal() {
    use GivenAnswer::{Built, Design};
    struct Row {
        name: &'static str,
        turns: FakeTurns,
        /// Before the turn, and in it.
        proposes: (bool, bool),
        restarts: bool,
        answer: Result<usize, &'static str>,
        state: S,
    }
    let turns = |refuses, over| FakeTurns { refuses, over, started: Mutex::default() };
    let row = |name, turns, proposes, answer, state| Row {
        name,
        turns,
        proposes,
        restarts: false,
        answer,
        state,
    };
    let no = (false, false);
    for row in [
        row("a proposal", turns(false, false), (false, true), Ok(2), S::Planned),
        row("no proposal", turns(false, false), no, Ok(2), S::ToPlan),
        row("an earlier one alone", turns(false, false), (true, false), Ok(2), S::ToPlan),
        row("over at once", turns(false, true), no, Ok(2), S::ToPlan),
        Row { restarts: true, ..row("a restart", turns(false, false), no, Ok(2), S::ToPlan) },
        row("no agent", turns(true, false), no, Err("slot_agent_unavailable"), S::ToPlan),
    ] {
        let w = World::usual();
        let name = row.name;
        let plan = || plan_impl(&w.app(), &BUFFER, &row.turns, "dc1");
        assert_eq!(plan().unwrap_err().code, "nothing_to_plan", "{name}");
        w.decide(&[("d1", Design), ("d2", Design), ("d3", Built)]);
        if row.proposes.0 {
            propose_task(&w);
        }
        if row.proposes.0 {
            assert!(
                crate::factory::drift::input::read_plan(&w.app()).proposal_waits,
                "DRF-FR-WIDF"
            );
        }
        let answer = plan().map(|done| done.planned).map_err(|e| e.code);
        assert_eq!(answer, row.answer.map_err(str::to_string), "{name}");
        let body = row.turns.started.lock().unwrap().pop().expect("a turn");
        assert!(body.contains("`d1`: Secret statement of d1.") && body.contains("`d2`"), "{body}");
        assert!(body.contains("Work: Secret work.") && !body.contains("`d3`"), "{body}");
        if !row.turns.refuses && !row.turns.over {
            assert_eq!(w.states()[..2], [S::Planned; 2], "{name}: while the turn runs");
            // DRF-FR-CWCD: the turn of another comment ends nothing.
            let mut turn = floor_turn(&w, "another");
            on_turn_ended(&w.app(), &turn);
            assert_eq!(w.states()[..2], [S::Planned; 2], "{name}");
            if row.proposes.1 {
                propose_task(&w);
            }
            turn.id = "turn-1".into();
            match row.restarts {
                // This process knows no turn.
                true => on_project_opened(&w.app()),
                false => on_turn_ended(&w.app(), &turn),
            }
        }
        assert_eq!(w.states(), [row.state, row.state, S::Decided], "{name}");
        assert!(w.check().plannings.is_empty(), "{name}");
    }
}

// DRF-FR-BXQE, DRF-FR-KVRJ, DRF-FR-CXFU, DRF-FR-ULOI: two answers edit one sentence. The second one is
// refused after the first, and the refusal says why. The default agent then writes a new
// text in a turn that no message started, the author sees it, and that answer counts. A
// turn that writes nothing leaves the difference as it was.
#[test]
fn the_agent_writes_a_new_text_where_two_answers_edit_one_sentence() {
    use GivenAnswer::Built;
    let w = World::new(vec![
        difference("d1", vec![edit("The run merges its branch.", "The run opens a pull request.")]),
        difference("d2", vec![edit("The run merges its branch.", "The run merges after a day.")]),
        difference("d3", vec![edit("It waits.", "It waits for you.")]),
    ]);
    let refusal = |id: &str| {
        let basis = w.check().difference(id).unwrap().basis.clone();
        let answer = DriftAnswer { id: id.into(), answer: Built, basis, reason: None };
        let done = decide_impl(&w.app(), &BUFFER, "dc1", &[answer]).unwrap().remove(0);
        done.error.map(|e| {
            let shown = serde_json::to_value(&e).unwrap();
            (e.code, shown["by"].as_str().map(str::to_string))
        })
    };
    assert_eq!(refusal("d1"), None);
    assert_eq!(refusal("d2"), Some(("text_changed".into(), Some("answer".into()))));
    w.h.write(HLD, &w.hld().replace("It waits.", "It sleeps."));
    assert_eq!(refusal("d3"), Some(("text_changed".into(), Some("other".into()))));

    let rewrite = |turns: &FakeTurns, id: &str| {
        rewrite_impl(&w.app(), &BUFFER, turns, "dc1", id).map_err(|e| e.code)
    };
    let refuses = FakeTurns { refuses: true, ..FakeTurns::default() };
    assert_eq!(rewrite(&refuses, "d2").unwrap_err(), "slot_agent_unavailable");
    assert_eq!(rewrite(&refuses, "d1").unwrap_err(), "difference_changed", "it is decided");
    assert!(w.check().rewrites.is_empty() && !w.check().differences[1].rewriting);

    let revise = |new: &str| {
        let args = serde_json::json!({ "check_id": "dc1", "difference_id": "d2", "answer": {
            "key": "built", "label": "L", "consequence": "C.", "edits": [{ "path": HLD,
                "old": "The run opens a pull request.", "new": new }] } });
        // No message of the author started the turn.
        let tool = crate::tools::factory_tools::ReviseDriftTool::new(w.app(), None);
        tool.run(serde_json::from_value(args).unwrap()).map_err(|e| e.code)
    };
    assert_eq!(revise("x").unwrap_err(), "not_allowed");
    let turns = FakeTurns::default();
    for (restarts, writes) in [(false, false), (true, false), (false, true)] {
        let before = w.check().differences[1].clone();
        let shown = rewrite(&turns, "d2").expect("a turn");
        assert!(shown.differences.iter().any(|d| d.id == "d2" && d.rewriting));
        assert!(rewrite(&turns, "d2").is_ok(), "one turn is enough");
        let told = std::mem::take(&mut *turns.started.lock().unwrap());
        let [body] = &told[..] else { panic!("{told:?}") };
        for text in [
            "`d2`",
            "The run merges after a day.",
            "Secret statement of d1.",
            "> The run opens a pull request.",
        ] {
            assert!(body.contains(text), "{text}: {body}");
        }
        if writes {
            revise("The run opens a pull request after a day.").expect("revised");
        }
        rewriting::on_turn_ended(&w.app(), &floor_turn(&w, "another"));
        assert!(w.check().differences[1].rewriting, "the turn of another comment");
        let turn = floor_turn(&w, "turn-1");
        match restarts {
            true => rewriting::on_project_opened(
                &w.app(),
                &FakeTurns { over: true, ..FakeTurns::default() },
            ),
            false => rewriting::on_turn_ended(&w.app(), &turn),
        }
        let after = w.check().differences[1].clone();
        assert!(!after.rewriting && w.check().rewrites.is_empty());
        assert_eq!(after == before, !writes, "{restarts} {writes}");
        assert_eq!(after.state, S::Open, "the author decides");
    }
    assert_eq!(refusal("d2"), None);
    assert!(w.hld().contains("The run opens a pull request after a day."));
}

// DRF-FR-OBXQ, DRF-FR-TASY: the answer that no test is needed keeps the difference, so it
// does not come back. The other one plans the tests by their behaviors, and the work of a
// feature names its plan item.
#[test]
fn a_missing_test_is_kept_or_planned() {
    let mut test = difference("d1", Vec::new());
    test.kind = Kind::MissingTest;
    test.sides[0].level = Level::Feature;
    (test.sides[0].path, test.sides[0].reference) = (None, Some("f1".into()));
    test.behaviors = vec![Behavior {
        text: "It waits.".into(),
        reference: None,
        path: Some(HLD.into()),
        quote: Some("It waits.".into()),
    }];
    let w = World::new(vec![test]);
    assert_eq!(w.decide(&[("d1", GivenAnswer::Built)]), ["applied"]);
    assert_eq!(
        (w.states(), w.check().differences[0].answer.as_deref()),
        (vec![S::Kept], Some("keep"))
    );
    assert_eq!(w.undo(&["d1"]), ["applied"]);
    w.decide(&[("d1", GivenAnswer::Design)]);
    assert_eq!(w.states(), [S::ToPlan]);
    let body = plan_body(&w.check(), &["d1".to_string()]);
    for text in ["No test: It waits.", "Plan items: f1", "Files: docs/HLD.md"] {
        assert!(body.contains(text), "{text}: {body}");
    }
}

// DRF-FR-HAVS, DRF-FR-AOBZ, DRF-FR-RBJE: only a check of an agent whose run ended by itself tells
// the agent, and its comment has the counts.
#[test]
fn the_end_of_a_check_of_an_agent_tells_the_agent_one_time() {
    use GraduationRunState::{Completed, Discarded, Failed, Interrupted};
    let w = World::usual();
    let mut check = w.check();
    for (cause, run, tells) in [
        (Cause::Agent, Completed, true),
        (Cause::Agent, Failed, true),
        (Cause::Agent, Discarded, false),
        (Cause::Agent, Interrupted, false),
        (Cause::Author, Completed, false),
    ] {
        check.cause = cause;
        assert_eq!(tells_the_agent(&check, run), tells, "{cause:?} {run:?}");
    }
    let body = end_body(&check, 0, Completed);
    for part in [
        "- Check: `dc1`",
        "\"Is it true?\"",
        "- End: `time_limit`",
        "3 old_text, 0 missing_work, 0 missing_test, 0 your_call, 0 small",
        "1 of 2 checked, 1 left",
    ] {
        assert!(body.contains(part), "{part}: {body}");
    }
    (check.end, check.planned) = (None, 4);
    let body = end_body(&check, 2, Failed);
    assert!(body.contains("open work of the plan holds: 4"), "{body}");
    assert!(body.contains("- End: `failed`"));
    // DRF-FR-BVEA: a check that found only known ones did not find that all is well.
    assert!(
        body.contains("did not settle: 2. So what the check compared does not agree"),
        "{body}"
    );

    let lines = || w.talk().into_iter().filter(|c| c.body.starts_with(DRIFT_LEAD)).count();
    on_run_changed(&w.app(), "dc1", Interrupted);
    assert_eq!(lines(), 0);
    for _ in 0..2 {
        on_run_changed(&w.app(), "dc1", Completed);
    }
    assert_eq!(lines(), 1);
    assert!(w.talk().iter().filter(|c| c.body.starts_with(DRIFT_LEAD)).all(is_for_agent_alone));
    // DRF-FR-AOBZ: the project has no agent that answers, and the check is as before.
    assert_eq!(w.states(), [S::Open; 3]);
}

// DRT-FR-VPGK, DRT-FR-NVXD, DRF-FR-ODFD: a revision replaces what it names, and the
// author must see it before the old answer counts.
#[test]
fn a_revision_changes_the_text_and_decides_nothing() {
    let w = World::usual();
    let old = w.check().differences[0].basis.clone();
    let revise = |id: &str, revision| revise_impl(&w.app(), &BUFFER, "dc1", id, revision);
    let answer = |edits, work: Option<&str>| Revision {
        answer: Some((
            AnswerKey::Built,
            Answer {
                label: "N".into(),
                consequence: "D.".into(),
                edits,
                work: work.map(Into::into),
            },
        )),
        ..Revision::default()
    };
    let statement = |text: &str| Revision { statement: Some(text.into()), ..Revision::default() };
    for (name, id, revision, code) in [
        ("nothing", "d1", Revision::default(), "bad_revision"),
        ("blank", "d1", statement(" "), "bad_revision"),
        ("too long", "d1", statement(&"x".repeat(601)), "bad_revision"),
        ("no effect", "d1", answer(Vec::new(), Some(" ")), "bad_revision"),
        ("no such text", "d1", answer(vec![edit("Nothing", "x")], None), "bad_edit"),
        (
            "no HLD file",
            "d1",
            {
                let mut other = edit("Given", "x");
                other.path = "stories/f1.md".into();
                answer(vec![other], None)
            },
            "bad_edit",
        ),
        ("unknown", "d9", statement("New."), "unknown_difference"),
    ] {
        assert_eq!(revise(id, revision).unwrap_err().code, code, "{name}");
    }
    assert_eq!(w.check().differences[0].basis, old);
    update(&home(&w.app()).unwrap(), |file| {
        file.checks[0].differences[0].kind = Kind::Small;
        Ok(())
    })
    .unwrap();
    let mut revision = answer(vec![edit("merges its branch", "ends")], None);
    revision.statement = Some(" New. ".into());
    revision.recommended =
        Some(Recommended { answer: AnswerKey::Design, reason: "It is safer.".into() });
    revise("d1", revision).unwrap();
    let found = w.check().differences[0].clone();
    assert_eq!((found.statement.as_str(), found.state), ("New.", S::Open));
    assert_eq!(found.answers.built.label, "N");
    assert_eq!(found.kind, Kind::YourCall, "DRF-FR-TESQ: it edits the HLD now");
    assert!(found.recommended.is_some() && found.basis != old);
    assert_eq!(w.hld(), TEXT);
    w.decide(&[("d1", GivenAnswer::Keep)]);
    assert_eq!(revise("d1", statement("Late.")).unwrap_err().code, "already_decided");
}

// DIB-FR-UZID, DIB-FR-JBAS, DIB-FR-WQQN, DIB-FR-DWWK, DIB-FR-YWOK: a check waits in the
// inbox while it holds an open difference or work to plan, after a conflict and
// before a merge, and with no recommendation.
#[test]
fn a_check_waits_in_the_inbox_until_nothing_is_left() {
    use crate::factory::inbox::model::InboxKind;
    use crate::factory::orchestrator::tests_fake::FakeEffects;
    let w = World::usual();
    let items = || {
        let effects = FakeEffects::default();
        let list = crate::factory::inbox::ops::list_impl(&w.app(), &BUFFER, &effects).unwrap();
        let mine = list.into_iter().filter(|item| item.kind == InboxKind::Drift);
        mine.map(|item| serde_json::to_value(item).unwrap()).collect::<Vec<_>>()
    };
    let first = items();
    assert_eq!(first.len(), 1);
    let item = &first[0];
    for (field, value) in [
        ("id", serde_json::json!("drift:dc1")),
        ("title", "Is it true?".into()),
        ("group", "approvals".into()),
        ("proposalRef", serde_json::json!({ "kind": "drift", "id": "dc1" })),
        ("since", "2026-12-29T10:00:00Z".into()),
        (
            "drift",
            serde_json::json!({ "oldText": 3, "missingWork": 0, "missingTest": 0, "yourCall": 0,
                "small": 0, "toPlan": 0 }),
        ),
    ] {
        assert_eq!(item[field], value, "{field}");
    }
    assert!(item.get("recommendation").is_none() && item.get("reject").is_none());
    assert!(InboxKind::Conflict < InboxKind::Drift && InboxKind::Drift < InboxKind::Merge);

    use GivenAnswer::{Design, Keep};
    w.decide(&[("d1", Keep), ("d2", Keep), ("d3", Design)]);
    assert_eq!(items()[0]["drift"]["toPlan"], 1);
    assert_eq!(w.undo(&["d3"]), ["applied"]);
    w.decide(&[("d3", Keep)]);
    assert!(items().is_empty());
    let sources = crate::factory::orchestrator::recompute::SOURCE_EVENTS;
    assert!(sources.contains(&super::DRIFT_CHANGED));
}
