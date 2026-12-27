//! What one turn of the default agent presents again in the next one
//! (`AGC-agent-conversations.md` AGC-FR-FRAZ, AGC-FR-JUZQ, AGC-FR-NHKW, AGC-FR-ALCD;
//! `ERP-exchange-replay.md` ERP-FR-IVGL, ERP-FR-SOOU, ERP-FR-AYVR).

use super::speech_turns::{end, gated, speak_to};
use super::*;
use crate::agent_memory::core::{Remembered, Writer};
use crate::agent_memory::model::{Draft, Kind, Scope};
use crate::agent_memory::{memory_identity, memory_of, MemoryHost, StoreChoice};
use crate::comments::{FactorySurface, Stamp, ThreadRef};
use crate::conversation::topics::{self, TopicChange, TopicLine, TopicState};

const FLOOR: DiscussionTarget =
    DiscussionTarget::Factory { surface: FactorySurface::Floor, subject: None };

fn with_memory(h: Harness) -> (Harness, tempfile::TempDir) {
    let author = tempfile::TempDir::new().unwrap();
    h.app.manage(MemoryHost::for_test(StoreChoice::InMemory, author.path()));
    h.app.manage(ReplayMemory::default());
    (h, author)
}

fn floor_thread(h: &Harness, body: &str) -> Discussion {
    crate::comments::open_discussion_unchecked(
        &h.root(),
        &FLOOR,
        None,
        body.into(),
        Vec::new(),
        &human("ada"),
        "2026-03-01T10:00:00Z",
    )
    .expect("a discussion")
}

fn floor_ref() -> ThreadRef<'static> {
    ThreadRef::factory_discussion(FactorySurface::Floor, None)
}

fn author_says(h: &Harness, thread: &Discussion, body: &str) -> Discussion {
    let stamp = Stamp { by: &human("ada"), at: &now_rfc3339() };
    let (body, root) = (body.to_string(), h.root());
    crate::comments::add_comment_to(
        &root,
        floor_ref(),
        &thread.id,
        body,
        Vec::new(),
        Vec::new(),
        stamp,
    )
    .expect("a comment")
}

/// A line that the application writes, as an event of the Factory does.
fn application_says(h: &Harness, thread: &Discussion, body: &str) -> Discussion {
    let by = Participant::synthesis();
    crate::comments::append_agent_comment_with(
        &h.root(),
        floor_ref(),
        &thread.id,
        crate::notes::new_note_id(),
        body.into(),
        Vec::new(),
        Stamp { by: &by, at: &now_rfc3339() },
    )
    .expect("a comment")
}

fn turn(h: &Harness, thread: &Discussion) {
    let trigger = &thread.comments.last().unwrap().id;
    let started = h.dispatch("Gerald", ConversationOrigin::of(thread), trigger).expect("dispatch");
    assert_eq!(wait_for_terminal(h, &started.id).state, AgentTurnState::Delivered);
    h.settle();
}

fn remember(h: &Harness, title: &str) {
    keep(h, Scope::Author, title);
}

/// Save an entry, and give its id.
fn keep(h: &Harness, scope: Scope, title: &str) -> String {
    let app = h.app.handle();
    let owner = memory_identity(app, agents::DEFAULT_AGENT_ID).expect("the owner");
    let draft = Draft {
        kind: Kind::Preference,
        title: title.into(),
        body: format!("What {title} says."),
        sources: Vec::new(),
        expires_at: None,
    };
    let saved = memory_of(app, &owner, Some(&OwnedRoots::new(h.root(), h.root())))
        .remember(scope, draft, &[], &[], &Writer::author())
        .expect("saved");
    match saved {
        Remembered::Added(entry) => entry.id,
        other => panic!("{other:?}"),
    }
}

/// The prefix of the call `at`, as the record of CVL-FR-MOTF compares it.
fn prefix(h: &Harness, at: usize) -> CallPrefix {
    CallPrefix::of(&h.seam.requests()[at].0, &h.seam.exchanges()[at])
}

fn reads_skills(id: &str) -> Result<ScriptedReply, &'static str> {
    Ok(ScriptedReply::calls("list_skills", serde_json::json!({})).with_call_ids(id))
}

