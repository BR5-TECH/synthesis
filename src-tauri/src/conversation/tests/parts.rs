use super::*;
use crate::conversation::commands::{load_timeline_impl, read_page_impl};
use crate::conversation::decisions::DecisionEntry;
use crate::conversation::groups::{group_of, OnlyTasks};
use crate::conversation::pages::{page, part_of};
use crate::conversation::timeline::{days, Mark, MarkKind, TimelineDay, TimelineInputs, STARTED};
use crate::conversation::topics::{append, Talk, TopicChange, TopicLine};
use crate::conversation::{DecisionKind, DecisionOutcome, DecisionSubject, SubjectKind};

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

// CTL-FR-XVQH, CTL-FR-WHEW, CTL-FR-KKAR, CTL-FR-JHAU, CTL-FR-SRAM, CTL-FR-ERCZ,
// CTL-FR-MSRB, CTL-FR-IXTQ, CTL-FR-FJVM, CTL-FR-AOVV, CTL-FR-AXKT: one mark for
// each subject of a day on which it was discussed.
#[test]
fn the_timeline_has_one_mark_for_each_subject_of_a_day() {
    let mut floor = long(9);
    // Each answer of the agent with its topic. A comment of the author has the topic
    // of the answer that follows it.
    for (comment, (by, at, topic)) in floor.comments.iter_mut().zip([
        (author(), "01T09:00", None),
        (gerald(), "01T09:01", Some("a")),
        (author(), "02T08:00", None),
        (gerald(), "02T08:01", Some("a")),
        (gerald(), "02T09:00", Some("night")),
        (gerald(), "02T10:00", Some("asks")),
        (author(), "04T09:00", None),
        (gerald(), "04T09:01", Some("vault")),
        // With no answer, so with no topic.
        (author(), "06T09:00", None),
    ]) {
        comment.author = by;
        comment.created_at = format!("2026-01-{at}:00Z");
        comment.topic_id = topic.map(str::to_string);
    }
    let task = |id: &str| DiscussionTarget::Task { task_id: id.into() };
    let batch: DiscussionTarget =
        serde_json::from_value(serde_json::json!({ "kind": "factory", "surface": "batch" }))
            .unwrap();
    let file = DiscussionTarget::Artifact { artifact_id: "docs/refunds.md".into() };
    let change = DiscussionTarget::Change { stream_id: "s".into(), change: "add-sso".into() };
    use TopicState::{Decided, Dropped, NoDecision, Open};
    // The comments of a thread stand in the log of the topics alone.
    let topic = |id: &str, title: &str, state, target: &DiscussionTarget, said: &[(&str, &str)]| {
        let discussion = |at: &str| match target.is_floor() && !at.ends_with("other") {
            true => floor.id.clone(),
            // A discussion can have several topics.
            false if *target == batch => "thread-batch".to_string(),
            false => format!("thread-{id}"),
        };
        let talks: Vec<Talk> = said
            .iter()
            .map(|(at, comment)| Talk {
                at: format!("2026-01-{}:00Z", &at[..8]),
                discussion_id: discussion(at),
                comment_id: comment.to_string(),
            })
            .collect();
        let (first, last) = (talks[0].clone(), talks[talks.len() - 1].clone());
        Topic {
            id: id.into(),
            title: title.into(),
            state,
            discussion_id: discussion(""),
            place: None,
            started_at: first.at,
            last_at: last.at,
            first_comment_id: first.comment_id,
            last_comment_id: last.comment_id,
            waits_for: (state == Open).then(|| format!("Wait {id}")),
            outcome: (state == Decided).then(|| format!("End {id}")),
            raised: Vec::new(),
            target: target.clone(),
            talks,
        }
    };
    let here = DiscussionTarget::floor();
    let topics = [
        // On two days, and open on the last one alone.
        topic("a", "Refunds", Open, &here, &[("01T09:01", "c1"), ("02T08:01", "c3")]),
        // The agent alone wrote about them: a report, and a question.
        topic("night", "Card form merged", NoDecision, &here, &[("02T09:00", "c4")]),
        topic("asks", "Retry", Open, &here, &[("02T10:00", "c5")]),
        // Another one with this title, which an answer in another discussion settles.
        topic("again", "refunds", NoDecision, &here, &[("02T07:00 other", "x0")]),
        // The author decided it in words, in an answer about another topic.
        topic("words", "Receipts", Decided, &here, &[("04T09:01", "c7")]),
        // The agent alone again, in a comment that is gone.
        topic("gone", "Lost", Dropped, &here, &[("04T11:00", "gone")]),
        // The Dashboard and two threads talk about one task.
        topic("vault", "card vault", Decided, &here, &[("04T09:01", "c7"), ("04T10:00", "gone")]),
        topic("t2", "Retry of it", Open, &task("one"), &[("03T10:00", "x3")]),
        topic("t1", "Key", Decided, &task("one"), &[("03T09:00", "x1"), ("04T12:00", "x2")]),
        // A task that only its own tab talks about, a file, and a change.
        topic("t3", "Columns", NoDecision, &task("three"), &[("03T14:00", "x8")]),
        topic("f", "Error codes", NoDecision, &file, &[("03T11:00", "x4")]),
        topic("ch", "Sign-in", NoDecision, &change, &[("03T15:00", "x9")]),
        // A task that is gone, and a discussion with no name of its own.
        topic("g1", "Old name", NoDecision, &task("two"), &[("03T12:00", "x5")]),
        topic("b", "Limits", Decided, &batch, &[("03T13:00", "x6")]),
        topic("b2", "Order", NoDecision, &batch, &[("03T13:30", "x7")]),
    ];
    let entry = |id: &str, at: &str, kind, name: &str, topic: Option<&str>| DecisionEntry {
        id: id.into(),
        at: format!("2026-01-{at}:00Z"),
        kind,
        outcome: DecisionOutcome::Done,
        subject: DecisionSubject::new(SubjectKind::Run, id, name),
        words: format!("Words {id}"),
        reason: None,
        by: None,
        inbox_id: None,
        discussion_id: None,
        comment_id: None,
        topic_id: topic.map(str::to_string),
        undoes: None,
    };
    use DecisionKind::{Merge, Topic as Drop};
    let entries = [
        entry("of a topic", "01T11:00", Merge, "x", Some("a")),
        entry("of an open topic", "02T11:00", Merge, "x", Some("a")),
        entry("of the topic with the name", "03T11:00", Merge, "Card Vault", None),
        entry("of the task, by its name", "03T14:30", Merge, "export", None),
        DecisionEntry {
            subject: DecisionSubject::file("docs/refunds.md"),
            ..entry("of the file", "03T11:20", DecisionKind::Edits, "", None)
        },
        entry("of a topic of the task", "03T11:30", Merge, "x", Some("t2")),
        entry("with no talk about it", "03T14:00", Merge, "Something else", None),
        entry("on a day with no talk", "05T11:00", Merge, "x", Some("a")),
        entry("a dropped topic", "03T15:00", Drop, "x", Some("g1")),
        entry("taken back", "03T16:00", Merge, "x", Some("g1")),
        DecisionEntry {
            outcome: DecisionOutcome::Undone,
            undoes: Some("taken back".into()),
            ..entry("the undo", "03T17:00", Merge, "x", Some("g1"))
        },
    ];
    // `t2` is open, but nobody can decide it any more.
    let open = ["a", "asks"].map(str::to_string).into();
    let names = [("one", "Card vault"), ("three", "Export")]
        .map(|(id, name)| (id.to_string(), name.to_string()))
        .into();
    let mut inputs = TimelineInputs {
        conversation: Some(&floor),
        older_conversation: false,
        topics: &topics,
        open: &open,
        task_names: &names,
        entries: &entries,
        only_tasks: &OnlyTasks::default(),
    };
    let date = |at: &str| at[..10].to_string();
    let lines = |inputs: &TimelineInputs<'_>| -> Vec<String> {
        let line = |m: &Mark| {
            assert_eq!(m.comment_id.as_ref(), m.comment_ids.first());
            let place = match &m.discussion_id {
                Some(id) => id.clone(),
                None => m.comment_ids.join("+"),
            };
            let topics: Vec<&str> = m.topics.iter().map(|t| t.id.as_str()).collect();
            let (hour, count) = (&m.at[11..16], m.decision_count);
            format!(
                "  {hour} {:?} {} [{}] {} ({place}) {count}",
                m.kind,
                m.title,
                m.detail,
                topics.join("+")
            )
        };
        let day = |d: &TimelineDay| {
            let first = d.first_comment_id.as_deref().unwrap_or("-");
            let mut all = vec![format!("{} {first}", d.date)];
            all.extend(d.marks.iter().map(line));
            all
        };
        days(inputs, &date).iter().flat_map(day).collect()
    };
    let all = lines(&inputs);
    assert_eq!(
        all,
        [
            "2026-01-01 c0",
            "  09:00 Talk The project started []  (c0) 0",
            "  09:00 Decided Refunds [] a (c0+c1) 1",
            "2026-01-02 c2",
            "  07:00 Open refunds [Wait a] again+a (c2+c3) 1",
            "  10:00 Open Retry [Wait asks] asks (c5) 0",
            "2026-01-03 -",
            "  09:00 Decided Card vault [] t1+t2 (thread-t1) 2",
            "  11:00 Decided refunds.md [] f (thread-f) 1",
            "  12:00 Talk Old name [] g1 (thread-g1) 0",
            "  13:00 Decided Order [] b+b2 (thread-batch) 0",
            "  14:00 Decided Export [] t3 (thread-t3) 1",
            "  15:00 Talk add-sso [] ch (thread-ch) 0",
            "2026-01-04 c6",
            "  09:00 Decided Card vault [End t1] vault+t1 (c6+c7) 0",
            "  09:01 Decided Receipts [End words] words (c7) 0",
            "2026-01-06 c8",
        ]
    );
    inputs.older_conversation = true;
    assert_eq!(lines(&inputs)[1], "  09:00 Decided Refunds [] a (c0+c1) 1");
    // DSH-FR-CCGI, TLN-FR-ZLQH: the opening line of the application is no message.
    let mut new = long(1);
    new.comments[0].author = Participant::synthesis();
    new.comments[0].body =
        crate::factory::discussions::opening_line(comments::FactorySurface::Floor, None);
    let inputs = TimelineInputs { conversation: Some(&new), topics: &[], ..inputs };
    assert!(days(&inputs, &date).is_empty());
}

