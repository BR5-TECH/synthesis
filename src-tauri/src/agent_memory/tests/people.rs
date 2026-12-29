//! Who stands behind an entry: its people, its writer, and its checks
//! (MEM-FR-VPLM to MEM-FR-LXRF).

use super::*;

fn ann() -> Actor {
    person("ann", "github.com/1")
}

fn ben() -> Actor {
    person("ben", "github.com/2")
}

fn said_by(actor: Actor, at: &str) -> Person {
    Person { actor, at: at.into(), comment_id: Some("c9".into()), decision_id: None }
}

/// The writer of a turn that answers a comment of ann.
fn turn() -> Writer {
    let gerald = Actor::agent(&me(), "Gerald", Some("sonnet"));
    agent().by(Some(gerald)).heard(vec![said_by(ann(), "2026-02-01T00:00:00Z")])
}

fn names(entry: &MemoryEntry) -> Vec<&str> {
    entry.more.people.iter().map(|person| person.actor.name.as_str()).collect()
}

fn basis(kind: BasisKind, reference: &str, words: &str) -> Basis {
    Basis { kind, reference: reference.into(), words: words.into() }
}

fn added(done: MemoryResult<Remembered>) -> MemoryEntry {
    match done.unwrap() {
        Remembered::Added(entry) => entry,
        other => panic!("{other:?}"),
    }
}

// MEM-FR-VPLM, MEM-FR-WSUU, MEM-FR-DIZR, MEM-FR-YEJF: a turn names the person of the
// comment, or of the basis that it gives, and a document names nobody.
#[test]
fn an_entry_of_a_turn_names_whose_words_it_rests_on() {
    let w = world();
    let words = "ann wrote this before";
    w.evidence.0.lock().unwrap().push(format!("AuthorWords d1 {words}"));
    w.evidence.0.lock().unwrap().push("Decision dc-1".into());
    let sources = vec![Source { kind: SourceKind::Url, reference: "https://example.com/a".into() }];
    let earlier = basis(BasisKind::AuthorWords, "d1", words);
    let decision = basis(BasisKind::Decision, "dc-1", "");
    let from_page = |kind| Draft { sources: sources.clone(), ..draft(kind, "", "") };
    let by_ben = || turn().heard(vec![said_by(ben(), "2026-02-01T00:00:00Z")]);
    let rows = [
        ("the comment", draft(Kind::Decision, "", ""), by_ben(), vec!["ben"], (Some("c9"), None)),
        (
            "an earlier comment",
            draft(Kind::Preference, "", ""),
            by_ben().because(None, Some(earlier)),
            vec!["ann"],
            (Some("c1"), None),
        ),
        (
            "a decision",
            draft(Kind::Decision, "", ""),
            by_ben().because(None, Some(decision)),
            vec!["ann"],
            (Some("c1"), Some("dc-1")),
        ),
        ("a page", from_page(Kind::Fact), by_ben(), vec![], (None, None)),
        ("what the agent found out", draft(Kind::Fact, "", ""), by_ben(), vec![], (None, None)),
        (
            "a fact that somebody told",
            draft(Kind::Fact, "", ""),
            by_ben().because(None, Some(basis(BasisKind::AuthorWords, "d1", words))),
            vec!["ann"],
            (Some("c1"), None),
        ),
        (
            "a rule with a page",
            from_page(Kind::Practice),
            by_ben(),
            vec!["ben"],
            (Some("c9"), None),
        ),
    ];
    for (at, (name, of, writer, people, place)) in rows.into_iter().enumerate() {
        let of = Draft { title: format!("Subject{at}"), body: format!("Word{at}"), ..of };
        let entry = added(w.memory.remember(Scope::Project, of, &[], &[], &writer));
        assert_eq!(names(&entry), people, "{name}");
        let person = entry.more.people.first();
        let found = (
            person.and_then(|p| p.comment_id.as_deref()),
            person.and_then(|p| p.decision_id.as_deref()),
        );
        assert_eq!(found, place, "{name}");
        let by = entry.more.writer.as_ref().and_then(|writer| writer.actor.clone()).unwrap();
        assert_eq!(
            (by.id.as_str(), by.model.as_deref()),
            (me().as_str(), Some("sonnet")),
            "{name}"
        );
        assert_eq!(entry.more.trust(), Trust::None, "{name}: a decision is no check");
    }
    let false_basis = turn().because(None, Some(basis(BasisKind::Decision, "dc-9", "")));
    let refused =
        w.memory.remember(Scope::Project, draft(Kind::Decision, "X", "Y"), &[], &[], &false_basis);
    assert_eq!(refused.unwrap_err().code(), "memory_no_evidence");
}

