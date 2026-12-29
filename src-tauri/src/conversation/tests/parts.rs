use super::*;
use crate::conversation::commands::{load_timeline_impl, read_page_impl};
use crate::conversation::decisions::DecisionEntry;
use crate::conversation::pages::{page, part_of};
use crate::conversation::timeline::{days, MarkKind, TimelineInputs, STARTED};
use crate::conversation::{DecisionKind, DecisionOutcome, DecisionSubject};

/// A conversation of `count` comments, one in each minute.
fn long(count: usize) -> Discussion {
    let w = World::new(Harness::new());
    let mut discussion = w.conversation();
    let first = discussion.comments.remove(0);
    discussion.comments = (0..count)
        .map(|at| comments::Comment {
            id: format!("c{at}"),
            created_at: crate::notes::format_rfc3339_utc(1_767_225_600 + 60 * at as i64),
            ..first.clone()
        })
        .collect();
    discussion
}

// CTL-FR-TXES.
#[test]
fn a_page_holds_the_comments_before_or_around_one_or_the_newest() {
    let discussion = long(10);
    for (name, before, around, limit, first, count, later) in [
        ("the newest", None, None, 3, "c7", 3, 0),
        ("before one", Some("c4"), None, 3, "c1", 3, 6),
        ("before the first ones", Some("c2"), None, 3, "c0", 2, 8),
        ("around one", None, Some("c5"), 4, "c3", 4, 3),
        ("around the first", None, Some("c0"), 4, "c0", 4, 6),
        ("around the last", None, Some("c9"), 4, "c6", 4, 0),
        ("more than there are", None, None, 900, "c0", 10, 0),
    ] {
        let page = page(&discussion, before, around, limit).unwrap();
        assert!(page.discussion.comments.is_empty(), "{name}");
        let shape = (page.comments[0].id.as_str(), page.comments.len(), page.later);
        assert_eq!(shape, (first, count, later), "{name}");
        assert_eq!(page.earlier + page.comments.len() + page.later, 10, "{name}");
    }
    assert_eq!(page(&long(450), None, None, 900).unwrap().comments.len(), 200);
    assert_eq!(page(&discussion, Some("x"), None, 3).unwrap_err(), "unknown_comment");
    let w = World::new(Harness::new());
    let refused = read_page_impl(&w.h.handle(), "x", None, None, 3).unwrap_err();
    assert_eq!(refused, "unknown_discussion");
}

// CMS-FR-YEQF: only the Dashboard conversation is served in part, and its part is
// not cut again.
#[test]
fn only_the_dashboard_conversation_is_served_in_part() {
    let mut discussion = long(130);
    let part = part_of(&discussion).into_owned();
    assert_eq!((part.earlier_comments, part.comments.len()), (Some(30), 100));
    assert_eq!(part.comments[0].id, "c30");
    assert_eq!(*part_of(&part), part);
    let wire = serde_json::to_value(&part).unwrap();
    assert_eq!(wire["earlierComments"], 30);
    discussion.target = DiscussionTarget::Map;
    assert_eq!(part_of(&discussion).comments.len(), 130);
}

