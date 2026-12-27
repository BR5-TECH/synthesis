//! The rules of the memory over the `in_memory` adapter, and what the `sqlite`
//! adapter does with its file.

mod owner;
mod recall_set;

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::core::*;
use super::in_memory::InMemoryStore;
use super::model::*;
use super::ports::*;
use super::sqlite::{Embedder, SqliteStore, FILE};
use super::store_contract_tests::{entry, me, someone_else};

const DAY: i64 = 24 * 60 * 60;

#[derive(Default)]
struct FakeSources(Mutex<HashMap<String, Probe>>);

impl SourceProbe for FakeSources {
    fn probe(&self, source: &Source) -> Probe {
        self.0.lock().unwrap().get(&source.reference).cloned().unwrap_or(Probe::Gone)
    }
}

#[derive(Default)]
struct FakeReviewer {
    calls: AtomicUsize,
    changes: Mutex<Vec<Reviewed>>,
    fails: bool,
}

impl MemoryReviewer for FakeReviewer {
    fn review(&self, _: &[ReviewComment], _: &[MemoryEntry]) -> Result<Vec<Reviewed>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match self.fails {
            true => Err("refused".into()),
            false => Ok(self.changes.lock().unwrap().clone()),
        }
    }
}

struct World {
    memory: AgentMemory,
    author: Arc<InMemoryStore>,
    project: Arc<InMemoryStore>,
    now: Arc<AtomicI64>,
    sources: Arc<FakeSources>,
    reviewer: Arc<FakeReviewer>,
}

fn world_with(reviewer: FakeReviewer) -> World {
    let (author, project) = (Arc::<InMemoryStore>::default(), Arc::<InMemoryStore>::default());
    let now = Arc::new(AtomicI64::new(1_800_000_000));
    let (sources, reviewer) = (Arc::<FakeSources>::default(), Arc::new(reviewer));
    let clock = Arc::clone(&now);
    let memory = AgentMemory::new(
        me(),
        Adapters {
            author: Ok(author.clone()),
            project: Ok(project.clone()),
            sources: sources.clone(),
            reviewer: Some(reviewer.clone()),
            clock: Arc::new(move || clock.load(Ordering::SeqCst)),
            writes: Arc::default(),
        },
    );
    World { memory, author, project, now, sources, reviewer }
}

fn world() -> World {
    world_with(FakeReviewer::default())
}

fn draft(kind: Kind, title: &str, body: &str) -> Draft {
    Draft { kind, title: title.into(), body: body.into(), sources: Vec::new(), expires_at: None }
}

fn agent() -> Writer {
    Writer::turn(Some("t1".into()), Some("d1".into()), true)
}

impl World {
    fn pass(&self, days: i64) {
        self.now.fetch_add(days * DAY, Ordering::SeqCst);
    }

    fn save(&self, draft: Draft, replaces: &[String], keeps: &[String]) -> Remembered {
        self.memory.remember(Scope::Project, draft, replaces, keeps, &agent()).unwrap()
    }

    fn add(&self, title: &str, body: &str) -> MemoryEntry {
        match self.save(draft(Kind::Fact, title, body), &[], &[]) {
            Remembered::Added(entry) => entry,
            other => panic!("{other:?}"),
        }
    }

    fn status(&self, id: &str) -> Option<Status> {
        self.project.get(&me(), id).unwrap().map(|e| e.status)
    }

    fn active(&self) -> Vec<String> {
        let entries = self.memory.list(Scope::Project, Some(Status::Active), None).unwrap();
        entries.into_iter().map(|r| r.entry.title).collect()
    }

    fn last_event(&self) -> MemoryEvent {
        self.memory.events("d1").unwrap().pop().expect("an event")
    }
}

// MEM-FR-ONYW, MEM-FR-ZSLS: a refused entry writes nothing.
#[test]
fn an_entry_outside_its_limits_or_with_a_credential_is_refused() {
    let w = world();
    let source = Source { kind: SourceKind::File, reference: "a.md".into() };
    let ends = |at: &str| Draft { expires_at: Some(at.into()), ..draft(Kind::Fact, "T", "B") };
    for (draft, code) in [
        (draft(Kind::Fact, " ", "B"), "memory_invalid"),
        (draft(Kind::Fact, &"t".repeat(121), "B"), "memory_invalid"),
        (draft(Kind::Fact, "T", ""), "memory_invalid"),
        (draft(Kind::Fact, "T", &"b".repeat(1001)), "memory_invalid"),
        (Draft { sources: vec![source; 6], ..draft(Kind::Fact, "T", "B") }, "memory_invalid"),
        (ends("soon"), "memory_invalid"),
        (ends("2027-13-01"), "memory_invalid"),
        (draft(Kind::Fact, "Key", "It is ghp_abcdefghijklmnop0123"), "memory_secret"),
    ] {
        let refused = w.memory.remember(Scope::Project, draft, &[], &[], &agent());
        assert_eq!(refused.unwrap_err().code(), code);
    }
    assert!(w.active().is_empty());
}