// CTL-FR-GRPW, CTL-FR-NUFE, CTL-FR-CYOA: the subject that a decision belongs to.
#[test]
fn a_decision_belongs_to_its_topic_or_to_its_work() {
    let plan: crate::flow_validation::model::FlowDocument =
        serde_json::from_value(serde_json::json!({ "version": 1, "edges": [], "items": [
            { "id": "f1", "kind": "feature", "name": "Model lists" },
            { "id": "t1", "kind": "task", "name": "Refresh the lists", "parentId": "f1" },
            { "id": "f2", "kind": "feature", "name": "Refunds" },
            { "id": "t2", "kind": "task", "name": "In parts", "parentId": "f2" },
            { "id": "t3", "kind": "task", "name": "In full", "parentId": "f2" },
        ]}))
        .unwrap();
    let topic = |id: &str, title: &str| Topic {
        id: id.into(),
        title: title.into(),
        state: TopicState::Open,
        discussion_id: "d".into(),
        place: None,
        started_at: String::new(),
        last_at: String::new(),
        first_comment_id: String::new(),
        last_comment_id: String::new(),
        waits_for: None,
        outcome: None,
        raised: Vec::new(),
        target: DiscussionTarget::floor(),
        talks: Vec::new(),
    };
    let topics = [topic("a", "Card vault"), topic("b", "Another subject")];
    let of_task = [topic("a", "refresh the lists")];
    let none = OnlyTasks::default();
    let tasks = OnlyTasks::of(&plan);
    use SubjectKind::{File, Item, Project, Run};
    for (name, kind, reference, subject, own, topics, tasks, expected) in [
        (
            "its own topic",
            Item,
            "x",
            "Card vault",
            Some("b"),
            &topics[..],
            &tasks,
            "topic:b Another subject",
        ),
        (
            "a topic that is gone",
            Run,
            "g1",
            "Vault",
            Some("z"),
            &topics,
            &tasks,
            "work:vault Vault",
        ),
        (
            "the topic with its title",
            Run,
            "g1",
            "card vault",
            None,
            &topics,
            &tasks,
            "topic:a Card vault",
        ),
        ("a run", Run, "g1", "In parts", None, &topics, &tasks, "work:in parts In parts"),
        (
            "another run of the task",
            Run,
            "g2",
            "In parts",
            None,
            &topics,
            &tasks,
            "work:in parts In parts",
        ),
        ("the task", Item, "t2", "In parts", None, &topics, &tasks, "work:in parts In parts"),
        (
            "a feature with one task",
            Item,
            "f1",
            "Model lists",
            None,
            &topics,
            &tasks,
            "work:refresh the lists Refresh the lists",
        ),
        (
            "the topic of that task",
            Item,
            "f1",
            "Model lists",
            None,
            &of_task,
            &tasks,
            "topic:a refresh the lists",
        ),
        (
            "a feature with two tasks",
            Item,
            "f2",
            "Refunds",
            None,
            &topics,
            &tasks,
            "work:refunds Refunds",
        ),
        (
            "no plan to read",
            Item,
            "f1",
            "Model lists",
            None,
            &topics,
            &none,
            "work:model lists Model lists",
        ),
        (
            "a feature that had no id",
            Item,
            "",
            "model lists",
            None,
            &topics,
            &tasks,
            "work:refresh the lists Refresh the lists",
        ),
        // Two decisions about the project share no subject.
        ("the project", Project, "", "the project", None, &topics, &tasks, "entry:e Words"),
        ("a file", File, "docs/a.md", "a.md", None, &topics, &tasks, "file:docs/a.md a.md"),
    ] {
        let reference = Some(reference.to_string()).filter(|id| !id.is_empty());
        let entry = DecisionEntry {
            id: "e".into(),
            at: String::new(),
            kind: DecisionKind::Merge,
            outcome: DecisionOutcome::Done,
            subject: DecisionSubject { kind, reference, name: subject.into() },
            words: "Words".into(),
            reason: None,
            by: None,
            inbox_id: None,
            discussion_id: None,
            comment_id: None,
            topic_id: own.map(str::to_string),
            undoes: None,
        };
        let group = group_of(&entry, topics, tasks);
        assert_eq!(format!("{} {}", group.key, group.title), expected, "{name}");
    }
}