// MEM-FR-NRTW, MEM-FR-XSWB: a new text for the decision of ann, while ben talks, says whose words
// it rests on. A person who says an entry again is one of its people.
#[test]
fn a_replacement_never_names_the_one_who_happens_to_talk() {
    let words = "ben changes it to weekly";
    let entries = || Some(basis(BasisKind::Entries, "", ""));
    let said = || Some(basis(BasisKind::AuthorWords, "d1", words));
    let by = |who: Actor| agent().heard(vec![said_by(who, "2026-02-01T00:00:00Z")]);
    for (name, kind, writer, people) in [
        ("ben talks", Kind::Decision, by(ben()), Err("memory_no_evidence")),
        ("ann talks", Kind::Decision, by(ann()), Ok(vec!["ann"])),
        (
            "ann still carries it",
            Kind::Decision,
            by(ben()).because(None, entries()),
            Ok(vec!["ann"]),
        ),
        ("words that change it", Kind::Decision, by(ben()).because(None, said()), Ok(vec!["ann"])),
        ("a fact names nobody", Kind::Fact, by(ben()), Ok(vec![])),
    ] {
        let w = world();
        w.evidence.0.lock().unwrap().push(format!("AuthorWords d1 {words}"));
        let old = draft(Kind::Decision, "Release day", "Monday");
        let old = added(w.memory.remember(Scope::Project, old, &[], &[], &turn()));
        let new = draft(kind, "Release day", "Tuesday");
        let done = w.memory.remember(Scope::Project, new, &[old.id], &[], &writer);
        let found = done.as_ref().map_err(|error| error.code()).map(|done| match done {
            Remembered::Added(entry) => names(entry),
            other => panic!("{name}: {other:?}"),
        });
        assert_eq!(found, people, "{name}");
    }
    let w = world();
    let same = || draft(Kind::Decision, "Release day", "Monday");
    let alone = by(ann()).because(None, entries());
    let refused = w.memory.remember(Scope::Project, same(), &[], &[], &alone);
    assert_eq!(refused.unwrap_err().code(), "memory_no_evidence", "it replaces nothing");
    w.memory.remember(Scope::Project, same(), &[], &[], &agent()).unwrap();
    for who in [ann(), ben()] {
        let again = w.memory.remember(Scope::Project, same(), &[], &[], &by(who)).unwrap();
        assert!(matches!(again, Remembered::Already(_)));
    }
    assert_eq!(names(&w.memory.list(Scope::Project, None, None).unwrap()[0].entry), ["ann", "ben"]);
}

// MEM-FR-NEAS: a merge keeps the people of what it replaces, each one time.
#[test]
fn a_merge_keeps_the_people_of_each_entry() {
    let w = world();
    let mut ids = Vec::new();
    for (body, by, at) in [
        ("Give short answers", ann(), "2026-02-01T00:00:00Z"),
        ("Answers have one option", ben(), "2026-02-02T00:00:00Z"),
        ("Short answers please", ann(), "2026-02-03T00:00:00Z"),
    ] {
        let of = draft(Kind::Preference, "Short answers", body);
        let writer = agent().heard(vec![said_by(by, at)]);
        ids.push(added(w.memory.remember(Scope::Project, of, &[], &ids, &writer)).id);
    }
    let merge = Writer::dream("n1", Arc::default())
        .because(Some("One subject.".into()), Some(basis(BasisKind::Entries, "", "")));
    let of = draft(Kind::Preference, "Short answers", "Give short answers with one option");
    let entry = added(w.memory.remember(Scope::Project, of, &ids, &[], &merge));
    assert_eq!(names(&entry), ["ann", "ben"]);
    assert_eq!(entry.more.people[0].at, "2026-02-03T00:00:00Z", "the newest words");
}

// MEM-FR-KEQC, MEM-FR-UNID, MEM-FR-LLOI, MEM-FR-LXRF, MEM-FR-DIZR.
#[test]
fn a_check_counts_for_the_text_that_it_was_made_for() {
    let w = world();
    let by_ann = || Writer::author().by(Some(ann()));
    let entry = added(w.memory.remember(
        Scope::Project,
        draft(Kind::Fact, "Vault", "It runs in one region"),
        &[],
        &[],
        &turn(),
    ));
    let trust = || w.memory.list(Scope::Project, None, None).unwrap()[0].trust;
    let read = || w.project.get(&me(), &entry.id).unwrap().unwrap();
    assert_eq!(trust(), Trust::None);
    assert_eq!(read().confirmed_at, read().more.writer.unwrap().at);

    w.pass(1);
    w.memory.confirm(&entry.id, None, &turn()).unwrap();
    assert_eq!(trust(), Trust::Agent);
    w.pass(1);
    w.memory.confirm(&entry.id, None, &by_ann()).unwrap();
    w.pass(1);
    w.memory.confirm(&entry.id, None, &turn()).unwrap();
    assert_eq!(trust(), Trust::Person, "a later check of an agent takes nothing away");
    assert_eq!(read().more.checks.len(), 2, "one check for each actor");
    assert_eq!(read().confirmed_at, read().more.checks[1].at);

    // Gerald writes a new text, and nobody checked that one.
    w.pass(1);
    let body = |text: &str| Revision { body: Some(text.into()), ..Revision::default() };
    w.memory.revise(&entry.id, body("It runs in two regions"), &turn()).unwrap();
    assert_eq!(trust(), Trust::None);
    assert_eq!(read().more.checks.len(), 2, "the earlier checks stay as history");
    assert_eq!(read().confirmed_at, read().more.writer.unwrap().at);

    // A change of another part is no new text.
    w.pass(1);
    let written = read().more.writer;
    let tags = Revision { tags: Some(vec!["vault".into()]), ..Revision::default() };
    w.memory.revise(&entry.id, tags, &turn()).unwrap();
    assert_eq!(read().more.writer, written);

    // A person who writes is the writer, and knows what stands there.
    w.pass(1);
    w.memory.revise(&entry.id, body("It runs in three regions"), &by_ann()).unwrap();
    assert_eq!(trust(), Trust::Person);
    assert!(read().more.writer.unwrap().actor.unwrap().is_same(&ann()));

    // MEM-FR-LLOI: a claim of a file never counts.
    let mut claimed = read();
    claimed.more.checks =
        vec![Check { actor: Actor { claimed: true, ..ann() }, at: "2999-01-01T00:00:00Z".into() }];
    assert_eq!(claimed.more.trust(), Trust::None);
}