// MEM-FR-BMZB, MEM-FR-ROWS, MEM-FR-XSWB: a similar entry stops the write until
// the call says what to do with it.
#[test]
fn a_similar_entry_is_replaced_or_kept_only_when_the_call_says_so() {
    let w = world();
    let old = w.add("Payment provider", "Payments use Stripe.");
    let new = draft(Kind::Decision, "Payment provider", "Payments use Adyen.");
    let similar = w.save(new.clone(), &[], &[]);
    assert_eq!(similar, Remembered::SimilarExists(vec![old.clone()]));
    assert_eq!(w.active().len(), 1);

    let unknown = w.memory.remember(Scope::Project, new.clone(), &["x".into()], &[], &agent());
    assert_eq!(unknown.unwrap_err(), MemoryError::NotFound);

    let Remembered::Added(new) = w.save(new, std::slice::from_ref(&old.id), &[]) else { panic!() };
    let replaced = w.project.get(&me(), &old.id).unwrap().unwrap();
    assert_eq!(replaced.status, Status::Superseded);
    assert_eq!(replaced.superseded_by.as_deref(), Some(new.id.as_str()));

    // Both are true.
    let test = draft(Kind::Fact, "Payment provider in tests", "A fake provider answers.");
    assert!(matches!(w.save(test, &[], std::slice::from_ref(&new.id)), Remembered::Added(_)));
    assert_eq!(w.active().len(), 2);

    // The same text again confirms the entry.
    w.pass(3);
    let again = w.save(draft(Kind::Fact, "payment provider", "Payments use  Adyen"), &[], &[]);
    let Remembered::Already(entry) = again else { panic!("{again:?}") };
    assert_eq!(entry.id, new.id);
    assert!(entry.confirmed_at > new.confirmed_at);
    assert_eq!(w.active().len(), 2);
}

// MEM-FR-ZZDG.
#[test]
fn a_full_scope_lets_the_entry_go_that_was_not_used_for_the_longest_time() {
    let w = world();
    let full = |i: usize| {
        let of = entry(&format!("e{i:03}"), &format!("Subject{i:03}"), &format!("Body{i:03}"));
        let used_at = format!("2026-01-01T00:{:02}:{:02}Z", i / 60, i % 60);
        // The two oldest can not go: a preference, and an entry with a pin.
        let kind = if i == 0 { Kind::Preference } else { Kind::Fact };
        Write::put(MemoryEntry { used_at, kind, pinned: i == 1, ..of })
    };
    let writes = (0..500).map(full).collect();
    w.project.apply(&me(), &Batch { writes, events: Vec::new() }).unwrap();
    w.add("Something new", "It matters.");
    assert_eq!(w.active().len(), 500);
    let retired = [w.status("e000"), w.status("e001"), w.status("e002"), w.status("e003")];
    let (active, gone) = (Some(Status::Active), Some(Status::Retired));
    assert_eq!(retired, [active, active, gone, active]);

    let writes = w.project.list(&me(), Some(Status::Active)).unwrap();
    let writes = writes.into_iter().map(|e| Write::put(MemoryEntry { pinned: true, ..e }));
    w.project.apply(&me(), &Batch { writes: writes.collect(), events: Vec::new() }).unwrap();
    let refused =
        w.memory.remember(Scope::Project, draft(Kind::Fact, "More", "x"), &[], &[], &agent());
    assert_eq!(refused.unwrap_err(), MemoryError::Full);
}

// MEM-FR-SMEV, MEM-FR-GGOB, MEM-FR-RPDQ: an end date retires an entry before
// the next recall, and an entry that is not active goes after 90 days.
#[test]
fn an_entry_ends_with_its_date_and_is_erased_after_90_days() {
    let w = world();
    let ends = Draft {
        expires_at: Some("2027-01-20".into()),
        ..draft(Kind::Fact, "Freeze", "No release before the fair.")
    };
    let Remembered::Added(freeze) = w.save(ends, &[], &[]) else { panic!() };
    assert_eq!(freeze.expires_at.as_deref(), Some("2027-01-20T23:59:59Z"));
    assert_eq!(w.memory.recall("release freeze", None).unwrap().entries.len(), 1);
    w.pass(10);
    assert!(w.memory.recall("release freeze", None).unwrap().entries.is_empty());
    assert_eq!(w.status(&freeze.id), Some(Status::Retired));
    w.pass(89);
    w.active();
    assert_eq!(w.status(&freeze.id), Some(Status::Retired));
    w.pass(2);
    w.active();
    assert_eq!(w.status(&freeze.id), None);
}