// ERP-FR-IVGL, AGC-FR-FRAZ, MRT-FR-YTMG: the memory and the topics change between
// three turns of the Dashboard conversation, and an event starts the second one. Each
// turn still opens with all that the last call of the turn before it presented.
#[test]
fn a_turn_opens_with_what_the_turn_before_it_presented() {
    let topic = r#" <topic>{"title":"Refunds","state":"open","waits_for":"A limit"}</topic>"#;
    let (h, _author) = with_memory(
        Harness::scripted(vec![
            reads_skills("a-"),
            Ok(ScriptedReply::answer(format!("One. <spoken>One.</spoken>{topic}"))),
            reads_skills("b-"),
            Ok(ScriptedReply::answer("Two. <spoken>Two.</spoken>")),
            Ok(ScriptedReply::answer("Three. <spoken>Three.</spoken>")),
        ])
        .with_default_agent(),
    );
    h.mount();
    h.create_agent("arch", "");
    let thread = floor_thread(&h, "How do refunds work?");
    turn(&h, &thread);
    remember(&h, "Short answers");
    turn(&h, &application_says(&h, &thread, "An event of the Factory started this turn."));
    remember(&h, "Green buttons");
    turn(&h, &author_says(&h, &thread, "And the limit?"));

    for (last, first) in [(1, 2), (3, 4)] {
        assert_eq!(first_difference(&prefix(&h, last), &prefix(&h, first)), None, "{last}");
    }
    let requests = h.seam.requests();
    let live = |at: usize, tag: &str| section_of(&requests[at].0.input, tag).body.clone();
    assert!(!live(2, "memory").contains("Green") && live(4, "memory").contains("Green"));
    assert!(live(4, "topics").contains("Refunds"));
    assert!(live(4, "factory_context").contains("no source code"));
    let replayed = &requests[4].0.replay;
    assert_eq!(replayed.len(), 2);
    let durable = ["available_skills", TAG_DISCUSSION_HISTORY, TAG_CURRENT_COMMENT];
    let tags = |b: &ReplayBlock| b.opening.iter().map(|s| s.tag.clone()).collect::<Vec<_>>();
    assert!(replayed.iter().flat_map(tags).all(|tag| durable.contains(&tag.as_str())));
}

// ERP-FR-SOOU, ERP-FR-AYVR: a voice turn is replayed with the comment of its speech
// and with what it read, and a voice turn opens with the replay too. The words that
// arrived in parts are not in it.
#[test]
fn a_voice_turn_is_replayed_and_replays() {
    let (h, gate) = gated(vec![
        reads_skills("a-"),
        Ok(ScriptedReply::answer("Heard. <spoken>Heard.</spoken>")),
        Ok(ScriptedReply::answer("Too early. <spoken>Too early.</spoken>")),
        Ok(ScriptedReply::answer("Again. <spoken>Again.</spoken>")),
    ]);
    h.app.manage(ReplayMemory::default());
    let thread = floor_thread(&h, "Before the talk.");
    let origin = ConversationOrigin::of(&thread);
    let speak = |speech: &str, part: &str, whole: &str, calls: std::ops::Range<usize>| {
        let started = speak_to(&h, "arch", &origin, speech, part).expect("dispatch");
        gate.wait_entered(calls.start + 1);
        let said = author_says(&h, &thread, whole);
        end(&h, speech, Some(&said.comments.last().unwrap().id));
        for _ in calls {
            gate.release();
        }
        assert_eq!(wait_for_terminal(&h, &started.id).state, AgentTurnState::Delivered);
        h.settle();
    };
    speak("s1", "PART one", "The whole first speech.", 0..2);
    speak("s2", "PART two", "The whole second speech.", 2..4);

    let request = h.seam.requests().pop().unwrap().0;
    assert_eq!(request.replay.len(), 1, "the first voice turn is replayed");
    let block = &request.replay[0];
    let opening = render_sections(&block.opening);
    assert!(opening.contains("Before the talk.") && opening.contains("The whole first speech."));
    assert_eq!(block.rounds.len(), 2, "the call and its result: {:?}", block.rounds);
    let replayed = format!("{:?}", h.seam.exchanges().pop().unwrap());
    assert!(!replayed.contains("PART one") && replayed.contains("PART two"), "{replayed}");
}

