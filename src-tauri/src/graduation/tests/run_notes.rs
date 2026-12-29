//! The agent notes and the follow-ups of a run, through the desk and the
//! commands (`RNF-run-notes-and-follow-ups.md`; `NAT-notify-author-tool.md`;
//! `PFU-propose-follow-up-tool.md`).

use super::*;
use crate::tools::author_tools::{AuthorDesk, FollowUpArgs, FollowUpKindArg, NoteLevel};

fn working_run(fx: &Fixture) -> GraduationRun {
    let stream = fx.stream("editor");
    let mut run = fx.enqueue(&stream, "Write the panel.");
    run.state = GraduationRunState::Working;
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    run
}

fn desk(fx: &Fixture, run: &GraduationRun) -> Arc<dyn AuthorDesk> {
    crate::graduation::live_escalation::GraduationAuthorDesk::new(
        &fx.app,
        run,
        crate::graduation::live_turn::next_generation(),
        GraduationEscalationOrigin::Work,
        0,
    )
}

fn follow_up(title: &str) -> FollowUpArgs {
    FollowUpArgs {
        kind: FollowUpKindArg::Task,
        title: title.to_string(),
        description: format!("Do {title}."),
        reason: "Out of scope.".to_string(),
    }
}

fn acknowledge(fx: &Fixture, run_id: &str, note_id: &str) -> Result<GraduationRun, String> {
    crate::graduation::acknowledge_agent_note(
        fx.app.clone(),
        run_id.to_string(),
        note_id.to_string(),
        Default::default(),
    )
}

fn create_note_task(fx: &Fixture, run_id: &str, note_id: &str) -> Result<GraduationRun, String> {
    crate::graduation::create_note_task(
        fx.app.clone(),
        run_id.to_string(),
        note_id.to_string(),
        Default::default(),
    )
}

/// What the creation of a task answers, where a test makes no real task.
fn made(task_id: &str) -> crate::graduation::run_notes::Accepted {
    crate::graduation::run_notes::Accepted {
        task_id: task_id.into(),
        task_feature_id: Some("PAY-3".into()),
    }
}

/// The project's files, as the task storage reads them.
fn project_root(fx: &Fixture) -> crate::fs::RootFs {
    let access = fx.app.state::<crate::fs::FsAccessState>().get().unwrap();
    crate::fs::RootFs::new(fx.root(), access)
}

/// CTL-FR-JIAA: the words of the decision record of the project.
fn decided_words(fx: &Fixture) -> Vec<String> {
    let project = fx.app.state::<crate::project::ProjectState>();
    let entries = crate::conversation::decisions::read(&project.require_store().unwrap());
    entries.into_iter().map(|entry| entry.words).collect()
}

fn decide(
    fx: &Fixture,
    run_id: &str,
    id: &str,
    decision: FollowUpDecision,
) -> Result<GraduationRun, String> {
    decide_read(fx, run_id, id, decision, None)
}

/// The decision of an author who read the revision `revision`.
fn decide_read(
    fx: &Fixture,
    run_id: &str,
    id: &str,
    decision: FollowUpDecision,
    revision: Option<u32>,
) -> Result<GraduationRun, String> {
    crate::graduation::decide_follow_up(
        fx.app.clone(),
        run_id.to_string(),
        id.to_string(),
        decision,
        revision,
        None,
        Default::default(),
    )
}

// RNF-FR-HEJN, RNF-FR-MJFJ, RNF-FR-HNES, RNF-FR-MGHE, NAT-FR-BZUF,
// PFU-FR-CIBH: a note and a follow-up are on the record when the tool answers,
// with ids in the order of arrival, the turn kind, and the pass; a later write
// of an older copy of the run keeps them.
#[test]
fn a_note_and_a_follow_up_are_on_the_record_and_outlive_an_older_copy() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let older_copy = fx.reload(&run.id);
    let desk = desk(&fx, &run);
    assert_eq!(desk.notify(NoteLevel::Warning, "A risk.".into()).unwrap(), "n1");
    assert_eq!(desk.notify(NoteLevel::Info, "A skip.".into()).unwrap(), "n2");
    assert_eq!(desk.propose_follow_up(follow_up("cache")).unwrap(), "f1");
    let stored = fx.reload(&run.id);
    assert_eq!(stored.agent_notes.len(), 2);
    let note = &stored.agent_notes[0];
    assert_eq!((note.level, note.state), (AgentNoteLevel::Warning, AgentNoteState::New));
    assert_eq!((note.turn_kind.as_str(), note.pass), ("work", 1));
    let follow_up = &stored.follow_ups[0];
    assert_eq!((follow_up.id.as_str(), follow_up.state), ("f1", FollowUpState::Proposed));
    assert_eq!(follow_up.title, "cache");

    let mut stale = older_copy;
    crate::graduation::save_run(&fx.app, &mut stale).expect("saved");
    let after = fx.reload(&run.id);
    assert_eq!(after.agent_notes.len(), 2, "an older copy drops no note");
    assert_eq!(after.follow_ups.len(), 1);
}

