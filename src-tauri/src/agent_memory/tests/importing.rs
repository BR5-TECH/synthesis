//! The import of entries (MEM-FR-ZVCV to MEM-FR-IQFF).

use super::*;

fn incoming(id: &str, title: &str, body: &str) -> Incoming {
    let ann = person("ann", "github.com/1");
    let at = "2026-06-01T00:00:00Z".to_string();
    Incoming {
        key: format!("facts/{id}.md"),
        id: Some(id.into()),
        kind: Kind::Fact,
        title: title.into(),
        body: body.into(),
        sources: Vec::new(),
        discussion_id: None,
        expires_at: None,
        pinned: false,
        created_at: None,
        written: Written { actor: Some(ann.clone()), at: at.clone() },
        more: More { checks: vec![Check { actor: ann, at }], ..More::default() },
    }
}

fn choose(entries: &[Incoming], seen: &[Assessed]) -> Vec<Chosen> {
    let chosen = entries.iter().zip(seen).filter(|(_, seen)| seen.outcome.writes());
    chosen.map(|(e, seen)| Chosen { key: e.key.clone(), outcome: seen.outcome }).collect()
}

impl World {
    fn import(&self, entries: &[Incoming]) -> Imports {
        let seen = self.memory.check_import(Scope::Project, entries).unwrap();
        let ben = Some(person("ben", "github.com/2"));
        self.memory.import(Scope::Project, entries, &choose(entries, &seen), ben).unwrap()
    }
}

// MEM-FR-GPIU, MEM-FR-MCII, MEM-FR-OLNR, MEM-FR-ZVCV: the check says what the import does.
#[test]
fn each_entry_of_a_file_has_one_outcome() {
    let w = world();
    let vault = w.add("Card vault", "It runs in Frankfurt");
    let gone = w.add("Old rule", "No longer");
    w.memory.retire(&gone.id, RetireReason::Outdated, &agent()).unwrap();
    let after = "2099-01-01T00:00:00Z".to_string();
    let newer = Written { actor: None, at: after.clone() };
    let long = "b".repeat(1001);
    let secret = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
    let rows = [
        ("new", incoming("n1", "Refunds", "They use the ledger"), Outcome::New, None),
        ("similar", incoming("n2", "Card vault", "It has one region"), Outcome::Similar, None),
        (
            "same id and text",
            incoming(&vault.id, "Card vault", "It runs in Frankfurt"),
            Outcome::Unchanged,
            None,
        ),
        (
            "same text",
            incoming("n3", "Card vault", "It runs in Frankfurt"),
            Outcome::Unchanged,
            None,
        ),
        (
            "written at the same time",
            Incoming {
                written: Written { actor: None, at: vault.updated_at.clone() },
                ..incoming(&vault.id, "Card vault", "It runs in Rome")
            },
            Outcome::Older,
            None,
        ),
        ("older", incoming(&vault.id, "Card vault", "It runs in Paris"), Outcome::Older, None),
        (
            "newer",
            Incoming { written: newer, ..incoming(&vault.id, "Card vault", "It runs in Paris") },
            Outcome::Newer,
            None,
        ),
        (
            "forgotten here",
            incoming(&gone.id, "Old rule", "Now"),
            Outcome::Skipped,
            Some("not_active"),
        ),
        ("too long", incoming("n4", "Playbook", &long), Outcome::Skipped, Some("too_long")),
        ("a credential", incoming("n5", "Token", secret), Outcome::Skipped, Some("memory_secret")),
        ("no title", incoming("n6", "", "Text"), Outcome::Skipped, Some("memory_invalid")),
        (
            "ended",
            Incoming {
                expires_at: Some("2020-01-01T00:00:00Z".into()),
                ..incoming("n7", "Sale", "It is on")
            },
            Outcome::Skipped,
            Some("not_current"),
        ),
    ];
    let before = w.active();
    for (name, entry, outcome, reason) in rows {
        let seen = w.memory.check_import(Scope::Project, &[entry]).unwrap();
        assert_eq!((seen[0].outcome, seen[0].reason), (outcome, reason), "{name}");
    }
    assert_eq!(w.active(), before, "a check changes nothing");
    let seen = Incoming { kind: Kind::Observation, ..incoming("n8", "Restart", "It helped") };
    let seen = w.memory.check_import(Scope::Author, &[seen]).unwrap();
    assert_eq!(seen[0].reason, Some("wrong_scope"));
}

// MEM-FR-RNVR, MEM-FR-ZFNQ, MEM-FR-LLOI: the names of a file are its claims.
#[test]
fn an_imported_entry_says_who_brought_it_and_claims_the_rest() {
    let w = world();
    w.sources.0.lock().unwrap().insert("d-here".into(), Probe::Is(String::new()));
    let source = |kind, name: &str| KeptSource {
        source: Source { kind, reference: name.into() },
        fingerprint: Some("f".into()),
    };
    let entry = Incoming {
        sources: vec![
            source(SourceKind::Discussion, "d-gone"),
            source(SourceKind::Discussion, "d-here"),
            source(SourceKind::File, "a.md"),
        ],
        discussion_id: Some("d-gone".into()),
        ..incoming("n1", "Refunds", "They use the ledger")
    };
    let done = w.import(&[entry]);
    assert_eq!((done.added, done.updated, done.left_out), (1, 0, 0));
    let entry = w.project.get(&me(), "n1").unwrap().unwrap();
    let kept: Vec<_> = entry.sources.iter().map(|kept| kept.source.reference.as_str()).collect();
    assert_eq!(kept, ["d-here", "a.md"], "a file that is gone keeps its mark");
    assert_eq!(entry.discussion_id, None);
    let imported = entry.more.imported.clone().unwrap();
    assert_eq!((imported.by.unwrap().name.as_str(), &imported.import_id), ("ben", &done.import_id));
    assert!(entry.more.writer.as_ref().unwrap().actor.as_ref().unwrap().claimed);
    assert!(entry.more.checks[0].actor.claimed);
    // A check that is made here counts.
    let ann = Writer::author().by(Some(person("ann", "github.com/1")));
    assert_eq!(w.memory.confirm("n1", None, &ann).unwrap().more.trust(), Trust::Person);
}