// MEM-FR-RDYM, MEM-FR-BVEE.
#[test]
fn an_erase_takes_the_earlier_forms_of_the_entry_with_it() {
    let w = world();
    let first = w.add("Home town", "The author lives in Gdynia.");
    let next = |body: &str, old: &str| {
        let saved = w.save(draft(Kind::Fact, "Home town", body), &[old.to_string()], &[]);
        let Remembered::Added(entry) = saved else { panic!("{saved:?}") };
        entry
    };
    let second = next("The author lives in Sopot.", &first.id);
    let third = next("The author lives in Gdansk.", &second.id);
    let other = w.add("Editor", "Zed.");
    w.memory.erase(&third.id, &agent()).unwrap();
    let left = w.project.list(&me(), None).unwrap();
    assert_eq!(left.iter().map(|e| &e.id).collect::<Vec<_>>(), [&other.id]);
    for event in w.project.events(&me(), EventsOf::Discussion("d1")).unwrap() {
        let text = serde_json::to_string(&event).unwrap();
        assert!(!text.contains("lives in") && !text.contains("Home town"), "{text}");
    }
    // MEM-FR-LLCU: an erase has no undo.
    let erased = w.last_event();
    assert_eq!((erased.change, erased.undoable), (ChangeKind::Erased, false));
    assert_eq!(w.memory.undo(&erased.id).unwrap_err(), MemoryError::UndoNotPossible);
}

// MEM-FR-LLCU, MEM-FR-LMVB, MEM-FR-HKGQ.
#[test]
fn an_undo_reverses_the_last_change_of_an_entry_and_no_earlier_one() {
    let w = world();
    let old = w.add("Payment provider", "Payments use Stripe.");
    let added = w.last_event();
    assert_eq!((added.change, added.undoable), (ChangeKind::Added, true));
    assert_eq!((added.cause, added.turn_id.as_deref()), (Cause::Agent, Some("t1")));

    let body = Some("Payments use Stripe and PayPal.".to_string());
    w.memory.revise(&old.id, Revision { body, ..Revision::default() }, &agent()).unwrap();
    let revised = w.last_event();
    assert_eq!(w.memory.undo(&added.id).unwrap_err(), MemoryError::UndoNotPossible);
    w.memory.pin(&old.id, true).unwrap();
    w.memory.undo(&revised.id).unwrap();
    let back = w.project.get(&me(), &old.id).unwrap().unwrap();
    assert_eq!((back.body.as_str(), back.pinned), ("Payments use Stripe.", true));
    // MMU-FR-PTPH: the undo is no change of its own. It marks the one it reversed.
    let shown = w.memory.events("d1").unwrap();
    let marks: Vec<_> = shown.iter().map(|e| (e.change, e.undone, e.undoable)).collect();
    assert_eq!(marks, [(ChangeKind::Added, false, false), (ChangeKind::Revised, true, false)]);

    w.memory.retire(&old.id, RetireReason::Outdated, &agent()).unwrap();
    let retired = w.last_event();
    assert_eq!((retired.change, retired.undone), (ChangeKind::Retired, false));
    w.memory.undo(&retired.id).unwrap();
    assert_eq!(w.status(&old.id), Some(Status::Active));

    // To take back a new entry brings back the one that it replaced.
    let new = draft(Kind::Fact, "Payment provider", "Payments use Adyen.");
    let Remembered::Added(new) = w.save(new, std::slice::from_ref(&old.id), &[]) else { panic!() };
    let added = w.last_event();
    assert_eq!((added.change, &added.entry_id), (ChangeKind::Added, &new.id));
    w.memory.undo(&added.id).unwrap();
    assert_eq!((w.status(&new.id), w.status(&old.id)), (None, Some(Status::Active)));

    w.memory.retire(&old.id, RetireReason::Wrong, &agent()).unwrap();
    let late = w.last_event();
    w.pass(91);
    assert_eq!(w.memory.undo(&late.id).unwrap_err(), MemoryError::UndoNotPossible);
    assert_eq!(w.memory.undo("x").unwrap_err(), MemoryError::NotFound);
}

