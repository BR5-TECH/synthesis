use super::*;
use crate::conversation::commands::{drop_topic_impl, list_open_topics_impl};
use crate::conversation::labels::{comments_of, topic_of};
use crate::conversation::notices::TOPICS_CHANGED;
use crate::conversation::turn_topics::topics_for_turn;

fn world() -> World {
    World::new(Harness::new())
}

// TPL-FR-EUOU, TPL-FR-WSFI, TPL-FR-MQGE, TPL-FR-WILW, TPL-FR-IBZE, CMS-FR-FIVN:
// what each answer does to its label and to its topic. `One` and `Two` stand for
// the topics in the order in which they opened.
#[test]
fn each_answer_gets_its_topic_and_no_tag_is_stored() {
    let w = world();
    let refunds = r#"{"title":"Refunds","state":"open","waits_for":"The days"}"#;
    let later = "2026-01-02T23:00:00Z";
    let rows: [(&str, Participant, &str, String, Option<usize>); 9] = [
        ("before any tag", gerald(), "2026-01-01T09:00:00Z", "Hi.".into(), None),
        ("a title opens one", gerald(), "2026-01-01T09:01:00Z", tagged(refunds), Some(0)),
        ("no tag goes on", gerald(), "2026-01-01T13:00:59Z", "More.".into(), Some(0)),
        ("a bad tag goes on", gerald(), "2026-01-01T13:01:00Z", tagged("{oops"), Some(0)),
        ("another agent", agent("arch"), "2026-01-01T13:02:00Z", tagged(refunds), None),
        (
            "the same title is the same topic",
            gerald(),
            "2026-01-02T09:00:00Z",
            tagged(r#"{"title":"refunds","state":"decided","outcome":"60 days"}"#),
            Some(0),
        ),
        (
            "the title of a closed topic opens another one",
            gerald(),
            "2026-01-02T09:01:00Z",
            tagged(r#"{"title":"Refunds","state":"no_decision"}"#),
            Some(1),
        ),
        ("four hours later", gerald(), "2026-01-02T13:01:00Z", "Hm.".into(), None),
        (
            "an unknown id is no label",
            gerald(),
            "2026-01-02T23:01:00Z",
            tagged(r#"{"id":"tp-x","state":"open"}"#),
            None,
        ),
    ];
    for (at, (name, by, when, body, topic)) in rows.into_iter().enumerate() {
        let thread = w.say(&format!("c{at}"), &by, when, &body);
        let stored = thread.comments.last().unwrap();
        assert!(!stored.body.contains("topic>"), "{name}: {}", stored.body);
        let expected = topic.map(|at| w.topics()[at].id.clone());
        assert_eq!(stored.topic_id, expected, "{name}");
    }
    let topics = w.topics();
    assert_eq!(
        states(&topics),
        [("refunds", TopicState::Decided), ("Refunds", TopicState::NoDecision)]
    );
    let first = &topics[0];
    assert_eq!((first.waits_for.as_deref(), first.outcome.as_deref()), (None, Some("60 days")));
    assert_eq!((first.first_comment_id.as_str(), first.last_comment_id.as_str()), ("c1", "c5"));
    assert_eq!(first.last_at, "2026-01-02T09:00:00Z");

    // By its id a closed topic opens again, and the reason stays on it.
    let again = format!(
        r#"{{"id":"{}","state":"open","waits_for":"A date","raised_for":"The run needs it"}}"#,
        first.id
    );
    w.say("c9", &gerald(), later, &tagged(&again));
    let first = &w.topics()[0];
    assert_eq!((first.state, first.raised.len()), (TopicState::Open, 1));
    assert_eq!(first.title, "refunds");
}

// TPL-FR-KSGE, TPL-FR-POYV, CTL-FR-WHEW: an answer about one topic closes another
// one that the author decided. The answer is then the last comment of that topic,
// and the topic is reviewed. An unknown id changes nothing.
#[test]
fn an_answer_settles_the_other_topics_that_the_author_decided() {
    let w = world();
    w.say(
        "c0",
        &gerald(),
        "2026-01-01T09:00:00Z",
        &tagged(r#"{"title":"Receipts","state":"open","waits_for":"Who"}"#),
    );
    crate::conversation::notices::take(&w.id);
    let id = w.topics()[0].id.clone();
    let settles = format!(
        r#"{{"title":"Refund API","state":"open","settles":[{{"id":"{id}","outcome":"The buyer"}},{{"id":"tp-x","outcome":"No"}}]}}"#
    );
    w.say("c1", &gerald(), "2026-01-03T09:00:00Z", &tagged(&settles));
    let topics = w.topics();
    assert_eq!(
        states(&topics),
        [("Receipts", TopicState::Decided), ("Refund API", TopicState::Open)]
    );
    let first = &topics[0];
    assert_eq!((first.waits_for.as_deref(), first.outcome.as_deref()), (None, Some("The buyer")));
    assert_eq!(
        (first.last_comment_id.as_str(), first.last_at.as_str()),
        ("c1", "2026-01-03T09:00:00Z")
    );
    let closed: Vec<String> = crate::conversation::notices::take(&w.id)
        .into_iter()
        .filter_map(|notice| notice.closed)
        .collect();
    assert_eq!(closed, [id]);
}

// TPL-FR-APXU: a line that can not be read costs the others nothing.
#[test]
fn a_damaged_line_of_the_log_is_skipped() {
    let w = world();
    w.say("c1", &gerald(), "2026-01-01T09:00:00Z", &tagged(r#"{"title":"A","state":"open"}"#));
    let store = w.store();
    store.append_lines("comments/topics.jsonl", &["{\"v\":1,\"half".to_string()]).unwrap();
    w.say("c2", &gerald(), "2026-01-01T09:01:00Z", &tagged(r#"{"title":"B","state":"open"}"#));
    assert_eq!(states(&w.topics()), [("A", TopicState::Open), ("B", TopicState::Open)]);
}

// TPL-FR-FACI: a comment of the author has the topic of the answer after it, also
// where another agent spoke between the two.
#[test]
fn a_comment_of_the_author_has_the_topic_of_the_answer_that_follows() {
    let w = world();
    w.say("q1", &author(), "2026-01-01T09:00:00Z", "Refunds?");
    w.say("x1", &agent("arch"), "2026-01-01T09:01:00Z", "I think so.");
    w.say("a1", &gerald(), "2026-01-01T09:02:00Z", &tagged(r#"{"title":"A","state":"open"}"#));
    w.say("a2", &gerald(), "2026-01-01T09:03:00Z", &tagged(r#"{"title":"B","state":"open"}"#));
    let thread = w.say("q2", &author(), "2026-01-01T09:04:00Z", "And then?");
    let topics = w.topics();
    assert_eq!(topic_of(&thread, "q1"), Some(topics[0].id.clone()));
    assert_eq!(topic_of(&thread, "x1"), None);
    assert_eq!(topic_of(&thread, "q2"), None, "no answer yet");
    let of_first: Vec<&str> =
        comments_of(&thread, &topics[0].id).iter().map(|c| c.id.as_str()).collect();
    // The opening comment of the author stands before the same answer.
    assert_eq!(of_first[1..], ["q1", "a1"]);
}

pub(super) fn question_set(w: &World) -> comments::PendingQuestionSet {
    let option = |position: usize, value: &str| comments::QuestionOption {
        position,
        value: value.into(),
        description: None,
    };
    comments::PendingQuestionSet {
        set_id: "s1".into(),
        discussion_id: w.id.clone(),
        asked_by: gerald(),
        asked_at: "2026-01-01T10:00:00Z".into(),
        questions: vec![comments::PendingQuestion {
            position: 1,
            text: "How long?".into(),
            options: vec![option(1, "24 hours"), option(2, "60 days")],
        }],
        tool_calls: Vec::new(),
        advisors: None,
        topic_id: None,
    }
}

// TPL-FR-QHKG, TPL-FR-UYFW, TPL-FR-HMRZ, TPL-FR-TAVS, DCC-FR-PVGX: the drop of a
// topic, and the question set of the conversation, which goes with its own topic
// alone: the one that it was recorded with, else the newest open one.
#[test]
fn the_author_drops_an_open_topic() {
    for (name, dropped, recorded, set_stays) in [
        ("the newest", "B", None, false),
        ("an older one", "A", None, true),
        ("the one of the set", "A", Some("A"), false),
        ("a newer one", "B", Some("A"), true),
    ] {
        let w = world();
        w.say("c1", &gerald(), "2026-01-01T09:00:00Z", &tagged(r#"{"title":"A","state":"open"}"#));
        w.say("c2", &gerald(), "2026-01-01T09:01:00Z", &tagged(r#"{"title":"B","state":"open"}"#));
        let (root, store) = (w.h.root(), w.store());
        let topics = crate::conversation::topics::read(&store);
        let id_of = |title: &str| topics.iter().find(|t| t.title == title).unwrap().id.clone();
        let set =
            comments::PendingQuestionSet { topic_id: recorded.map(id_of), ..question_set(&w) };
        comments::reserve_question_set_record(&store, &root, &w.id, &set).unwrap();
        let heard = w.heard(TOPICS_CHANGED);
        let app = w.h.handle();
        let open = list_open_topics_impl(&app).unwrap();
        assert_eq!(states(&open), [("A", TopicState::Open), ("B", TopicState::Open)], "{name}");
        let id = open.iter().find(|t| t.title == dropped).unwrap().id.clone();

        let answer = drop_topic_impl(&app, &id).unwrap();
        assert_eq!((answer.state, answer.place), (TopicState::Dropped, None), "{name}");
        assert_eq!(list_open_topics_impl(&app).unwrap().len(), 1, "{name}");
        assert_eq!(*heard.lock().unwrap(), 1, "{name}");
        let entries = crate::conversation::decisions::read(&store);
        assert_eq!(entries.len(), 1, "{name}");
        assert_eq!(entries[0].topic_id.as_ref(), Some(&id), "{name}");
        let set = comments::read_question_set(&store, &root, &w.id);
        assert_eq!(set.is_some(), set_stays, "{name}");

        assert_eq!(drop_topic_impl(&app, &id).unwrap_err(), "topic_not_open", "{name}");
        assert_eq!(drop_topic_impl(&app, "tp-x").unwrap_err(), "unknown_topic", "{name}");
        w.h.close();
        assert_eq!(drop_topic_impl(&app, &id).unwrap_err(), "no_project_open", "{name}");
        assert_eq!(list_open_topics_impl(&app).unwrap_err(), "no_project_open", "{name}");
    }
}

// TPL-FR-UYFW, TPL-FR-PIBR, TPL-FR-IHPI: the Dashboard conversation gets the open
// topics of the project with their place, and what was settled in it. Another
// discussion gets its own. A resolved discussion and a file that is gone leave the
// list.
#[test]
fn a_turn_gets_the_topics_of_its_conversation() {
    let w = world();
    let (root, store) = (w.h.root(), w.store());
    w.say(
        "c1",
        &gerald(),
        "2026-01-01T09:00:00Z",
        &tagged(
            r#"{"title":"Refunds","state":"open","waits_for":"The days","raised_for":"A run"}"#,
        ),
    );
    w.say(
        "c2",
        &gerald(),
        "2026-01-01T09:01:00Z",
        &tagged(r#"{"title":"Name","state":"decided","outcome":"Vault"}"#),
    );
    let file = |name: &str| {
        w.h.write(name, "# Text");
        let target = DiscussionTarget::Artifact { artifact_id: name.into() };
        let at = "2026-01-01T09:02:00Z";
        let opened = comments::open_discussion_in(
            &store,
            &root,
            &target,
            None,
            "Hm?".into(),
            Vec::new(),
            Stamp { by: &author(), at },
        )
        .unwrap();
        comments::append_agent_comment_to(
            &store,
            opened.log_ref(),
            &opened.id,
            tagged(&format!(r#"{{"title":"In {name}","state":"open"}}"#)),
            &gerald(),
            at,
        )
        .unwrap()
    };
    let (hld, resolved) = (file("hld.md"), file("old.md"));
    file("gone.md");
    let at = "2026-01-01T09:03:00Z";
    comments::set_resolution_to(&store, resolved.log_ref(), &resolved.id, true, &author(), at)
        .unwrap();
    std::fs::remove_file(w.h.dir.path().join("gone.md")).unwrap();

    let ids: Vec<String> = w.topics().into_iter().map(|t| t.id).collect();
    let of = |discussion: &Discussion| w.roots(|roots| topics_for_turn(roots, discussion));
    let expected = [
        "Open topics of the project:".to_string(),
        format!(
            "- [{}] In hld.md - open, from 2026-01-01 to 2026-01-01, in hld.md (discussion {})",
            ids[2], hld.id
        ),
        format!("- [{}] Refunds - open, from 2026-01-01 to 2026-01-01", ids[0]),
        "  Waits for: The days".to_string(),
        "  Raised again on 2026-01-01: A run".to_string(),
        String::new(),
        "Settled in this conversation:".to_string(),
        format!("- [{}] Name - decided, from 2026-01-01 to 2026-01-01", ids[1]),
        "  Outcome: Vault".to_string(),
    ];
    assert_eq!(of(&w.conversation()), expected.join("\n"));
    let own = of(&hld);
    assert!(own.starts_with("Topics of this discussion:\n") && !own.contains("Refunds"), "{own}");
}

// TPL-FR-POYV: only the change from open to a closed state gives the comments of a
// topic to the review of the memory.
#[test]
fn a_topic_is_reviewed_when_it_closes() {
    let w = world();
    let rows = [
        (r#"{"title":"Refunds","state":"open"}"#, false),
        (r#"{"title":"Refunds","state":"no_decision"}"#, true),
        // A new topic that is closed from the start was never tracked.
        (r#"{"title":"Name","state":"decided"}"#, false),
        (r#"{"title":"Days","state":"open"}"#, false),
        (r#"{"title":"Days","state":"decided","outcome":"60"}"#, true),
    ];
    for (at, (tag, closes)) in rows.into_iter().enumerate() {
        w.say(&format!("c{at}"), &gerald(), "2026-01-01T09:00:00Z", &tagged(tag));
        let closed = crate::conversation::notices::take(&w.id)
            .into_iter()
            .filter_map(|notice| notice.closed)
            .count();
        assert_eq!(closed, usize::from(closes), "{tag}");
    }
}

// TPL-FR-PIBR: a turn gets at most 20 open and 8 settled topics, the newest first.
#[test]
fn a_turn_gets_the_newest_topics() {
    let w = world();
    for n in 0..21 {
        let tag = format!(r#"{{"title":"Open {n:02}","state":"open"}}"#);
        w.say(&format!("o{n}"), &gerald(), &format!("2026-01-01T09:{n:02}:00Z"), &tagged(&tag));
    }
    for n in 0..9 {
        let tag = format!(r#"{{"title":"Settled {n}","state":"decided"}}"#);
        w.say(&format!("s{n}"), &gerald(), &format!("2026-01-01T10:0{n}:00Z"), &tagged(&tag));
    }
    let text = w.roots(|roots| topics_for_turn(roots, &w.conversation()));
    let shown = |word: &str| -> Vec<String> {
        let of = |line: &str| Some(line.split("] ").nth(1)?.split(" - ").next()?.to_string());
        text.lines().filter_map(of).filter(|title| title.starts_with(word)).collect()
    };
    let (open, settled) = (shown("Open"), shown("Settled"));
    assert_eq!((open.len(), open[0].as_str(), open[19].as_str()), (20, "Open 20", "Open 01"));
    assert_eq!((settled.len(), settled[0].as_str()), (8, "Settled 8"));
}
