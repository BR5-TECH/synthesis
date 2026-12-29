use super::*;
use crate::comments::DecisionCardItem;
use crate::conversation::commands::{list_decisions_impl, load_timeline_impl};
use crate::conversation::decisions::{answer_words, between, read, DecisionEntry};
use crate::conversation::notices::TIMELINE_CHANGED;
use crate::conversation::{
    record_author_decision, record_undo, Decided, DecisionKind, DecisionOutcome, DecisionSubject,
    Place,
};

fn world() -> World {
    World::new(crate::factory::orchestrator::tests_fake::flow_harness())
}

fn decide(w: &World, kind: DecisionKind, words: &str, place: Place) -> DecisionEntry {
    let decided = Decided::new(kind, DecisionSubject::file("docs/hld.md"), words, place);
    record_author_decision(&w.h.handle(), decided).expect("an entry")
}

// CTL-FR-YFYC, CTL-FR-AOWA, CTL-FR-JQRS, TPL-FR-OWUG, TPL-FR-TLWQ: a decision on a
// comment settles its topic, but not while the same comment or a later one of the
// topic holds a decision that waits.
#[test]
fn a_decision_settles_the_topic_when_nothing_else_of_it_waits() {
    let start = || Attachment::RunStartProposal { item_ids: vec!["t1".into()] };
    let card = |id: &str| DecisionCardItem { inbox_id: id.into(), title: id.into() };
    // The inbox of the project holds neither item, so an undecided card of an item
    // that left the inbox waits for nothing.
    let cards = || Attachment::DecisionCards { items: vec![card("i1"), card("i2")] };
    type Row = (&'static str, Vec<Attachment>, Option<Vec<Attachment>>, bool);
    let rows: [Row; 4] = [
        ("nothing else", vec![], None, true),
        ("cards that left the inbox", vec![cards()], None, true),
        ("the same comment", vec![start()], None, false),
        ("a later comment", vec![], Some(vec![start()]), false),
    ];
    for (name, here, later, settles) in rows {
        let w = world();
        let tag = tagged(r#"{"title":"Refunds","state":"open"}"#);
        w.show("c1", &gerald(), "2026-01-01T09:00:00Z", &tag, here);
        if let Some(later) = later {
            w.show("c2", &gerald(), "2026-01-01T09:01:00Z", "Also this.", later);
        }
        let heard = w.heard(TIMELINE_CHANGED);
        let entry = decide(
            &w,
            DecisionKind::Answer,
            "You answered: 60 days",
            Place { inbox_id: Some("i1".into()), ..Place::comment(&w.id, "c1") },
        );
        let topic = &w.topics()[0];
        assert_eq!(entry.topic_id.as_ref(), Some(&topic.id), "{name}");
        assert_eq!(read(&w.store()), [entry], "{name}");
        assert!(*heard.lock().unwrap() > 0, "{name}");
        if settles {
            assert_eq!(topic.state, TopicState::Decided, "{name}");
            assert_eq!(topic.outcome.as_deref(), Some("You answered: 60 days"), "{name}");
            continue;
        }
        assert_eq!(topic.state, TopicState::Open, "{name}");
        // The start is the decision that waited. It is made on another surface, so
        // the entry names no comment, and still settles the topic that asked.
        let elsewhere =
            Decided::new(DecisionKind::Start, DecisionSubject::project(), "You started T1", None)
                .asked_in(&w.id, "c1");
        let entry = record_author_decision(&w.h.handle(), elsewhere).unwrap();
        assert_eq!((entry.discussion_id, entry.comment_id), (None, None), "{name}");
        assert_eq!(w.topics()[0].state, TopicState::Decided, "{name}");
    }
}

// TPL-FR-TLWQ: a card whose item is in the inbox, and a question set of the topic,
// are decisions that wait.
#[test]
fn a_card_in_the_inbox_and_a_question_set_hold_a_topic_open() {
    use crate::factory::brief::ops::record_focus_proposal;
    use crate::project_settings::factory_settings::Focus;
    for name in ["a card", "a question set"] {
        let w = world();
        let app = w.h.handle();
        let mut shown = Vec::new();
        if name == "a card" {
            let focus = Focus { text: "Ship it".into(), item_ids: vec![] };
            record_focus_proposal(&app, &crate::logging::BUFFER, focus, "gerald", "x").unwrap();
            let effects = &crate::factory::orchestrator::effects::LiveEffects;
            let inbox =
                crate::factory::inbox::ops::list_impl(&app, &crate::logging::BUFFER, effects);
            let id = inbox.unwrap()[0].id.clone();
            let items = vec![DecisionCardItem { inbox_id: id, title: "Focus".into() }];
            shown.push(Attachment::DecisionCards { items });
        }
        let tag = tagged(r#"{"title":"Refunds","state":"open"}"#);
        w.show("c1", &gerald(), "2026-01-01T09:00:00Z", &tag, shown);
        if name == "a question set" {
            let topic_id = Some(w.topics()[0].id.clone());
            let set = comments::PendingQuestionSet { topic_id, ..super::topics::question_set(&w) };
            let (store, root) = (w.store(), w.h.root());
            comments::reserve_question_set_record(&store, &root, &w.id, &set).unwrap();
        }
        decide(&w, DecisionKind::Answer, "You answered: 60 days", Place::comment(&w.id, "c1"));
        assert_eq!(w.topics()[0].state, TopicState::Open, "{name}");
    }
}

// CTL-FR-AXKT: an undo names the newest decision that still stands, and one with
// nothing to take back writes no entry.
#[test]
fn an_undo_names_the_decision_that_it_takes_back() {
    let w = world();
    let app = w.h.handle();
    let undo = || record_undo(&app, DecisionKind::Edits, "docs/hld.md", "You took them back", None);
    assert_eq!(undo(), None);
    let first = decide(&w, DecisionKind::Edits, "You accepted 1 edit", Place::default());
    let second = decide(&w, DecisionKind::Edits, "You accepted 2 edits", Place::default());
    for undone in [second, first] {
        let entry = undo().expect("an entry");
        assert_eq!((entry.outcome, entry.undoes), (DecisionOutcome::Undone, Some(undone.id)));
    }
    assert_eq!(undo(), None);
}

// CTL-FR-WDIJ, CTL-FR-EMMK, CTL-FR-LZIM, CTL-FR-BRKM.
#[test]
fn entries_are_cut_listed_between_two_instants_and_never_fail_a_decision() {
    let words = answer_words(&["60\ndays", &"x".repeat(200)]);
    assert!(words.starts_with("You answered: 60 days; xxx") && words.ends_with('…'), "{words}");
    assert_eq!(words.chars().count(), "You answered: ".len() + 120);

    let w = world();
    let entry = decide(&w, DecisionKind::Resume, "You resumed new runs", Place::default());
    let at = |at: &str| DecisionEntry { at: at.into(), ..entry.clone() };
    let all =
        vec![at("2026-01-01T10:00:00Z"), at("2026-01-01T10:00:01Z"), at("2026-01-02T00:00:00Z")];
    for (name, from, to, count) in [
        ("both ends count", "2026-01-01T10:00:00.900Z", Some("2026-01-01T10:00:01.000Z"), 2),
        ("no end", "2026-01-01T10:00:01Z", None, 2),
        ("later", "2026-01-03T00:00:00Z", None, 0),
    ] {
        assert_eq!(between(all.clone(), from, to).len(), count, "{name}");
    }
    // CTL-FR-GRPW: the surface gets each entry with its group beside its own fields.
    let listed = list_decisions_impl(&w.h.handle(), "2026", None).unwrap();
    let wire = serde_json::to_value(&listed[0]).unwrap();
    assert_eq!(
        (&wire["words"], &wire["group"]["title"]),
        (&entry.words.clone().into(), &entry.subject.name.clone().into())
    );

    // CTL-FR-IXTQ: a mark gives its decisions to the surface.
    let days = serde_json::to_value(load_timeline_impl(&w.h.handle()).unwrap()).unwrap();
    let marks = days.as_array().unwrap().iter().flat_map(|d| d["marks"].as_array().unwrap());
    let made = marks.map(|m| &m["decisions"]).find(|d| !d.as_array().unwrap().is_empty()).unwrap();
    let (id, words) = (&entry.id, &entry.words);
    let expected =
        serde_json::json!([{ "entryId": id, "at": entry.at, "words": words, "commentId": null }]);
    assert_eq!(*made, expected);

    let app = w.h.handle();
    w.h.close();
    let late = Decided::new(DecisionKind::Resume, DecisionSubject::project(), "x", None);
    assert_eq!(record_author_decision(&app, late), None);
    assert_eq!(list_decisions_impl(&app, "2026", None).unwrap_err(), "no_project_open");
    assert_eq!(load_timeline_impl(&app).unwrap_err(), "no_project_open");
}

// CTL-FR-TTEN, ACI-FR-HRKN: each entry names the person of the project at that time, and a
// person who can not be told delays nothing.
#[test]
fn a_decision_names_the_person_who_made_it() {
    use crate::github_tokens::GithubTokenRecord;
    use tauri::Manager as _;
    let w = world();
    let app = w.h.handle();
    app.manage(crate::global_settings::GlobalSettingsStore::in_memory());
    let settings = app.state::<crate::global_settings::GlobalSettingsStore>();
    let token = |id: &str, number| GithubTokenRecord {
        id: id.into(),
        label: id.into(),
        account_login: Some("ann".into()),
        account_number: Some(number),
        ..Default::default()
    };
    let rows = [
        ("no token", vec![], Some("local")),
        ("one account", vec![token("a", 7)], Some("github.com/7")),
        ("nobody can tell which", vec![token("a", 7), token("b", 8)], None),
    ];
    for (name, tokens, id) in rows {
        settings.save_github_token_registry(tokens).unwrap();
        let entry = decide(&w, DecisionKind::Approve, "You approved T1", Place::default());
        assert_eq!(entry.by.as_ref().map(|by| by.id.as_str()), id, "{name}");
    }
    // ACI-FR-KLEG: no record of the log says who it was.
    let logs = crate::logging::BUFFER.query(&Default::default(), None, 5_000).unwrap().records;
    assert!(logs.iter().any(|record| record.message == "decision of the author recorded"));
    assert!(!serde_json::to_string(&logs).unwrap().contains("github.com/7"));
}

// CTL-FR-YLZL, DCC-FR-BFIX: a refusal keeps the reason of the author, and the agent of the
// card reads it on one line. With no reason, neither of them has one.
#[test]
fn a_refusal_keeps_the_reason_of_the_author() {
    let lead = crate::conversation::answering::DECIDED_LEAD;
    for (given, told) in [
        (
            Some("Done\nalready."),
            "- The author dismissed the follow-up Cache. The reason of the author: \"Done already.\"",
        ),
        (None, "- The author dismissed the follow-up Cache"),
    ] {
        let w = world();
        w.say("card", &gerald(), "2026-01-01T09:01:00Z", "This follow-up.");
        let place = Place {
            inbox_id: Some("follow_up:r1:f1".into()),
            reason: given.map(str::to_string),
            ..Place::comment(&w.id, "card")
        };
        let words = "You dismissed the follow-up Cache";
        let decided =
            Decided::new(DecisionKind::FollowUp, DecisionSubject::project(), words, place);
        let entry = record_author_decision(&w.h.handle(), decided.refused_if(true)).unwrap();
        assert_eq!(entry.reason.as_deref(), given);
        assert_eq!(read(&w.store()), [entry]);
        let thread = w.conversation();
        let line = &thread.comments.iter().find(|c| c.body.starts_with(lead)).unwrap().body;
        assert_eq!(*line, format!("{lead}\n\n{told}"));
    }
}

// CTL-FR-FCTC, CTL-FR-YLZL: the argument `decidedAt`, as each surface sends it.
#[test]
fn a_place_reads_each_part_that_a_surface_names() {
    let some = |text: &str| Some(text.to_string());
    for (sent, place) in [
        (
            serde_json::json!({ "reason": "Done." }),
            Place { reason: some("Done."), ..Place::default() },
        ),
        (
            serde_json::json!({ "inboxId": "i", "reason": "Done." }),
            Place { inbox_id: some("i"), reason: some("Done."), ..Place::default() },
        ),
        (serde_json::json!({ "discussionId": "d", "commentId": "c" }), Place::comment("d", "c")),
    ] {
        let context: crate::conversation::DecisionContext = serde_json::from_value(sent).unwrap();
        assert_eq!(Place::from(Some(context)), place);
    }
}