// RNF-FR-TJVW, NAT-FR-WOXR, PFU-FR-OBWT: one turn records at most 20 notes and
// 10 follow-ups; a call past a limit records nothing; a new turn starts again.
#[test]
fn one_turn_records_at_most_twenty_notes_and_ten_follow_ups() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let turn = desk(&fx, &run);
    for _ in 0..20 {
        turn.notify(NoteLevel::Info, "N.".into()).unwrap();
    }
    assert_eq!(
        turn.notify(NoteLevel::Info, "One more.".into()).unwrap_err(),
        crate::tools::author_tools::NOTE_LIMIT_TEXT
    );
    for i in 0..10 {
        turn.propose_follow_up(follow_up(&format!("t{i}"))).unwrap();
    }
    assert_eq!(
        turn.propose_follow_up(follow_up("more")).unwrap_err(),
        crate::tools::author_tools::FOLLOW_UP_LIMIT_TEXT
    );
    let stored = fx.reload(&run.id);
    assert_eq!((stored.agent_notes.len(), stored.follow_ups.len()), (20, 10));
    let next_turn = desk(&fx, &run);
    assert_eq!(next_turn.notify(NoteLevel::Info, "Next turn.".into()).unwrap(), "n21");
}

// RNF-FR-SNBO: an acknowledge moves a note to `acknowledged`
// once; an unknown note and an unknown run are refused.
#[test]
fn a_note_is_acknowledged_once() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    desk(&fx, &run).notify(NoteLevel::Warning, "A risk.".into()).unwrap();
    let done = acknowledge(&fx, &run.id, "n1").expect("acknowledged");
    let note = &done.agent_notes[0];
    assert_eq!(note.state, AgentNoteState::Acknowledged);
    let at = note.acknowledged_at.clone().expect("the instant");
    let again = acknowledge(&fx, &run.id, "n1").expect("unchanged");
    assert_eq!(again.agent_notes[0].acknowledged_at.as_deref(), Some(at.as_str()));
    assert_eq!(acknowledge(&fx, &run.id, "n9").unwrap_err(), "unknown_note");
    assert_eq!(acknowledge(&fx, "no-run", "n1").unwrap_err(), "run_not_found");
}

// RNF-FR-DWOT, RNF-FR-WOXR, RNF-FR-OBWT, RNF-FR-GWOJ: a dismiss creates
// nothing; an accept creates a task named for the title with the description
// as its prompt; a decided follow-up is refused; a run of no Factory item
// records no task. RNF-FR-CZLT: such a run has no place in the plan, so a go
// and a plan write nothing.
#[test]
fn a_follow_up_is_dismissed_or_accepted_as_a_task() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let desk = desk(&fx, &run);
    desk.propose_follow_up(follow_up("cache")).unwrap();
    desk.propose_follow_up(follow_up("index")).unwrap();
    let shares = crate::synthesis_store::tests::ShareLog::install(&fx.app);
    for decision in [FollowUpDecision::Go, FollowUpDecision::Plan] {
        assert_eq!(decide(&fx, &run.id, "f1", decision).unwrap_err(), "no_feature");
        assert_eq!(fx.reload(&run.id).follow_ups[0].state, FollowUpState::Proposed);
    }
    let dismissed = decide(&fx, &run.id, "f1", FollowUpDecision::Dismiss).expect("dismissed");
    assert!(shares.take().is_empty());
    assert_eq!(dismissed.follow_ups[0].state, FollowUpState::Dismissed);
    assert!(dismissed.follow_ups[0].task_id.is_none());
    assert!(dismissed.follow_ups[0].decided_at.is_some());

    let accepted = decide(&fx, &run.id, "f2", FollowUpDecision::Accept).expect("accepted");
    let entry = &accepted.follow_ups[1];
    assert_eq!(entry.state, FollowUpState::Accepted);
    assert!(entry.task_feature_id.is_none(), "no Factory item");
    let task_id = entry.task_id.clone().expect("a task");
    // SBY-FR-XOMT: the accepted task is shared.
    assert_eq!(shares.take(), [task_id.as_str()]);
    let root = project_root(&fx);
    let record = crate::tasks::task_record(&root, &task_id).expect("the task");
    assert_eq!(record.name, "index");
    assert!(record.follows_run_id.is_none(), "DRS-FR-MUWV");
    let prompt = record.prompt_path.clone().expect("a prompt");
    let contents = crate::tasks::load_task_file_impl(&root, &task_id, &prompt).expect("read");
    assert_eq!(contents.body.trim(), "Do index.");

    for id in ["f1", "f2"] {
        let refused = decide(&fx, &run.id, id, FollowUpDecision::Accept).unwrap_err();
        assert_eq!(refused, "follow_up_decided");
    }
    assert_eq!(
        decide(&fx, &run.id, "f9", FollowUpDecision::Dismiss).unwrap_err(),
        "unknown_follow_up"
    );
    assert_eq!(
        decide(&fx, "no-run", "f1", FollowUpDecision::Dismiss).unwrap_err(),
        "run_not_found"
    );
    // CTL-FR-XMCN, CTL-FR-BIEO: one entry for each decision that was made. A
    // discard by the Factory writes none.
    crate::graduation::discard_run_in_process(&fx.app, run.id).expect("discarded");
    let words = ["You dismissed the follow-up cache", "You accepted the follow-up index"];
    assert_eq!(decided_words(&fx), words);
}