// AGC-FR-JUZQ, AGC-FR-NHKW, AGC-FR-ALCD: the history of the Dashboard conversation has
// its own bound, and a digest of the topics that it dropped. The digest stays the same
// while the start of the history does, also where an old topic changes.
#[test]
fn a_long_dashboard_conversation_keeps_a_digest_of_what_it_drops() {
    let (h, _author) = with_memory(
        Harness::scripted(vec![
            Ok(ScriptedReply::answer("One. <spoken>One.</spoken>")),
            Ok(ScriptedReply::answer("Two. <spoken>Two.</spoken>")),
        ])
        .with_default_agent(),
    );
    h.mount();
    h.create_agent("arch", "");
    let mut thread = floor_thread(&h, "The first words.");
    for at in 0..60 {
        thread = author_says(&h, &thread, &format!("Part {at}. {}", "word ".repeat(800)));
    }
    let settle = |id: &str, comment: usize, state: TopicState, outcome: &str| {
        let change = TopicChange::Tagged {
            discussion_id: thread.id.clone(),
            comment_id: thread.comments[comment].id.clone(),
            target: FLOOR,
            title: Some(format!("Subject {id}")),
            state,
            waits_for: None,
            outcome: Some(outcome.into()),
            raised_for: None,
        };
        topics::append(&h.root(), &TopicLine::new(id, "2026-03-02T10:00:00Z", change)).unwrap();
    };
    settle("old", 2, TopicState::Decided, "Blue");
    settle("open", 3, TopicState::Open, "");
    settle("late", 60, TopicState::Decided, "Green");
    turn(&h, &thread);
    settle("old", 2, TopicState::Decided, "Red");
    turn(&h, &author_says(&h, &thread, "And now?"));

    let requests = h.seam.requests();
    let first = section_of(&requests[0].0.input, TAG_DISCUSSION_HISTORY).body.clone();
    assert!(first.chars().count() <= 160_000, "{}", first.chars().count());
    assert!(first.contains("comments omitted") || first.contains("comments.]"));
    assert!(first.contains("Subject old (decided): Blue"));
    assert!(!first.contains("Subject open") && !first.contains("Subject late"));
    assert_eq!(first_difference(&prefix(&h, 0), &prefix(&h, 1)), None, "the digest stays");
}

// MEM-FR-GNEB, MRT-FR-YTMG: a turn that an event started has the tools that change
// memory and gets a write refused, until it takes a comment of the author.
#[test]
fn an_event_turn_can_save_only_after_the_author_speaks_in_it() {
    let saves = |title: &str, id: &str| {
        let entry = serde_json::json!({
            "scope": "author", "kind": "preference", "title": title, "body": "The words of it.",
        });
        Ok(ScriptedReply::calls("remember", entry).with_call_ids(id))
    };
    let (h, gate) = gated(vec![
        saves("Alone at night", "a-"),
        saves("Said by the author", "b-"),
        Ok(ScriptedReply::answer("Done. <spoken>Done.</spoken>")),
        Ok(ScriptedReply::answer("Done. <spoken>Done.</spoken>")),
    ]);
    let (h, _author) = with_memory(h.with_default_agent());
    let thread = floor_thread(&h, "Hello.");
    let event = application_says(&h, &thread, "An event of the Factory started this turn.");
    let origin = ConversationOrigin::of(&event);
    let started =
        h.dispatch("Gerald", origin.clone(), &event.comments[1].id).expect("the event turn");
    gate.wait_entered(1);
    gate.release();
    gate.wait_entered(2);
    let said = author_says(&h, &thread, "Remember this.");
    let taken = h.dispatch("Gerald", origin, &said.comments[2].id).expect("the comment");
    assert_eq!(taken.id, started.id, "the running turn takes the comment");
    (0..3).for_each(|_| gate.release());
    wait_for_terminal(&h, &started.id);
    h.settle();

    let app = h.app.handle();
    let owner = memory_identity(app, agents::DEFAULT_AGENT_ID).expect("the owner");
    let memory = memory_of(app, &owner, Some(&OwnedRoots::new(h.root(), h.root())));
    let kept = memory.list(Scope::Author, None, None).expect("the entries");
    let titles: Vec<&str> = kept.iter().map(|r| r.entry.title.as_str()).collect();
    assert_eq!(titles, ["Said by the author"]);
}