// MEM-FR-NSWJ, MEM-FR-JVIH, MEM-FR-PIPK.
#[test]
fn an_entry_whose_source_changed_is_marked_until_it_is_confirmed() {
    let w = world();
    let set = |name: &str, probe: Probe| {
        w.sources.0.lock().unwrap().insert(name.into(), probe);
    };
    let source = |name: &str| Source { kind: SourceKind::File, reference: name.into() };
    set("a.md", Probe::Is("1".into()));
    set("b.md", Probe::Is("1".into()));
    let rests = Draft {
        sources: vec![source("a.md"), source("b.md")],
        ..draft(Kind::Fact, "Limits", "The limit is 500.")
    };
    let Remembered::Added(saved) = w.save(rests, &[], &[]) else { panic!() };
    let marks = || {
        let found = w.memory.recall("limit", None).unwrap().entries.remove(0);
        found.needs_check.into_iter().map(|c| (c.source.reference, c.state)).collect::<Vec<_>>()
    };
    assert!(marks().is_empty());
    // A source that can not be read now says nothing.
    set("a.md", Probe::Unknown);
    assert!(marks().is_empty());
    set("a.md", Probe::Is("2".into()));
    set("b.md", Probe::Gone);
    let expected =
        [("a.md".to_string(), SourceState::Changed), ("b.md".to_string(), SourceState::Gone)];
    assert_eq!(marks(), expected);
    let confirmed = w.memory.confirm(&saved.id, &agent()).unwrap();
    assert_eq!(confirmed.sources.len(), 1, "a source that is gone leaves the entry");
    assert!(marks().is_empty());
    // Each project reads an entry about the author, and a source is of one project.
    let about = Draft { sources: vec![source("a.md")], ..draft(Kind::Preference, "Tone", "Dry.") };
    let saved = w.memory.remember(Scope::Author, about, &[], &[], &agent()).unwrap();
    let Remembered::Added(saved) = saved else { panic!() };
    assert!(saved.sources.is_empty());
}

// MEM-FR-HHEY, MEM-FR-DFCS, MEM-FR-ZSZR.
#[test]
fn a_turn_gets_the_preferences_first_and_the_project_entries_that_match() {
    let w = world();
    let mine = |kind, title: &str, body: String| {
        let draft = draft(kind, title, &body);
        w.memory.remember(Scope::Author, draft, &[], &[], &agent()).unwrap();
    };
    mine(Kind::Fact, "Time zone", "z".repeat(990));
    mine(Kind::Fact, "Keyboard", "k".repeat(990));
    mine(Kind::Fact, "Laptop", "l".repeat(990));
    mine(Kind::Preference, "Short answers", "s".repeat(990));
    mine(Kind::Preference, "One recommendation", "Give one.".into());
    for i in 0..10 {
        let title = format!("Importer{i}");
        w.add(&title, &format!("The importer has rule{i}."));
    }
    let fair = w.add("Fair", "The fair is in May.");
    w.pass(1);
    let (given, error) = w.memory.recall_for_turn("Is the importer ready?");
    assert_eq!(error, None);
    let kinds: Vec<Kind> = given.author.iter().map(|r| r.entry.kind).collect();
    assert_eq!(kinds[..2], [Kind::Preference, Kind::Preference]);
    let size = |r: &Recalled| r.entry.title.len() + r.entry.body.len();
    assert_eq!(given.author.len(), 4, "the entry that does not fit is left out whole");
    assert!(given.author.iter().map(size).sum::<usize>() <= 4_000);
    assert_eq!(given.project.len(), 8);
    assert!(given.project.iter().all(|r| r.entry.title.starts_with("Importer")));
    assert_eq!(given.left_out, 1);
    // MEM-FR-DFCS: a recall alone is no use, and an id that names none changes nothing.
    let used = |id: &str| w.project.get(&me(), id).unwrap().unwrap().used_at;
    let first = given.project[0].entry.id.clone();
    assert_eq!(used(&first), used(&fair.id));
    w.memory.mark_used(&[first.clone(), "gone".into()]).unwrap();
    assert!(used(&first) > used(&fair.id));
    // MEM-FR-HHEY: a pin stands before a preference.
    let laptop = given
        .author
        .iter()
        .chain(&w.memory.list(Scope::Author, None, None).unwrap())
        .find(|r| r.entry.title == "Laptop")
        .unwrap()
        .entry
        .id
        .clone();
    w.memory.pin(&laptop, true).unwrap();
    let (given, _) = w.memory.recall_for_turn("Is the importer ready?");
    assert_eq!(given.author[0].entry.title, "Laptop");
}