// MEM-FR-ZVCV, MEM-FR-MCII, MEM-FR-ZZDG: an import writes only what the person saw, keeps a
// pin, and retires nothing.
#[test]
fn an_import_writes_what_was_selected_and_nothing_else() {
    let w = world();
    let vault = w.add("Card vault", "It runs in Frankfurt");
    w.memory.pin(&vault.id, true).unwrap();
    let newer = Incoming {
        written: Written { actor: None, at: "2099-01-01T00:00:00Z".into() },
        ..incoming(&vault.id, "Card vault", "It runs in Paris")
    };
    let twice = Incoming { key: "facts/other.md".into(), ..incoming("n1", "Payouts", "Weekly") };
    let newer_twice = Incoming { key: "facts/again.md".into(), ..newer.clone() };
    let entries = [newer, newer_twice, incoming("n1", "Refunds", "They use the ledger"), twice];
    let done = w.import(&entries);
    assert_eq!((done.added, done.updated, done.left_out), (1, 1, 2), "one id is one entry");
    assert_eq!(w.memory.undo_import(&done.import_id, None).unwrap().stayed, 0);
    let done = w.import(&entries);
    assert_eq!((done.added, done.updated), (1, 1));
    let changed = w.project.get(&me(), &vault.id).unwrap().unwrap();
    assert_eq!((changed.body.as_str(), changed.pinned), ("It runs in Paris", true));

    // The memory changed after the person saw the outcomes.
    let late = incoming("n2", "Invoices", "They are monthly");
    let seen = w.memory.check_import(Scope::Project, std::slice::from_ref(&late)).unwrap();
    w.add("Invoices", "They are monthly");
    let chosen = choose(std::slice::from_ref(&late), &seen);
    let done = w.memory.import(Scope::Project, &[late], &chosen, None).unwrap();
    assert_eq!((done.added, done.left_out), (0, 1));

    let full: Vec<_> =
        (0..MAX_ACTIVE).map(|i| entry(&format!("f{i}"), &format!("F{i}"), "x")).collect();
    let writes = full.into_iter().map(Write::put).collect();
    w.project.apply(&me(), &Batch { writes, events: Vec::new() }).unwrap();
    let seen =
        w.memory.check_import(Scope::Project, &[incoming("n9", "One more", "Entry")]).unwrap();
    assert_eq!(seen[0].reason, Some("memory_full"));
}

// MEM-FR-IQFF: all of it goes, but not what was changed later, and a dream can save it again.
#[test]
fn an_undo_of_an_import_takes_back_what_nobody_changed_later() {
    let w = world();
    let vault = w.add("Card vault", "It runs in Frankfurt");
    let newer = Incoming {
        written: Written { actor: None, at: "2099-01-01T00:00:00Z".into() },
        ..incoming(&vault.id, "Card vault", "It runs in Paris")
    };
    let entries = [
        incoming("n3", "Invoices", "Monthly"),
        newer,
        incoming("n1", "Refunds", "They use the ledger"),
        incoming("n2", "Payouts", "Weekly"),
    ];
    let done = w.import(&entries);
    let change = Revision { body: Some("Daily".into()), ..Revision::default() };
    w.memory.revise("n2", change, &Writer::author()).unwrap();
    let ann = Writer::author().by(Some(person("ann", "github.com/1")));
    w.memory.confirm("n3", None, &ann).unwrap();
    let undone = w.memory.undo_import(&done.import_id, None).unwrap();
    assert_eq!(undone, Undone { undone: 2, stayed: 2 });
    assert_eq!(w.status("n3"), Some(Status::Active), "a person confirmed it");
    assert_eq!(w.project.get(&me(), &vault.id).unwrap().unwrap().body, "It runs in Frankfurt");
    assert_eq!(w.status("n1"), None);
    assert_eq!(w.status("n2"), Some(Status::Active));
    assert_eq!(w.memory.taken_back().unwrap(), []);
    assert_eq!(w.memory.undo_import("none", None).unwrap_err().code(), "memory_not_found");
}

// DRM-FR-XQGS: a dream gets the pairs one time.
#[test]
fn a_dream_gets_the_imported_entries_that_are_similar_to_others() {
    let w = world();
    let vault = w.add("Card vault", "It runs in Frankfurt");
    let done = w.import(&[
        incoming("n1", "Card vault", "It has one region"),
        incoming("n2", "Refunds", "They use the ledger"),
    ]);
    let found = w.memory.similar_imports().unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].pairs.len(), 1, "an entry with no twin is no material");
    assert_eq!((&found[0].pairs[0].0.id[..], &found[0].pairs[0].1[0].id), ("n1", &vault.id));
    let read = [(format!("import:{}", done.import_id), found[0].at.clone())];
    w.project.set_read_marks(&me(), &read).unwrap();
    assert_eq!(w.memory.similar_imports().unwrap(), []);
}