// CTL-FR-XVQH, CTL-FR-WHEW, CTL-FR-AOVV, CTL-FR-FJVM, CTL-FR-AXKT: the marks of
// each kind, on their days.
#[test]
fn the_timeline_has_a_mark_for_each_decision_and_each_other_topic() {
    let mut discussion = long(3);
    for (comment, at) in discussion.comments.iter_mut().zip(["01", "02", "04"]) {
        comment.created_at = format!("2026-01-{at}T09:00:00Z");
    }
    let topic = |id: &str, state, day: &str, comment: &str| Topic {
        id: id.into(),
        title: format!("Topic {id}"),
        state,
        discussion_id: discussion.id.clone(),
        place: None,
        started_at: "2026-01-01T09:00:00Z".into(),
        last_at: format!("2026-01-{day}T10:00:00Z"),
        first_comment_id: "c0".into(),
        last_comment_id: comment.into(),
        waits_for: Some("A date".into()),
        outcome: None,
        raised: Vec::new(),
        target: DiscussionTarget::floor(),
    };
    let elsewhere =
        Topic { discussion_id: "other".into(), ..topic("e", TopicState::Open, "02", "c1") };
    let topics = [
        topic("a", TopicState::Decided, "01", "c0"),
        topic("b", TopicState::Open, "02", "c1"),
        topic("c", TopicState::Dropped, "02", "gone"),
        elsewhere,
        // A decision that the author made in words, in the thread of a document.
        Topic { discussion_id: "other".into(), ..topic("f", TopicState::Decided, "03", "x1") },
    ];
    let entry = |id: &str, day: &str, comment: Option<&str>, undoes: Option<&str>| DecisionEntry {
        id: id.into(),
        at: format!("2026-01-{day}T11:00:00Z"),
        kind: DecisionKind::Merge,
        outcome: if undoes.is_some() { DecisionOutcome::Undone } else { DecisionOutcome::Done },
        subject: DecisionSubject::project(),
        words: format!("Words {id}"),
        reason: None,
        by: None,
        inbox_id: None,
        discussion_id: comment.map(|_| discussion.id.clone()),
        comment_id: comment.map(str::to_string),
        topic_id: None,
        undoes: undoes.map(str::to_string),
    };
    let entries = [
        DecisionEntry { topic_id: Some("a".into()), ..entry("d1", "01", Some("c0"), None) },
        entry("d2", "03", Some("gone"), None),
        entry("d3", "03", None, None),
        entry("d4", "04", None, Some("d3")),
        DecisionEntry {
            kind: DecisionKind::Topic,
            topic_id: Some("c".into()),
            ..entry("d5", "04", None, None)
        },
    ];
    let mut inputs = TimelineInputs {
        conversation: Some(&discussion),
        older_conversation: false,
        topics: &topics,
        entries: &entries,
    };
    let date = |at: &str| at[..10].to_string();
    let lines = |inputs: &TimelineInputs<'_>| -> Vec<String> {
        let days = days(inputs, &date);
        let mark = |m: &crate::conversation::timeline::Mark| {
            let place = m.comment_id.as_deref().or(m.discussion_id.as_deref()).unwrap_or("-");
            format!("{:?} {} [{}] {place}", m.kind, m.title, m.detail)
        };
        days.iter()
            .map(|d| {
                let first = d.first_comment_id.as_deref().unwrap_or("-");
                let marks: Vec<String> = d.marks.iter().map(mark).collect();
                format!("{} {first}: {}", d.date, marks.join(", "))
            })
            .collect()
    };
    let all = lines(&inputs);
    assert_eq!(
        all,
        [
            "2026-01-01 c0: Talk The project started [] c0, Decided Words d1 [Topic a] c0",
            "2026-01-02 c1: Open Topic b [A date] c1, Talk Topic c [] -",
            "2026-01-03 -: Decided Topic f [] other, Decided Words d2 [] -",
            "2026-01-04 c2: ",
        ]
    );
    inputs.older_conversation = true;
    assert_eq!(lines(&inputs)[0], "2026-01-01 c0: Decided Words d1 [Topic a] c0");
    // DSH-FR-CCGI, TLN-FR-ZLQH: the opening line of the application is no message.
    let mut new = long(1);
    new.comments[0].author = Participant::synthesis();
    new.comments[0].body =
        crate::factory::discussions::opening_line(comments::FactorySurface::Floor, None);
    let inputs = TimelineInputs {
        conversation: Some(&new),
        older_conversation: false,
        topics: &[],
        entries: &[],
    };
    assert!(days(&inputs, &date).is_empty());
}

// CTL-FR-XVQH: the command reads the conversation, the topics, and the record of
// the open project.
#[test]
fn the_timeline_of_a_project_is_read_from_its_store() {
    let w = World::new(Harness::new());
    let tag = tagged(r#"{"title":"Refunds","state":"open"}"#);
    w.say("c1", &gerald(), "2026-01-05T12:00:00Z", &tag);
    let marks: Vec<(MarkKind, String)> = load_timeline_impl(&w.h.handle())
        .unwrap()
        .into_iter()
        .flat_map(|day| day.marks)
        .map(|mark| (mark.kind, mark.title))
        .collect();
    assert_eq!(marks, [(MarkKind::Talk, STARTED.into()), (MarkKind::Open, "Refunds".into())]);
}