// MEM-FR-BMYZ, MEM-FR-HDVS.
#[test]
fn recent_work_comes_from_other_discussions_and_at_most_two_of_one() {
    let w = world();
    let turn = |discussion: &str, answer: String| {
        let episode = Episode {
            discussion_id: discussion.into(),
            subject: "the Map".into(),
            agent: "Gerald".into(),
            at: String::new(),
            request: "é".repeat(400),
            answer,
        };
        w.memory.note_turn(episode).unwrap();
        w.now.fetch_add(1, Ordering::SeqCst);
    };
    for round in 0..3 {
        for discussion in ["here", "a", "b", "c", "d", "e"] {
            turn(discussion, format!("{discussion}{round}"));
        }
    }
    let recent = w.memory.recent_work("here").unwrap();
    let answers: Vec<&str> = recent.iter().map(|e| e.answer.as_str()).collect();
    assert_eq!(answers, ["e2", "d2", "c2", "b2", "a2", "e1", "d1", "c1"]);
    assert_eq!(recent[0].request.chars().count(), 300);
    assert!(!recent[0].at.is_empty());
    w.memory.forget_discussion("e").unwrap();
    assert!(w.memory.recent_work("here").unwrap().iter().all(|e| e.discussion_id != "e"));
}

// MEM-FR-BMYZ, MEM-FR-HYEC: four of the main conversation for another discussion.
// The main conversation gets its own work that its history dropped.
#[test]
fn the_main_conversation_counts_for_more_and_reads_its_own_dropped_work() {
    let w = world();
    let mut at = Vec::new();
    for (round, discussion) in ["main", "a"].iter().cycle().take(24).enumerate() {
        let episode = Episode {
            discussion_id: discussion.to_string(),
            subject: "the Map".into(),
            agent: "Gerald".into(),
            at: String::new(),
            request: "Why?".into(),
            answer: format!("{discussion}{}", round / 2),
        };
        w.memory.note_turn(episode).unwrap();
        at.push(crate::notes::format_rfc3339_utc(w.now.fetch_add(1, Ordering::SeqCst)));
    }
    let answers = |discussion_id: &str, history_from: Option<&str>| -> Vec<String> {
        let of = RecentOf { discussion_id, main_id: Some("main"), history_from };
        w.memory.recent_work(of).unwrap().into_iter().map(|e| e.answer).collect()
    };
    assert_eq!(answers("b", None), ["a11", "main11", "a10", "main10", "main9", "main8"]);
    assert_eq!(answers("main", None), ["a11", "a10"]);
    // The history starts with the comment of the round 10 of the conversation.
    let own: Vec<String> = (2..10).rev().map(|round| format!("main{round}")).collect();
    assert_eq!(answers("main", Some(&at[20]))[2..], own);
}

// MEM-FR-GNEB, MEM-FR-YAMG.
#[test]
fn a_turn_that_may_not_write_and_a_memory_that_is_off_change_nothing() {
    let w = world();
    let kept = w.add("Editor", "Zed.");
    let reader = Writer::turn(None, None, false);
    let off = AgentMemory::off(me());
    for (memory, writer, code) in
        [(&w.memory, &reader, "memory_not_allowed"), (&off, &agent(), "memory_off")]
    {
        let new = draft(Kind::Fact, "T", "B");
        let refusals = [
            memory.remember(Scope::Project, new, &[], &[], writer).map(|_| ()),
            memory.revise(&kept.id, Revision::default(), writer).map(|_| ()),
            memory.retire(&kept.id, RetireReason::Wrong, writer).map(|_| ()),
            memory.confirm(&kept.id, writer).map(|_| ()),
            memory.erase(&kept.id, writer).map(|_| ()),
        ];
        for refused in refusals {
            assert_eq!(refused.unwrap_err().code(), code);
        }
    }
    assert_eq!(w.active(), ["Editor"]);
    assert_eq!(off.recall("editor", None), Ok(Found::default()));
    assert_eq!(off.recall_for_turn("editor"), (TurnMemory::default(), None));
    assert_eq!(off.recent_work("d"), Ok(Vec::new()));
    assert_eq!(off.list(Scope::Author, None, None), Ok(Vec::new()));
}

