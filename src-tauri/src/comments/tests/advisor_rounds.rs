//! The rounds of an `advisors` attachment, the tool list and the advisors a
//! question set keeps for its first question, and the tool list source of a
//! running turn (CMS-FR-KVDV, CMS-FR-WQNE, CMS-FR-TXRB, AGC-FR-YBJC).

use super::question_sets::{answer_for, set_for};
use super::*;

fn entry(handle: &str, title: Option<&str>) -> AdvisorEntry {
    AdvisorEntry {
        handle: handle.into(),
        title: title.map(str::to_string),
        state: "finished".into(),
        reason: None,
        points: vec!["a point".into()],
        questions: vec!["ask the author this".into()],
    }
}

fn saved(tool: &str) -> SavedToolCall {
    SavedToolCall { tool: tool.into(), key_input: None, state: SavedToolState::Done, advisor: None }
}

// CMS-FR-KVDV: a list stored before rounds existed reads as one round with no
// question, and an entry with no role reads with none.
#[test]
fn a_flat_list_reads_as_one_round_with_no_question() {
    let json =
        r#"{"kind":"advisors","advisors":[{"handle":"sec","state":"finished","points":["p"]}]}"#;
    let parsed: Attachment = serde_json::from_str(json).expect("parse");
    let Attachment::Advisors(list) = parsed else { panic!("an advisors attachment") };
    assert_eq!(list.rounds.len(), 1);
    assert_eq!(list.rounds[0].question, "");
    assert_eq!(list.rounds[0].advisors[0].handle, "sec");
    assert_eq!(list.rounds[0].advisors[0].title, None);
    let empty: Attachment = serde_json::from_str(r#"{"kind":"advisors","advisors":[]}"#).unwrap();
    assert_eq!(empty, Attachment::Advisors(AdvisorsList { rounds: Vec::new() }));
}

// CMS-FR-KVDV: rounds keep their order, their question, and each role through
// a write and a read, and a write never uses the flat form.
#[test]
fn rounds_survive_a_write_and_a_read_in_order() {
    let list = AdvisorsList {
        rounds: vec![
            AdvisorRound {
                question: "First?".into(),
                advisors: vec![entry("sec", Some("Security"))],
            },
            AdvisorRound { question: "Second?".into(), advisors: vec![entry("ops", None)] },
        ],
    };
    let json = serde_json::to_value(Attachment::Advisors(list.clone())).unwrap();
    assert_eq!(json["kind"], "advisors");
    assert!(json.get("advisors").is_none(), "{json}");
    assert_eq!(json["rounds"][0]["advisors"][0]["title"], "Security");
    assert!(json["rounds"][1]["advisors"][0].get("title").is_none(), "{json}");
    let back: Attachment = serde_json::from_value(json).unwrap();
    assert_eq!(back, Attachment::Advisors(list));
    // Where a line holds both forms, the rounds are what it says.
    let both = r#"{"kind":"advisors","rounds":[{"question":"Q","advisors":[]}],"advisors":[{"handle":"x","state":"skipped"}]}"#;
    let Attachment::Advisors(read) = serde_json::from_str(both).unwrap() else { panic!() };
    assert_eq!(read.rounds.len(), 1);
    assert_eq!(read.rounds[0].question, "Q");
}

// CMS-FR-WQNE: a record written without the tool list and the advisors reads,
// and a record with neither writes neither.
#[test]
fn a_set_record_without_the_new_fields_reads_and_writes_none() {
    let set = set_for("t1", "s1", &["first?"]);
    let json = serde_json::to_value(&set).unwrap();
    assert!(json.get("toolCalls").is_none() && json.get("advisors").is_none(), "{json}");
    let back: PendingQuestionSet = serde_json::from_value(json).unwrap();
    assert!(back.tool_calls.is_empty());
    assert_eq!(back.advisors, None);
}

// CMS-FR-TXRB, CMS-FR-WQNE: the submission writes the tool list and the
// advisors of the set on the first question comment, and on no other comment.
#[test]
fn a_submission_writes_the_tool_list_and_the_advisors_on_the_first_question_alone() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let draft_id = make_draft(&root, "Ontology");
    let thread = open_discussion(&root, &draft_id, "shall we?", "2026-09-10T11:00:00Z");
    let mut set = set_for(&thread.id, "s1", &["first?", "second?"]);
    set.tool_calls = vec![saved("read_file"), saved("ask_discussion_questions")];
    let advisors = Attachment::Advisors(AdvisorsList {
        rounds: vec![AdvisorRound { question: "Q?".into(), advisors: vec![entry("sec", None)] }],
    });
    set.advisors = Some(advisors.clone());
    reserve_question_set_record(&root, &root, &thread.id, &set).unwrap();

    let answers = vec![answer_for(1, 1, "one", None), answer_for(2, 2, "two", None)];
    let outcome =
        commit_question_answers(&root, &root, &thread.id, "s1", &answers, &human("raver119"))
            .unwrap();
    let comments = &outcome.submitted.discussion.comments[1..];
    assert_eq!(comments[0].id, "s1:01-1q");
    assert_eq!(comments[0].tool_calls, set.tool_calls);
    assert_eq!(comments[0].attachments, vec![advisors]);
    for later in &comments[1..] {
        assert!(later.tool_calls.is_empty(), "{}", later.id);
        assert!(later.attachments.is_empty(), "{}", later.id);
    }
}