// RNF-FR-PXHC: a decision on a text that an agent changed after the author read it
// is refused and makes nothing, and one on the text that shows is taken.
#[test]
fn a_decision_names_the_text_that_the_author_read() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    desk(&fx, &run).propose_follow_up(follow_up("cache")).unwrap();
    let revise = |title: &str| {
        crate::graduation::revise_follow_up(&fx.app, &run.id, "f1", title.into(), "New.".into())
    };
    revise("cache two").unwrap();
    let accept = |read| decide_read(&fx, &run.id, "f1", FollowUpDecision::Accept, Some(read));
    assert_eq!(accept(0).unwrap_err(), "follow_up_changed");
    let waits = &fx.reload(&run.id).follow_ups[0];
    assert_eq!((waits.state, waits.task_id.is_none()), (FollowUpState::Proposed, true));
    let done = accept(1).unwrap();
    assert_eq!(done.follow_ups[0].state, FollowUpState::Accepted);
    assert_eq!(revise("cache three").unwrap_err(), "follow_up_decided");
}

// RNF-FR-QDWK, RNF-FR-YTJE, RNF-FR-VCXB, DRS-FR-MUWV: a note in either state
// gives one task with the text of the note as its prompt, which follows the
// run; the note is acknowledged; each refusal makes no task.
#[test]
fn a_note_gives_one_task_that_follows_its_run() {
    let fx = Fixture::new();
    let mut run = working_run(&fx);
    let text = "\n  The cache has no limit.  \n\n- It grows with each run.";
    // The first note was acknowledged long ago, so a new instant shows.
    let earlier = "2020-01-01T00:00:00Z";
    run.agent_notes = vec![AgentNote {
        id: "n1".into(),
        level: AgentNoteLevel::Info,
        text: text.into(),
        turn_kind: "work".into(),
        pass: 1,
        at: earlier.into(),
        state: AgentNoteState::Acknowledged,
        acknowledged_at: Some(earlier.into()),
        task_id: None,
        task_feature_id: None,
    }];
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    assert_eq!(desk(&fx, &run).notify(NoteLevel::Warning, text.into()).unwrap(), "n2");
    let shares = crate::synthesis_store::tests::ShareLog::install(&fx.app);
    let root = project_root(&fx);
    let before = crate::tasks::list_tasks_impl(&root).tasks.len();
    for (index, id) in ["n1", "n2"].into_iter().enumerate() {
        let note = create_note_task(&fx, &run.id, id).expect(id).agent_notes[index].clone();
        assert_eq!(note.state, AgentNoteState::Acknowledged, "{id}");
        assert!(note.acknowledged_at.is_some(), "{id}");
        assert!(note.task_feature_id.is_none(), "{id}: no Factory item");
        let task_id = note.task_id.clone().expect(id);
        assert_eq!(shares.take(), [task_id.as_str()], "{id}");
        let record = crate::tasks::task_record(&root, &task_id).expect(id);
        assert_eq!(record.name, "The cache has no limit.", "{id}");
        assert_eq!(record.follows_run_id.as_deref(), Some(run.id.as_str()), "{id}");
        let prompt = record.prompt_path.clone().expect("a prompt");
        let contents = crate::tasks::load_task_file_impl(&root, &task_id, &prompt).expect(id);
        assert_eq!(contents.body, text, "{id}");
        assert_eq!(fx.reload(&run.id).agent_notes[index], note, "{id}");
    }
    let stored = fx.reload(&run.id).agent_notes[0].clone();
    assert_eq!(stored.acknowledged_at.as_deref(), Some(earlier), "the instant is kept");
    let wire = serde_json::to_value(&stored).unwrap();
    assert_eq!(wire["draftId"].as_str(), stored.task_id.as_deref());
    for (run_id, id, refusal) in [
        (run.id.as_str(), "n1", "note_has_task"),
        (run.id.as_str(), "n9", "unknown_note"),
        ("no-run", "n1", "run_not_found"),
    ] {
        assert_eq!(create_note_task(&fx, run_id, id).unwrap_err(), refusal);
    }
    assert_eq!(crate::tasks::list_tasks_impl(&root).tasks.len(), before + 2);
}