// MEM-FR-YULJ: one store that can not be used leaves the other one.
#[test]
fn a_store_that_is_not_available_leaves_the_other_scope() {
    let w = world();
    w.add("Editor", "Zed.");
    let broken = AgentMemory::new(
        me(),
        Adapters {
            author: Err("the file is damaged".into()),
            project: Ok(w.project.clone()),
            sources: w.sources.clone(),
            reviewer: None,
            clock: Arc::new(|| 1_800_000_000),
            writes: Arc::default(),
        },
    );
    let (given, error) = broken.recall_for_turn("Which editor?");
    assert_eq!((given.author.len(), given.project.len()), (0, 1));
    assert_eq!(error.unwrap().code(), "memory_unavailable");
    assert_eq!(broken.recall("editor", None).unwrap().entries.len(), 1);
    assert_eq!(
        broken.recall("editor", Some(Scope::Author)).unwrap_err().code(),
        "memory_unavailable"
    );
}

fn said(by_author: bool, at: &str, text: &str) -> ReviewComment {
    ReviewComment { author: "x".into(), by_author, at: at.into(), text: text.into() }
}

// MEM-FR-EJJB, MEM-FR-HHZI, MEM-FR-MCQZ.
#[test]
fn a_review_applies_its_changes_under_the_rules_and_reads_a_comment_one_time() {
    let w = world();
    let old = w.add("Payment provider", "Payments use Stripe.");
    let add = |title: &str, body: &str| ReviewChange::Add {
        scope: Scope::Author,
        draft: draft(Kind::Preference, title, body),
        replaces: Vec::new(),
    };
    let mut changes = vec![
        add("Key", "It is ghp_abcdefghijklmnop0123"),
        ReviewChange::Retire { id: "unknown".into() },
        ReviewChange::Retire { id: old.id.clone() },
    ];
    changes.extend((0..6).map(|i| add(&format!("Subject{i}"), &format!("Body{i}"))));
    let quoted = |change, words: &str| Reviewed { change, author_words: words.into() };
    let mut changes: Vec<Reviewed> = changes.into_iter().map(|c| quoted(c, "We moved.")).collect();
    // What rests on the words of an agent, or on none, is left out.
    changes.insert(0, quoted(add("From an agent", "x"), "Noted by the agent."));
    changes.insert(0, quoted(add("From nobody", "x"), ""));
    *w.reviewer.changes.lock().unwrap() = changes;
    let comments = [said(true, "1", "We moved."), said(false, "2", "Noted by the agent.")];
    assert_eq!(w.memory.review("d9", &comments), Ok(Some(5)));
    assert_eq!(w.status(&old.id), Some(Status::Retired));
    assert_eq!(w.author.list(&me(), None).unwrap().len(), 4);
    let events = w.memory.events("d9").unwrap();
    assert!(events.iter().all(|e| e.cause == Cause::Review && e.undoable), "{events:?}");

    assert_eq!(w.memory.review("d9", &comments), Ok(None), "nothing new from the author");
    let later = [comments[0].clone(), said(true, "3", "We moved.")];
    assert!(matches!(w.memory.review("d9", &later), Ok(Some(_))));
    assert_eq!(w.reviewer.calls.load(Ordering::SeqCst), 2);
    assert_eq!(w.memory.review("d8", &[said(false, "1", "x")]), Ok(None));
}

// MEM-FR-DYDB: one topic is reviewed one time in one day, and again only with a new
// comment of the author.
#[test]
fn a_topic_is_reviewed_one_time_in_one_day() {
    let w = world();
    let now = || crate::notes::format_rfc3339_utc(w.now.load(Ordering::SeqCst));
    let day = 24 * 60 * 60;
    let mut comments = vec![said(true, &now(), "We moved.")];
    let review = |topic: &str, comments: &[ReviewComment]| {
        w.memory.review_topic("d9", topic, comments).unwrap().is_some()
    };
    assert!(review("tp-1", &comments));
    w.now.fetch_add(1, Ordering::SeqCst);
    comments.push(said(true, &now(), "And again."));
    assert!(!review("tp-1", &comments), "the same day");
    assert!(review("tp-2", &comments), "another topic");
    w.now.fetch_add(day, Ordering::SeqCst);
    assert!(!review("tp-2", &comments), "nothing new from the author");
    comments.push(said(true, &now(), "One more."));
    assert!(review("tp-2", &comments), "a new day with a new comment");
}

// MEM-FR-EJJB.
#[test]
fn a_review_that_fails_changes_nothing_and_is_not_repeated() {
    let w = world_with(FakeReviewer { fails: true, ..FakeReviewer::default() });
    let comments = [said(true, "1", "We moved.")];
    assert_eq!(w.memory.review("d9", &comments).unwrap_err().code(), "memory_unavailable");
    assert_eq!(w.memory.review("d9", &comments), Ok(None));
    assert!(w.active().is_empty());
}