// CMS-FR-TXRB: a set with no tool list and no advisors submits with neither.
#[test]
fn a_set_without_a_tool_list_submits_with_none() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let draft_id = make_draft(&root, "Ontology");
    let thread = open_discussion(&root, &draft_id, "shall we?", "2026-09-10T11:00:00Z");
    let set = set_for(&thread.id, "s2", &["first?"]);
    reserve_question_set_record(&root, &root, &thread.id, &set).unwrap();
    let outcome = commit_question_answers(
        &root,
        &root,
        &thread.id,
        "s2",
        &[answer_for(1, 1, "one", None)],
        &human("raver119"),
    )
    .unwrap();
    let question = &outcome.submitted.discussion.comments[1];
    assert!(question.tool_calls.is_empty());
    assert!(question.attachments.is_empty());
}

fn agent(id: &str) -> Participant {
    Participant::Agent { agent_id: id.into(), handle: id.into(), model: None, title: None }
}

fn source_of(tools: &'static [&'static str]) -> ToolListSource {
    std::sync::Arc::new(move || tools.iter().map(|t| saved(t)).collect())
}

// AGC-FR-YBJC: the source answers for its own agent and conversation alone. A
// later turn of the same agent there takes the place of the earlier one, and
// the end of the earlier turn leaves the later one.
#[test]
fn a_tool_list_source_answers_for_its_turn_alone() {
    let thread = "advisor-rounds-source-thread";
    set_turn_tool_source(thread, &agent("src-a"), "src-turn-1", source_of(&["one"]));
    assert_eq!(turn_tool_list(thread, &agent("src-a")), vec![saved("one")]);
    assert!(turn_tool_list(thread, &agent("src-b")).is_empty());
    assert!(turn_tool_list("another-thread", &agent("src-a")).is_empty());
    assert!(turn_tool_list(thread, &human("raver119")).is_empty());

    set_turn_tool_source(thread, &agent("src-a"), "src-turn-2", source_of(&["two"]));
    assert_eq!(turn_tool_list(thread, &agent("src-a")), vec![saved("two")]);
    clear_turn_tool_source("src-turn-1");
    assert_eq!(turn_tool_list(thread, &agent("src-a")), vec![saved("two")]);
    clear_turn_tool_source("src-turn-2");
    assert!(turn_tool_list(thread, &agent("src-a")).is_empty());
}

// AGC-FR-YBJC: an agent comment that a tool appends while the turn runs carries
// the list of that turn.
#[test]
fn an_agent_comment_appended_during_a_turn_carries_its_tool_list() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let draft_id = make_draft(&root, "Ontology");
    let thread = open_discussion(&root, &draft_id, "shall we?", "2026-09-10T11:00:00Z");
    let by = agent("src-c");
    set_turn_tool_source(&thread.id, &by, "src-turn-3", source_of(&["read_file"]));
    let target = ThreadRef::discussion(&draft_id);
    let folded = append_agent_comment_to(
        &root,
        target,
        &thread.id,
        "A question?".into(),
        &by,
        "2026-09-10T11:01:00Z",
    )
    .unwrap();
    clear_turn_tool_source("src-turn-3");
    assert_eq!(folded.comments.last().unwrap().tool_calls, vec![saved("read_file")]);
}