// MEM-FR-WZXS, MEM-FR-PIPK, MEM-FR-ONYW, MEM-FR-ZHQI.
#[test]
fn a_check_date_marks_an_entry_until_somebody_confirms_it() {
    let w = world();
    let day = |days: i64| {
        crate::notes::format_rfc3339_utc(w.now.load(Ordering::SeqCst) + days * DAY)[..10]
            .to_string()
    };
    let of = Draft { check_at: Some(day(2)), ..draft(Kind::Fact, "Prices", "They change") };
    let entry = added(w.memory.remember(Scope::Project, of, &[], &[], &turn()));
    let due = || {
        let list = w.memory.list(Scope::Project, None, None).unwrap();
        (list[0].check_due, list[0].entry.status)
    };
    assert_eq!(due(), (false, Status::Active));
    w.pass(2);
    assert_eq!(due(), (true, Status::Active), "it is recalled still");
    w.memory.confirm(&entry.id, Some(day(5)), &turn()).unwrap();
    assert!(!due().0);
    w.pass(5);
    assert!(due().0);
    w.memory.confirm(&entry.id, None, &turn()).unwrap();
    w.pass(300);
    assert!(!due().0, "no date is set");

    let tags = |tags: &[&str]| Draft {
        tags: tags.iter().map(|tag| tag.to_string()).collect(),
        ..draft(Kind::Fact, "T", "B")
    };
    let page = |address: &str| Draft {
        sources: vec![Source { kind: SourceKind::Url, reference: address.into() }],
        ..draft(Kind::Fact, "T", "B")
    };
    for (name, of) in [
        ("six tags", tags(&["a", "b", "c", "d", "e", "f"])),
        ("an empty tag", tags(&[" "])),
        ("a long tag", tags(&[&"t".repeat(41)])),
        ("a bad date", Draft { check_at: Some("soon".into()), ..draft(Kind::Fact, "T", "B") }),
        ("no web page", page("file:///etc/passwd")),
        ("a password in the address", page("https://ann:secret@example.com/")),
        ("a long address", page(&format!("https://example.com/{}", "a".repeat(2000)))),
    ] {
        let refused = w.memory.remember(Scope::Project, of, &[], &[], &turn());
        assert_eq!(refused.unwrap_err().code(), "memory_invalid", "{name}");
    }
}

// MEM-FR-HKGQ, ACI-FR-BKOI: each change names who made it, and a local person is shown as
// the present one.
#[test]
fn each_event_names_its_actor() {
    let w = world();
    let events = |id: &str| w.project.events(&me(), EventsOf::Entry(id)).unwrap();
    let entry = added(w.memory.remember(
        Scope::Project,
        draft(Kind::Fact, "Vault", "One region"),
        &[],
        &[],
        &turn(),
    ));
    w.memory.retire(&entry.id, RetireReason::Wrong, &Writer::author().by(Some(ann()))).unwrap();
    let last = events(&entry.id).pop().unwrap();
    w.memory.undo(&last.id, Some(ben())).unwrap();
    w.memory.retire(&entry.id, RetireReason::Wrong, &Writer::author()).unwrap();
    let events = events(&entry.id);
    let by: Vec<_> =
        events.iter().map(|e| e.actor.as_ref().map(|actor| actor.name.as_str())).collect();
    assert_eq!(by, [Some("Gerald"), Some("ann"), Some("ben"), None]);

    let local = person("Me", "local");
    // The same person from before and after the GitHub connection is one name.
    let at = |day: u8| format!("2026-02-{day:02}T00:00:00Z");
    let more = More {
        people: vec![said_by(local.clone(), &at(1)), said_by(ann(), &at(2))],
        checks: vec![Check { actor: ann(), at: at(4) }, Check { actor: local, at: at(3) }],
        ..More::default()
    };
    let shown = more.shown_to(Some(&ann()));
    assert_eq!(shown.people, [said_by(ann(), &at(2))]);
    assert_eq!(shown.checks, [Check { actor: ann(), at: at(4) }]);
}