// -- The file of the `sqlite` adapter ----------------------------------------

fn apply(store: &SqliteStore, writes: Vec<Write>) {
    store.apply(&me(), &Batch { writes, events: Vec::new() }).unwrap();
}

// MEM-FR-FANF, MEM-FR-UGWD: no byte of an erased text is in the folder, and the
// rest of the file is there after a restart.
#[test]
fn an_erased_text_is_not_in_the_file() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join(FILE);
    let store = SqliteStore::open(&path, None).unwrap();
    let words = "Zanzibarholiday";
    let mut secret = entry("a", "Plans", &format!("{words} in August."));
    apply(&store, vec![Write::put(secret.clone()), Write::put(entry("b", "Editor", "Zed."))]);
    secret.body = format!("{words} in September.");
    apply(&store, vec![Write::put(secret)]);
    let held = store.get(&me(), "a").unwrap().unwrap();
    let event = Event {
        id: "e1".into(),
        at: held.updated_at.clone(),
        change: ChangeKind::Revised,
        entry_id: "a".into(),
        title: words.into(),
        cause: Cause::Agent,
        turn_id: None,
        discussion_id: None,
        before: Some(held),
        undoes: None,
    };
    store.apply(&me(), &Batch { writes: Vec::new(), events: vec![event] }).unwrap();
    let episode = Episode {
        discussion_id: "d1".into(),
        subject: "note".into(),
        agent: "Gerald".into(),
        at: "2026-01-01T00:00:00Z".into(),
        request: words.into(),
        answer: words.into(),
    };
    store.add_episode(&me(), &episode, 10).unwrap();
    let holds = || {
        std::fs::read_dir(dir.path()).unwrap().any(|file| {
            let bytes = std::fs::read(file.unwrap().path()).unwrap();
            let text = String::from_utf8_lossy(&bytes).to_lowercase();
            text.contains(&words.to_lowercase()) || text.contains("zanzibarholidai")
        })
    };
    assert!(holds());
    apply(&store, vec![Write::Erase("a".into())]);
    store.erase_episodes(&me(), Some("d1")).unwrap();
    assert!(!holds());
    drop(store);
    let again = SqliteStore::open(&path, None).unwrap();
    assert_eq!(again.list(&me(), None).unwrap().len(), 1);
}

