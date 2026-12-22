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

fn decide(
    fx: &Fixture,
    run_id: &str,
    id: &str,
    decision: FollowUpDecision,
) -> Result<GraduationRun, String> {
    crate::graduation::decide_follow_up(
        fx.app.clone(),
        run_id.to_string(),
        id.to_string(),
        decision,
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
// nothing; an accept creates a draft named for the title with the description
// as its prompt; a decided follow-up is refused; a run of no Factory item
// records no change request.
#[test]
fn a_follow_up_is_dismissed_or_accepted_as_a_draft() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let desk = desk(&fx, &run);
    desk.propose_follow_up(follow_up("cache")).unwrap();
    desk.propose_follow_up(follow_up("index")).unwrap();
    let shares = crate::synthesis_store::tests::ShareLog::install(&fx.app);
    let dismissed = decide(&fx, &run.id, "f1", FollowUpDecision::Dismiss).expect("dismissed");
    assert!(shares.take().is_empty());
    assert_eq!(dismissed.follow_ups[0].state, FollowUpState::Dismissed);
    assert!(dismissed.follow_ups[0].draft_id.is_none());
    assert!(dismissed.follow_ups[0].decided_at.is_some());

    let accepted = decide(&fx, &run.id, "f2", FollowUpDecision::Accept).expect("accepted");
    let entry = &accepted.follow_ups[1];
    assert_eq!(entry.state, FollowUpState::Accepted);
    assert!(entry.change_request_feature_id.is_none(), "no Factory item");
    let draft_id = entry.draft_id.clone().expect("a draft");
    // SBY-FR-XOMT: the accepted draft is shared.
    assert_eq!(shares.take(), [draft_id.as_str()]);
    let access = fx.app.state::<crate::fs::FsAccessState>().get().unwrap();
    let root = crate::fs::RootFs::new(fx.root(), access);
    let record = crate::drafts::draft_record(&root, &draft_id).expect("the draft");
    assert_eq!(record.name, "index");
    let prompt = record.prompt_path.clone().expect("a prompt");
    let contents = crate::drafts::load_draft_file_impl(&root, &draft_id, &prompt).expect("read");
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
}

// RNF-FR-BTXR: both commands are accepted on a run that ended.
#[test]
fn the_commands_are_accepted_on_a_run_that_ended() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let desk = desk(&fx, &run);
    desk.notify(NoteLevel::Warning, "A risk.".into()).unwrap();
    desk.propose_follow_up(follow_up("cache")).unwrap();
    let mut ended = fx.reload(&run.id);
    ended.state = GraduationRunState::Discarded;
    crate::graduation::save_run(&fx.app, &mut ended).expect("saved");
    let done = acknowledge(&fx, &run.id, "n1").expect("acknowledged");
    assert_eq!(done.agent_notes[0].state, AgentNoteState::Acknowledged);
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

// RNF-FR-ALUP, RNF-FR-DWOT: an accept whose draft cannot be created is
// refused with the error of the draft storage; the follow-up stays
// `proposed`, and a retry is no `follow_up_decided`.
#[test]
fn an_accept_whose_draft_cannot_be_created_changes_nothing() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    desk(&fx, &run).propose_follow_up(follow_up("cache")).unwrap();
    // A file where the drafts folder must be makes every draft creation fail.
    let drafts = fx.root().join(".synthesis/drafts");
    let _ = std::fs::remove_dir_all(&drafts);
    std::fs::create_dir_all(drafts.parent().unwrap()).unwrap();
    std::fs::write(&drafts, "not a folder").unwrap();
    let first = decide(&fx, &run.id, "f1", FollowUpDecision::Accept).unwrap_err();
    assert_ne!(first, "follow_up_decided");
    let stored = fx.reload(&run.id);
    let entry = &stored.follow_ups[0];
    assert_eq!(entry.state, FollowUpState::Proposed);
    assert!(entry.decided_at.is_none() && entry.draft_id.is_none());
    let again = decide(&fx, &run.id, "f1", FollowUpDecision::Accept).unwrap_err();
    assert_eq!(again, first, "the claim of the first decision was let go");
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