// RNF-FR-QDWK, RNF-FR-VCXB: each request for a note while the first one makes
// its task is refused, and makes nothing; the note records the feature.
#[test]
fn a_request_during_the_creation_makes_no_task() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    desk(&fx, &run).notify(NoteLevel::Info, "A risk.".into()).unwrap();
    let done = crate::graduation::run_notes::create_note_task_impl(
        &fx.app,
        &run.id,
        "n1",
        |_| {
            // Two, because a refusal must not let go of the claim of the first.
            for attempt in ["second", "third"] {
                let refused = create_note_task(&fx, &run.id, "n1").unwrap_err();
                assert_eq!(refused, "note_has_task", "{attempt}");
            }
            Ok(made("d1"))
        },
        |_| panic!("the note records its task"),
    )
    .expect("made");
    let note = &done.agent_notes[0];
    assert_eq!(note.task_id.as_deref(), Some("d1"));
    assert_eq!(note.task_feature_id.as_deref(), Some("PAY-3"));
    assert!(crate::tasks::list_tasks_impl(&project_root(&fx)).tasks.is_empty());
}

// RNF-FR-QDWK, RNF-FR-VCXB: a task that the note cannot record is taken back,
// once, and the request is refused.
#[test]
fn a_task_that_the_note_cannot_record_is_taken_back() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    desk(&fx, &run).notify(NoteLevel::Info, "A risk.".into()).unwrap();
    let taken_back = std::cell::RefCell::new(Vec::new());
    let refused = crate::graduation::run_notes::create_note_task_impl(
        &fx.app,
        &run.id,
        "n1",
        |_| {
            // The run store holds no run now, so the note cannot be written.
            std::fs::remove_dir_all(fx.store.path().join("g")).expect("removed");
            Ok(made("d1"))
        },
        |made| taken_back.borrow_mut().push(made.task_id.clone()),
    );
    assert!(refused.is_err());
    assert_eq!(*taken_back.borrow(), ["d1"]);
}

// RNF-FR-LKPZ: the name of the task of a note.
#[test]
fn the_task_of_a_note_is_named_from_its_first_line_with_text() {
    let limit = "a".repeat(80);
    let words = format!("{} tail", "b".repeat(76));
    let wide = "\u{6f22}".repeat(80);
    for (name, text, expected) in [
        ("one line", "Fix the cache.", "Fix the cache."),
        ("empty lines and spaces first", "\r\n  \n  Fix it. \r\nMore.", "Fix it."),
        ("at the limit", limit.as_str(), limit.as_str()),
        ("over the limit, no space", &format!("{limit}a"), limit.as_str()),
        ("over the limit, cut at a space", words.as_str(), &"b".repeat(76)),
        ("over 200 bytes, cut at a character", wide.as_str(), &"\u{6f22}".repeat(66)),
        ("no text", " \n ", ""),
    ] {
        assert_eq!(crate::graduation::run_notes::note_task_name(text), expected, "{name}");
    }
}