// MEM-FR-RHGJ.
#[test]
fn a_file_that_this_build_can_not_use_is_left_as_it_is() {
    let dir = tempfile::TempDir::new().unwrap();
    let later = dir.path().join("later.sqlite");
    rusqlite::Connection::open(&later).unwrap().execute_batch("PRAGMA user_version = 99;").unwrap();
    let damaged = dir.path().join("damaged.sqlite");
    std::fs::write(&damaged, "This is no database, and it is long enough. ".repeat(40)).unwrap();
    for path in [later, damaged] {
        let before = std::fs::read(&path).unwrap();
        assert!(SqliteStore::open(&path, None).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

/// Vectors by meaning: a text about money points one way, any other text the
/// other way.
struct Meaning(bool);

impl Meaning {
    fn of(text: &str) -> Vec<f32> {
        let text = text.to_lowercase();
        let money = ["payment", "invoice", "billing"].iter().any(|word| text.contains(word));
        if money {
            vec![1.0, 0.1]
        } else {
            vec![0.1, 1.0]
        }
    }
}

impl Embedder for Meaning {
    fn model(&self) -> Option<String> {
        Some("fake".into())
    }
    fn query(&self, text: &str) -> Option<Vec<f32>> {
        self.0.then(|| Meaning::of(text))
    }
    fn passages(&self, texts: &[String]) -> Option<Vec<Vec<f32>>> {
        self.0.then(|| texts.iter().map(|text| Meaning::of(text)).collect())
    }
}

// MEM-FR-YZAK: a vector finds an entry with no common word, and a model that
// fails leaves the ranks of the words.
#[test]
fn vectors_find_what_words_do_not_and_their_failure_leaves_the_words() {
    for works in [true, false] {
        let dir = tempfile::TempDir::new().unwrap();
        let store =
            SqliteStore::open(&dir.path().join(FILE), Some(Arc::new(Meaning(works)))).unwrap();
        apply(
            &store,
            vec![
                Write::put(entry("pay", "Payment provider", "Stripe.")),
                Write::put(entry("day", "Release day", "Tuesday.")),
            ],
        );
        // MEM-FR-WEAE: the nearest entry of another owner is not in the ranks.
        let other = Write::put(entry("a", "Payment provider", "Adyen."));
        let batch = Batch { writes: vec![other], events: Vec::new() };
        store.apply(&someone_else(), &batch).unwrap();
        let ids = |found: Vec<MemoryEntry>| found.into_iter().map(|e| e.id).collect::<Vec<_>>();
        let expected: &[&str] = if works { &["pay"] } else { &[] };
        assert_eq!(ids(store.search(&me(), "billing", 1, Match::Any).unwrap()), expected);
        // MEM-FR-DUSQ: a near meaning is a sure match with no word in common.
        assert_eq!(ids(store.search(&me(), "billing", 5, Match::Sure).unwrap()), expected);
        assert_eq!(ids(store.similar(&me(), "Billing", "Adyen.", 5).unwrap()), expected);
        assert_eq!(ids(store.search(&me(), "release", 5, Match::Any).unwrap())[0], "day");
    }
}

// MEM-FR-RDYM, MEM-FR-ZSLS: the record of recent work goes to later discussions,
// so it loses what tells the same as an erased entry, and it takes no credential.
#[test]
fn the_record_of_recent_work_keeps_no_erased_text_and_no_credential() {
    let w = world();
    let turn = |request: &str, answer: &str| {
        let episode = Episode {
            discussion_id: "d2".into(),
            subject: "note".into(),
            agent: "Gerald".into(),
            at: String::new(),
            request: request.into(),
            answer: answer.into(),
        };
        w.memory.note_turn(episode).unwrap();
    };
    turn("Remember that I live in the old town of Gdynia.", "You live in Gdynia, in the old town.");
    turn("Is the importer ready?", "The importer waits for a review.");
    turn("Use ghp_abcdefghijklmnop0123 for the push.", "I did not use it.");
    let home = w.add("Home town", "The author lives in the old town of Gdynia.");
    w.memory.erase(&home.id, &Writer::author()).unwrap();
    let left = w.project.recent_episodes(&me(), 10).unwrap();
    let left: Vec<&str> = left.iter().map(|e| e.request.as_str()).collect();
    assert_eq!(left, ["Is the importer ready?"]);
}

// MEM contract surface: what the author does in Settings.
#[test]
fn the_author_finds_pins_and_erases_the_entries_of_a_scope() {
    let w = world();
    let editor = w.add("Editor", "The author uses Zed.");
    let old = w.add("Release day", "Tuesday.");
    w.memory.retire(&old.id, RetireReason::Outdated, &Writer::author()).unwrap();
    let find = |status, query| {
        let found = w.memory.list(Scope::Project, status, Some(query)).unwrap();
        found.into_iter().map(|r| r.entry.id).collect::<Vec<_>>()
    };
    assert_eq!(find(None, "zed editor"), [editor.id.as_str()]);
    assert_eq!(find(Some(Status::Retired), " "), [old.id.as_str()]);
    assert!(find(None, "zed tuesday").is_empty(), "each word must be there");
    assert!(w.memory.pin(&editor.id, true).unwrap().pinned);
    assert_eq!(w.memory.pin(&old.id, true).unwrap_err(), MemoryError::NotFound);
    let episode = Episode {
        discussion_id: "d2".into(),
        subject: "note".into(),
        agent: "Gerald".into(),
        at: String::new(),
        request: "a".into(),
        answer: "b".into(),
    };
    w.memory.note_turn(episode).unwrap();
    w.memory.erase_scope(Scope::Project, &Writer::author()).unwrap();
    assert!(w.project.list(&me(), None).unwrap().is_empty());
    assert!(w.project.recent_episodes(&me(), 1).unwrap().is_empty());
}

// MEM-FR-HHEY, MEM-FR-PLMB: the size of the project part of a turn, and the
// best of both scopes in a search.
#[test]
fn a_recall_keeps_its_limits() {
    let w = world();
    for i in 0..12 {
        let long = format!("importer {}", "x".repeat(980));
        w.add(
            &format!("Subject{i}"),
            &long.replace("x", &format!("{i}")).chars().take(990).collect::<String>(),
        );
        let draft = draft(Kind::Fact, &format!("Mine{i}"), &format!("importer {i}{i}{i}"));
        w.memory.remember(Scope::Author, draft, &[], &[], &agent()).unwrap();
    }
    let (given, _) = w.memory.recall_for_turn("importer");
    assert_eq!(given.project.len(), 6, "990 characters and a title, up to 6,000");
    let found = w.memory.recall("importer", None).unwrap().entries;
    let scopes = |scope| found.iter().filter(|r| r.entry.scope == scope).count();
    assert_eq!((scopes(Scope::Project), scopes(Scope::Author)), (5, 5));
}