// CTL-FR-XVQH, CTL-FR-KKAR, CTL-FR-IXTQ, CTL-FR-ERCZ: the command reads the
// conversation, the topics, the names of the tasks, the topics that still wait, and
// the record of the decisions.
#[test]
fn the_timeline_of_a_project_is_read_from_its_store() {
    let w = World::new(Harness::new());
    let tag = tagged(r#"{"title":"Refunds","state":"open","waits_for":"A date"}"#);
    w.say("c1", &gerald(), "2026-01-01T08:10:00Z", &tag);
    let sequence = crate::tasks::TaskSequence {
        set_id: "s".into(),
        position: 1,
        total: 1,
        original_task_id: "o".into(),
        original_name: "Original".into(),
    };
    let task =
        crate::tasks::create_task_with_prompt(&w.h.root(), "Card vault", "", "Do it.", sequence)
            .unwrap()
            .task;
    let change = TopicChange::Tagged {
        discussion_id: "thread".into(),
        comment_id: "x1".into(),
        target: DiscussionTarget::Task { task_id: task.id.clone() },
        title: Some("The key".into()),
        // The discussion of this topic is gone, so nobody can decide it.
        state: TopicState::Open,
        waits_for: None,
        outcome: None,
        raised_for: None,
    };
    append(&w.store(), &TopicLine::new("tp-key", "2026-01-01T08:20:00Z", change)).unwrap();
    let merged = serde_json::json!({
        "id": "dc-1", "at": "2026-01-01T08:30:00Z", "kind": "merge", "outcome": "done",
        "subject": { "kind": "run", "ref": "g-1", "name": "Card vault" }, "words": "You merged Card vault",
    });
    w.store().append_lines("comments/decisions.jsonl", &[merged.to_string()]).unwrap();
    let days = load_timeline_impl(&w.h.handle()).unwrap();
    let refunds = w.topics()[0].id.clone();
    let wire = serde_json::to_value(&days[0].marks).unwrap();
    assert_eq!((days.len(), &wire[0]["title"]), (1, &STARTED.into()));
    let first = &w.conversation().comments[0].id;
    assert_eq!(
        wire[1],
        serde_json::json!({
            "key": "title:refunds", "kind": "open", "title": "Refunds", "detail": "A date",
            "at": "2026-01-01T08:00:00Z", "commentId": first, "commentIds": [first, "c1"],
            "discussionId": null, "topics": [{ "id": refunds, "title": "Refunds" }], "decisionCount": 0,
        })
    );
    let key = &days[0].marks[2];
    assert_eq!(
        (key.key.clone(), key.kind, key.title.as_str(), key.discussion_id.as_deref()),
        (format!("task:{}", task.id), MarkKind::Decided, "Card vault", Some("thread"))
    );
    assert_eq!(key.decision_count, 1);
}