// RNF-FR-BTXR: the three commands are accepted on a run that ended.
#[test]
fn the_commands_are_accepted_on_a_run_that_ended() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let desk = desk(&fx, &run);
    desk.notify(NoteLevel::Warning, "A risk.".into()).unwrap();
    desk.notify(NoteLevel::Info, "A task.".into()).unwrap();
    desk.propose_follow_up(follow_up("cache")).unwrap();
    let mut ended = fx.reload(&run.id);
    ended.state = GraduationRunState::Discarded;
    crate::graduation::save_run(&fx.app, &mut ended).expect("saved");
    let done = acknowledge(&fx, &run.id, "n1").expect("acknowledged");
    assert_eq!(done.agent_notes[0].state, AgentNoteState::Acknowledged);
    let done = create_note_task(&fx, &run.id, "n2").expect("a task");
    assert!(done.agent_notes[1].task_id.is_some());
    let done = decide(&fx, &run.id, "f1", FollowUpDecision::Dismiss).expect("dismissed");
    assert_eq!(done.follow_ups[0].state, FollowUpState::Dismissed);
    assert_eq!(fx.reload(&run.id).agent_notes[0].state, AgentNoteState::Acknowledged);
}

// RNF-FR-HEJN, GRD-FR-GGNZ: a stored run without the two lists reads two empty
// lists, and the lists reach the frontend in camelCase.
#[test]
fn a_run_without_the_lists_reads_them_empty() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let mut value = serde_json::to_value(fx.reload(&run.id)).unwrap();
    assert_eq!(value["agentNotes"], serde_json::json!([]));
    assert_eq!(value["followUps"], serde_json::json!([]));
    value.as_object_mut().unwrap().remove("agentNotes");
    value.as_object_mut().unwrap().remove("followUps");
    let back: GraduationRun = serde_json::from_value(value).unwrap();
    assert!(back.agent_notes.is_empty() && back.follow_ups.is_empty());
}

// RNF-FR-MGHE: a state change of a note stays when an older copy of the run,
// read before the change, is written after it.
#[test]
fn an_acknowledge_outlives_an_older_copy() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    desk(&fx, &run).notify(NoteLevel::Warning, "A risk.".into()).unwrap();
    let older_copy = fx.reload(&run.id);
    acknowledge(&fx, &run.id, "n1").expect("acknowledged");
    let mut stale = older_copy;
    crate::graduation::save_run(&fx.app, &mut stale).expect("saved");
    assert_eq!(fx.reload(&run.id).agent_notes[0].state, AgentNoteState::Acknowledged);
}

// RNF-FR-ALUP, RNF-FR-DWOT, RNF-FR-VCXB: a command whose task cannot be
// created is refused with the error of the task storage; the follow-up stays
// `proposed`, the note stays `new`, and a retry gives the same error.
#[test]
fn a_task_that_cannot_be_created_changes_nothing() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let desk = desk(&fx, &run);
    desk.propose_follow_up(follow_up("cache")).unwrap();
    desk.notify(NoteLevel::Warning, "A risk.".into()).unwrap();
    // A file where the tasks folder must be makes every task creation fail.
    let tasks = fx.root().join(".synthesis/drafts");
    let _ = std::fs::remove_dir_all(&tasks);
    std::fs::create_dir_all(tasks.parent().unwrap()).unwrap();
    std::fs::write(&tasks, "not a folder").unwrap();
    let first = decide(&fx, &run.id, "f1", FollowUpDecision::Accept).unwrap_err();
    assert_ne!(first, "follow_up_decided");
    let stored = fx.reload(&run.id);
    let entry = &stored.follow_ups[0];
    assert_eq!(entry.state, FollowUpState::Proposed);
    assert!(entry.decided_at.is_none() && entry.task_id.is_none());
    let again = decide(&fx, &run.id, "f1", FollowUpDecision::Accept).unwrap_err();
    assert_eq!(again, first, "the claim of the first decision was let go");
    for attempt in ["first", "again"] {
        assert_eq!(create_note_task(&fx, &run.id, "n1").unwrap_err(), first, "{attempt}");
    }
    let note = fx.reload(&run.id).agent_notes[0].clone();
    assert_eq!((note.state, note.task_id), (AgentNoteState::New, None));
}

// RNF-FR-MJFJ: a review desk records the turn kind `review` and the pass of
// the run.
#[test]
fn a_review_note_records_its_turn_kind_and_pass() {
    let fx = Fixture::new();
    let mut run = working_run(&fx);
    run.checkpoint.pass = 3;
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    let review = crate::graduation::live_escalation::GraduationAuthorDesk::new(
        &fx.app,
        &run,
        crate::graduation::live_turn::next_generation(),
        GraduationEscalationOrigin::Review,
        0,
    );
    review.notify(NoteLevel::Info, "A remark.".into()).unwrap();
    let note = fx.reload(&run.id).agent_notes[0].clone();
    assert_eq!((note.turn_kind.as_str(), note.pass), ("review", 3));
}