// MEM-FR-HFNG, MEM-FR-DFCS, TPL-FR-SFUZ, CMS-FR-FIVN: a short comment recalls the entry
// about the topic that it goes on with. The answer names the entry that it rests on,
// which the comment keeps and which is the last use of the entry.
#[test]
fn a_short_comment_recalls_the_subject_that_it_goes_on_with() {
    let (h, _author) = with_memory(Harness::scripted(Vec::new()).with_default_agent());
    h.mount();
    h.create_agent("arch", "");
    let limit = keep(&h, Scope::Project, "The refund has a limit");
    keep(&h, Scope::Project, "Green buttons");
    let tagged = |text: &str, used: &str| {
        let tag = format!(
            r#"<topic>{{"title":"Refunds","state":"open","waits_for":"A limit","used":[{used}]}}</topic>"#
        );
        Ok(ScriptedReply::answer(format!("{text} <spoken>{text}</spoken> {tag}")))
    };
    h.seam.push(tagged("Sixty days?", ""));
    h.seam.push(tagged("Done.", &format!("\"{limit}\"")));
    let thread = floor_thread(&h, "Hello there.");
    turn(&h, &thread);
    turn(&h, &author_says(&h, &thread, "OK, do it"));

    let requests = h.seam.requests();
    let first = &requests[0].0.input;
    assert!(!first.iter().any(|s| s.tag == "memory"), "nothing belongs to a greeting");
    let given = section_of(&requests[1].0.input, "memory").body.clone();
    assert!(given.contains(&limit) && !given.contains("Green"), "{given}");
    let held = crate::comments::locate_discussion_of(&h.root(), &FLOOR, &thread.id).unwrap();
    let used: Vec<_> = held.comments.iter().map(|c| c.facts.used_memory.clone()).collect();
    assert_eq!(used, [vec![], vec![], vec![], vec![limit]]);
}

/// The turns of a talk in the Dashboard conversation that do not open with all that the
/// turn before them presented. Each second turn reads a skill, and an event of the
/// application comes in after each tenth. `answer` is the characters of each answer.
fn turns_that_start_again(turns: usize, answer: usize) -> Vec<usize> {
    let mut script = Vec::new();
    // The first and the last call of each turn.
    let mut calls = Vec::new();
    for at in 0..turns {
        let first = script.len();
        if at % 2 == 0 {
            script.push(reads_skills(&format!("t{at}-")));
        }
        let text = format!("A{at} {}<spoken>Yes.</spoken>", "word ".repeat(answer / 5));
        script.push(Ok(ScriptedReply::answer(text)));
        calls.push((first, script.len() - 1));
    }
    let (h, _author) = with_memory(Harness::scripted(script).with_default_agent());
    h.mount();
    h.create_agent("arch", "");
    let thread = floor_thread(&h, "Question 0");
    turn(&h, &thread);
    for at in 1..turns {
        if at % 10 == 0 {
            application_says(&h, &thread, "An event with nothing to do.");
        }
        turn(&h, &author_says(&h, &thread, &format!("Question {at}")));
    }
    let (requests, exchanges) = (h.seam.requests(), h.seam.exchanges());
    let of = |at: usize| CallPrefix::of(&requests[at].0, &exchanges[at]);
    let again = |pair: &[(usize, usize)]| first_difference(&of(pair[0].1), &of(pair[1].0));
    let turns = calls.windows(2).enumerate();
    turns.filter_map(|(at, pair)| again(pair).map(|_| at + 2)).collect()
}

// ERP-FR-NCEH, ERP-FR-IVGL, ERP-FR-IICX: the number of turns alone never makes the
// request new, so the provider cache serves a long conversation. Only the bound of the
// history moves its start, and then not again for many turns.
#[test]
fn a_long_conversation_keeps_its_start() {
    assert_eq!(turns_that_start_again(30, 300), Vec::<usize>::new());
    // 40 answers of 8,000 characters are above the bound of 160,000.
    let moved = turns_that_start_again(40, 8_000);
    assert!(!moved.is_empty() && moved.len() <= 6, "{moved:?}");
    assert!(moved.windows(2).all(|pair| pair[1] - pair[0] >= 4), "{moved:?}");
}
