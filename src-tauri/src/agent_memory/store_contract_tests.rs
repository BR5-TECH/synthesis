//! The contract of `MemoryStore` (MEM-FR-EGJH). Each adapter runs each case. A
//! new adapter adds one line to `contract!`.

use super::in_memory::InMemoryStore;
use super::model::*;
use super::ports::*;
use super::sqlite::{SqliteStore, FILE};
use super::tests::person;

/// A store with what keeps its file alive.
struct Fixture {
    store: Box<dyn MemoryStore>,
    _dir: Option<tempfile::TempDir>,
}

fn sqlite() -> Fixture {
    let dir = tempfile::TempDir::new().unwrap();
    let store = SqliteStore::open(&dir.path().join(FILE), None).unwrap();
    Fixture { store: Box::new(store), _dir: Some(dir) }
}

fn in_memory() -> Fixture {
    Fixture { store: Box::new(InMemoryStore::default()), _dir: None }
}

macro_rules! contract {
    ($($case:ident),+ $(,)?) => {
        mod on_sqlite { $(#[test] fn $case() { super::$case(super::sqlite()); })+ }
        mod in_the_memory { $(#[test] fn $case() { super::$case(super::in_memory()); })+ }
    };
}

contract!(
    an_entry_comes_back_as_it_was_written,
    a_list_has_the_newest_change_first_and_one_status,
    a_search_gives_the_active_entries_that_match_best_first,
    an_entry_about_the_same_subject_is_similar,
    an_erase_takes_the_text_out_of_everything,
    an_event_is_found_by_its_entry_and_by_its_discussion,
    episodes_are_kept_searched_and_erased,
    a_read_mark_is_kept,
    the_records_of_the_dreams_are_kept,
    what_the_author_took_back_is_kept,
    each_operation_works_on_the_records_of_its_owner_alone,
    the_records_of_the_default_agent_go_to_the_one_that_claims_them,
);

/// The owner in the tests of one memory.
pub(super) fn me() -> AgentIdentity {
    AgentIdentity::parse("11111111-1111-4111-8111-111111111111").unwrap()
}

pub(super) fn someone_else() -> AgentIdentity {
    AgentIdentity::parse("22222222-2222-4222-8222-222222222222").unwrap()
}

pub(super) fn entry(id: &str, title: &str, body: &str) -> MemoryEntry {
    let at = "2026-01-01T00:00:00Z".to_string();
    MemoryEntry {
        id: id.into(),
        scope: Scope::Project,
        kind: Kind::Fact,
        title: title.into(),
        body: body.into(),
        status: Status::Active,
        superseded_by: None,
        sources: Vec::new(),
        discussion_id: None,
        expires_at: None,
        pinned: false,
        created_at: at.clone(),
        updated_at: at.clone(),
        confirmed_at: at.clone(),
        used_at: at,
        more: More::default(),
    }
}

fn event(id: &str, change: ChangeKind, of: &MemoryEntry, discussion: Option<&str>) -> Event {
    Event {
        id: id.into(),
        at: "2026-01-01T00:00:00Z".into(),
        change,
        entry_id: of.id.clone(),
        title: of.title.clone(),
        cause: Cause::Agent,
        turn_id: Some("t1".into()),
        discussion_id: discussion.map(str::to_string),
        before: Some(of.clone()),
        undoes: None,
        dream_id: None,
        reason: None,
        basis: None,
        kind: None,
        actor: None,
        import_id: None,
    }
}

fn put(store: &dyn MemoryStore, entries: &[MemoryEntry]) {
    let writes = entries.iter().cloned().map(Write::put).collect();
    store.apply(&me(), &Batch { writes, events: Vec::new() }).unwrap();
}

fn ids(entries: &[MemoryEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.id.as_str()).collect()
}

// MEM-FR-FKIM.
fn an_entry_comes_back_as_it_was_written(f: Fixture) {
    let full = MemoryEntry {
        scope: Scope::Author,
        kind: Kind::Decision,
        status: Status::Superseded,
        superseded_by: Some("b".into()),
        sources: vec![KeptSource {
            source: Source { kind: SourceKind::HldFeature, reference: "FA-1".into() },
            fingerprint: Some("f1".into()),
        }],
        discussion_id: Some("d1".into()),
        expires_at: Some("2027-01-31T23:59:59Z".into()),
        pinned: true,
        more: More {
            tags: vec!["export".into()],
            check_at: Some("2027-01-01T00:00:00Z".into()),
            people: vec![Person {
                actor: person("ann", "github.com/1"),
                at: "2026-01-01T00:00:00Z".into(),
                comment_id: Some("c1".into()),
                decision_id: None,
            }],
            writer: Some(Written { actor: None, at: "2026-01-01T00:00:00Z".into() }),
            checks: vec![Check {
                actor: Actor { claimed: true, ..person("ben", "github.com/2") },
                at: "2026-01-02T00:00:00Z".into(),
            }],
            imported: Some(Imported {
                by: Some(person("ann", "github.com/1")),
                at: "2026-01-03T00:00:00Z".into(),
                import_id: "i1".into(),
            }),
            foreign: Foreign {
                of_type: Some("Metric".into()),
                keys: serde_json::from_str(r#"{"owner":"finance"}"#).unwrap(),
            },
        },
        ..entry("a", "It's \"quoted\"", "Line 1\nLine 2 é")
    };
    put(&*f.store, std::slice::from_ref(&full));
    assert_eq!(f.store.get(&me(), "a").unwrap(), Some(full.clone()));
    assert_eq!(f.store.get(&me(), "x").unwrap(), None);
    // MEM-FR-DFCS, and a second write of one id replaces the entry.
    f.store.mark_used(&me(), &["a".into(), "x".into()], "2026-02-02T00:00:00Z").unwrap();
    assert_eq!(f.store.get(&me(), "a").unwrap().unwrap().used_at, "2026-02-02T00:00:00Z");
    put(&*f.store, std::slice::from_ref(&full));
    assert_eq!(f.store.list(&me(), None).unwrap(), [full]);
}

fn a_list_has_the_newest_change_first_and_one_status(f: Fixture) {
    let at = |id: &str, day: u8, status| MemoryEntry {
        updated_at: format!("2026-01-{day:02}T00:00:00Z"),
        status,
        ..entry(id, id, "b")
    };
    let (active, retired) = (Status::Active, Status::Retired);
    put(&*f.store, &[at("a", 1, active), at("c", 3, active), at("b", 2, retired)]);
    assert_eq!(ids(&f.store.list(&me(), None).unwrap()), ["c", "b", "a"]);
    assert_eq!(ids(&f.store.list(&me(), Some(active)).unwrap()), ["c", "a"]);
    assert_eq!(ids(&f.store.list(&me(), Some(retired)).unwrap()), ["b"]);
}

// MEM-FR-PJXG, MEM-FR-PLMB: words match in another form, and a text with the
// operators of a query language is only words.
fn a_search_gives_the_active_entries_that_match_best_first(f: Fixture) {
    let gone = MemoryEntry {
        status: Status::Superseded,
        ..entry("old", "Payment provider", "Payments use Stripe in each region.")
    };
    put(
        &*f.store,
        &[
            entry("release", "Release day", "Releases go out on Tuesday."),
            entry("region", "Regions", "The first region is Poland."),
            entry("pay", "Payment provider", "Payments use Adyen in each region."),
            gone,
        ],
    );
    let found = f
        .store
        .search(&me(), "Which provider do payments use in a region?", 10, Match::Any)
        .unwrap();
    assert_eq!(ids(&found), ["pay", "region"]);
    assert_eq!(
        ids(&f.store.search(&me(), "payments in a region", 1, Match::Any).unwrap()),
        ["pay"]
    );
    assert_eq!(ids(&f.store.search(&me(), "released", 10, Match::Any).unwrap()), ["release"]);
    for nothing in ["weather", "", "the and for", "\" OR * NEAR(", "title:"] {
        assert!(f.store.search(&me(), nothing, 10, Match::Any).unwrap().is_empty(), "{nothing:?}");
    }
    // An entry with a new text is found by that text alone.
    put(&*f.store, &[entry("release", "Release day", "Deploys go out on Friday.")]);
    assert!(f.store.search(&me(), "tuesday", 10, Match::Any).unwrap().is_empty());
    assert_eq!(ids(&f.store.search(&me(), "friday deploys", 10, Match::Any).unwrap()), ["release"]);
}

// MEM-FR-BMZB.
fn an_entry_about_the_same_subject_is_similar(f: Fixture) {
    put(
        &*f.store,
        &[
            entry("pay", "Payment provider", "Payments use Stripe."),
            entry("day", "Release day", "Releases go out on Tuesday."),
        ],
    );
    let similar = |title: &str, body: &str| f.store.similar(&me(), title, body, 5).unwrap();
    assert_eq!(ids(&similar("Provider of payments", "We moved to Adyen.")), ["pay"]);
    assert!(similar("Test runner", "The project uses Vitest.").is_empty());
}

// MEM-FR-RDYM.
fn an_erase_takes_the_text_out_of_everything(f: Fixture) {
    let secret = entry("a", "Holiday plans", "The author is away in August.");
    let other = entry("b", "Release day", "Tuesday.");
    let batch = Batch {
        writes: vec![Write::put(secret.clone()), Write::put(other.clone())],
        events: vec![
            event("e1", ChangeKind::Revised, &secret, Some("d1")),
            event("e2", ChangeKind::Revised, &other, Some("d1")),
        ],
    };
    f.store.apply(&me(), &batch).unwrap();
    f.store
        .apply(&me(), &Batch { writes: vec![Write::Erase("a".into())], events: Vec::new() })
        .unwrap();
    assert_eq!(f.store.get(&me(), "a").unwrap(), None);
    assert!(f.store.search(&me(), "holiday august", 10, Match::Any).unwrap().is_empty());
    let bare = f.store.event(&me(), "e1").unwrap().expect("the event stays");
    assert_eq!((bare.title.as_str(), bare.before), ("", None));
    assert_eq!(f.store.event(&me(), "e2").unwrap().unwrap().before, Some(other));
}

fn an_event_is_found_by_its_entry_and_by_its_discussion(f: Fixture) {
    let (a, b) = (entry("a", "A", "a"), entry("b", "B", "b"));
    let events = vec![
        event("e1", ChangeKind::Added, &a, Some("d1")),
        event("e2", ChangeKind::Added, &b, Some("d2")),
        event("e3", ChangeKind::Retired, &a, None),
        // MEM-FR-IQFF, DRM-FR-CCSJ.
        Event { import_id: Some("i1".into()), ..event("e4", ChangeKind::Added, &b, None) },
        Event { dream_id: Some("n1".into()), ..event("e5", ChangeKind::Added, &b, None) },
    ];
    f.store.apply(&me(), &Batch { writes: Vec::new(), events: events.clone() }).unwrap();
    let found = |of| {
        let events = f.store.events(&me(), of).unwrap();
        events.into_iter().map(|e| e.id).collect::<Vec<_>>()
    };
    assert_eq!(found(EventsOf::Entry("a")), ["e1", "e3"]);
    assert_eq!(found(EventsOf::Discussion("d2")), ["e2"]);
    assert_eq!(found(EventsOf::Import("i1")), ["e4"]);
    assert_eq!(found(EventsOf::Dream("n1")), ["e5"]);
    assert_eq!(f.store.event(&me(), "e3").unwrap(), Some(events[2].clone()));
    assert_eq!(f.store.event(&me(), "x").unwrap(), None);
}

// MEM-FR-HDVS, MEM-FR-LWOS.
fn episodes_are_kept_searched_and_erased(f: Fixture) {
    let episode = |at: usize, discussion: &str, answer: &str| Episode {
        discussion_id: discussion.into(),
        topic_id: None,
        subject: "the Map".into(),
        agent: "Gerald".into(),
        at: format!("2026-01-01T00:00:{at:02}Z"),
        request: "What is next?".into(),
        answer: answer.into(),
    };
    let all = [
        episode(1, "d1", "Payments come first."),
        episode(2, "d2", "The importer is blocked."),
        episode(3, "d1", "The payments are done."),
        episode(4, "d3", "Nothing waits."),
    ];
    for one in &all {
        f.store.add_episode(&me(), one, 3).unwrap();
    }
    let newest = [all[3].clone(), all[2].clone(), all[1].clone()];
    assert_eq!(f.store.recent_episodes(&me(), 10).unwrap(), newest, "the oldest is gone");
    assert_eq!(f.store.recent_episodes(&me(), 1).unwrap(), newest[..1]);
    assert_eq!(f.store.search_episodes(&me(), "payment", 10).unwrap(), [all[2].clone()]);
    // MEM-FR-TGWK: an owner can have episodes alone.
    assert_eq!(f.store.owners().unwrap(), [me()]);
    f.store.erase_episodes(&me(), Some("d1")).unwrap();
    assert!(f.store.search_episodes(&me(), "payment", 10).unwrap().is_empty());
    assert_eq!(f.store.recent_episodes(&me(), 10).unwrap().len(), 2);
    f.store.erase_episodes(&me(), None).unwrap();
    assert!(f.store.recent_episodes(&me(), 10).unwrap().is_empty());
    assert!(f.store.owners().unwrap().is_empty());
}

// DRM-FR-KAYU.
fn a_read_mark_is_kept(f: Fixture) {
    assert_eq!(f.store.read_mark(&me(), "d1").unwrap(), None);
    f.store.set_read_marks(&me(), &[("d1".into(), "1".into())]).unwrap();
    f.store.set_read_marks(&me(), &[("d1".into(), "2".into())]).unwrap();
    assert_eq!(f.store.read_mark(&me(), "d1").unwrap().as_deref(), Some("2"));
}

// DRM-FR-WKEQ, DRM-FR-CCSJ, DRM-FR-SMYA.
fn the_records_of_the_dreams_are_kept(f: Fixture) {
    assert_eq!(f.store.dream_plan(&me()).unwrap(), DreamPlan::default());
    let plan = DreamPlan { next_at: Some("x".into()), agenda: "Look.".into(), failures: 2 };
    f.store.set_dream_plan(&me(), &DreamPlan::default()).unwrap();
    f.store.set_dream_plan(&me(), &plan).unwrap();
    assert_eq!(f.store.dream_plan(&me()).unwrap(), plan);
    assert_eq!(f.store.dream_plan(&someone_else()).unwrap(), DreamPlan::default());
    let dream = |id: &str| DreamRecord {
        id: id.into(),
        started_at: "2026-01-01T00:00:00Z".into(),
        ended_at: "2026-01-01T00:01:00Z".into(),
        outcome: DreamOutcome::Done,
        calls: 3,
        input_tokens: 9,
    };
    for id in ["1", "2", "3"] {
        f.store.add_dream(&me(), &dream(id), 2).unwrap();
    }
    assert_eq!(f.store.dreams(&me()).unwrap(), [dream("3"), dream("2")]);
    assert!(f.store.dreams(&someone_else()).unwrap().is_empty());
    let entry = entry("a", "Payment provider", "Payments use Stripe.");
    let of = |id: &str, dream: Option<&str>| Event {
        dream_id: dream.map(str::to_string),
        reason: Some("The author said it.".into()),
        ..event(id, ChangeKind::Added, &entry, None)
    };
    let events = vec![of("e1", Some("3")), of("e2", None)];
    f.store.apply(&me(), &Batch { writes: Vec::new(), events }).unwrap();
    let of_dream = f.store.events(&me(), EventsOf::Dream("3")).unwrap();
    assert_eq!(of_dream, [of("e1", Some("3"))]);
    // MEM-FR-AVKD: the reason tells the text of the entry, so it goes with it.
    let writes = vec![Write::Erase("a".into())];
    f.store.apply(&me(), &Batch { writes, events: Vec::new() }).unwrap();
    assert_eq!(f.store.event(&me(), "e1").unwrap().unwrap().reason, None);
}

// MEM-FR-YAFS.
fn what_the_author_took_back_is_kept(f: Fixture) {
    let taken = |title: &str| TakenBack { at: "1".into(), title: title.into(), body: "x".into() };
    let apply = |owner: &AgentIdentity, writes: Vec<Write>| {
        f.store.apply(owner, &Batch { writes, events: Vec::new() }).unwrap();
    };
    apply(&me(), (0..202).map(|i| Write::TakeBack(taken(&i.to_string()))).collect());
    let kept = f.store.taken_back(&me()).unwrap();
    assert_eq!((kept.len(), &kept[0], &kept[199]), (200, &taken("201"), &taken("2")));
    assert!(f.store.taken_back(&someone_else()).unwrap().is_empty());
    apply(&someone_else(), vec![Write::ForgetTakenBack(taken("5"))]);
    assert_eq!(f.store.taken_back(&me()).unwrap().len(), 200);
    apply(&me(), vec![Write::ForgetTakenBack(taken("5"))]);
    assert!(!f.store.taken_back(&me()).unwrap().contains(&taken("5")));
}

fn episode(answer: &str) -> Episode {
    Episode {
        discussion_id: "d1".into(),
        topic_id: None,
        subject: "the Map".into(),
        agent: "Gerald".into(),
        at: "2026-01-01T00:00:00Z".into(),
        request: "Which provider?".into(),
        answer: answer.into(),
    }
}

/// One record of each kind for `owner`, all about the same subject.
fn fill(store: &dyn MemoryStore, owner: &AgentIdentity, name: &str) {
    let entry = entry(name, "Payment provider", &format!("Payments use {name}."));
    let events = vec![event(&format!("event-{name}"), ChangeKind::Revised, &entry, Some("d1"))];
    store.apply(owner, &Batch { writes: vec![Write::put(entry)], events }).unwrap();
    store.add_episode(owner, &episode(&format!("Payments use {name}.")), 10).unwrap();
    store.set_read_marks(owner, &[("d1".into(), name.into())]).unwrap();
}

/// Everything that `owner` can read, by each operation that reads.
fn all_of(store: &dyn MemoryStore, owner: &AgentIdentity) -> Vec<String> {
    let mut out = Vec::new();
    for found in [
        store.list(owner, None).unwrap(),
        store.list(owner, Some(Status::Active)).unwrap(),
        store.search(owner, "payment provider", 10, Match::Any).unwrap(),
        store.similar(owner, "Payment provider", "x", 10).unwrap(),
        // A record of another owner takes no place in a short answer.
        store.search(owner, "payment provider", 1, Match::Any).unwrap(),
        store.similar(owner, "Payment provider", "x", 1).unwrap(),
    ] {
        out.push(found.iter().map(|e| e.id.as_str()).collect::<Vec<_>>().join(" "));
    }
    for found in [
        store.recent_episodes(owner, 10).unwrap(),
        store.search_episodes(owner, "payment", 10).unwrap(),
        store.search_episodes(owner, "payment", 1).unwrap(),
    ] {
        out.push(found.iter().map(|e| e.answer.as_str()).collect::<Vec<_>>().join(" "));
    }
    out.push(store.read_mark(owner, "d1").unwrap().unwrap_or_default());
    for id in ["a", "b"] {
        let entry = store.get(owner, id).unwrap();
        out.push(entry.map(|e| format!("{} {}", e.body, e.used_at)).unwrap_or_default());
        let event = store.event(owner, &format!("event-{id}")).unwrap();
        out.push(event.map(|e| format!("{:?}", e.before)).unwrap_or_default());
        out.push(store.events(owner, EventsOf::Entry(id)).unwrap().len().to_string());
    }
    out.push(store.events(owner, EventsOf::Discussion("d1")).unwrap().len().to_string());
    out
}

// MEM-FR-OYKK, MEM-FR-WEAE, MEM-FR-WLAX, MEM-FR-LWOS.
fn each_operation_works_on_the_records_of_its_owner_alone(f: Fixture) {
    let (store, mine, theirs) = (&*f.store, me(), someone_else());
    fill(store, &theirs, "b");
    let their_own = all_of(store, &theirs);
    fill(store, &mine, "a");
    let alone = all_of(store, &mine);
    assert_eq!(all_of(store, &theirs), their_own, "nor by the other one");
    assert_eq!(store.owners().unwrap(), [mine.clone(), theirs.clone()]);
    assert_eq!(all_of(store, &mine), alone, "nothing of the other owner is read");
    assert!(alone.iter().any(|text| text == "a") && !alone.iter().any(|text| text == "b"));

    // Nothing that the other owner does reaches my records.
    let before = all_of(store, &mine);
    let take = |id: &str| Batch { writes: vec![Write::put(entry(id, "x", "y"))], events: vec![] };
    assert!(store.apply(&theirs, &take("a")).is_err(), "the id is of another owner");
    let gone = Batch { writes: vec![Write::Erase("a".into())], events: vec![] };
    store.apply(&theirs, &gone).unwrap();
    store.mark_used(&theirs, &["a".into()], "2030-01-01T00:00:00Z").unwrap();
    store.erase_episode(&theirs, &episode("Payments use a.")).unwrap();
    for answer in ["1", "2", "3"] {
        store.add_episode(&theirs, &episode(answer), 1).unwrap();
    }
    assert_eq!(store.recent_episodes(&theirs, 10).unwrap().len(), 1);
    store.erase_episodes(&theirs, Some("d1")).unwrap();
    store.erase_episodes(&theirs, None).unwrap();
    store.set_read_marks(&theirs, &[("d1".into(), "9".into())]).unwrap();
    assert_eq!(all_of(store, &mine), before);
    assert_eq!(store.get(&theirs, "b").unwrap().unwrap().body, "Payments use b.");
}

// MEM-FR-TGWK, MEM-FR-XPRJ.
fn the_records_of_the_default_agent_go_to_the_one_that_claims_them(f: Fixture) {
    let (store, old, new) = (&*f.store, me(), someone_else());
    let other = AgentIdentity::random();
    assert!(store.claim_default(&old).unwrap());
    assert!(!store.claim_default(&old).unwrap(), "a second claim changes nothing");
    fill(store, &old, "a");
    fill(store, &other, "b");
    let (moved, stays) = (all_of(store, &old), all_of(store, &other));
    assert!(store.claim_default(&new).unwrap());
    assert_eq!(all_of(store, &new), moved);
    assert_eq!(all_of(store, &other), stays);
    let mut owners = [new.clone(), other];
    owners.sort();
    assert_eq!(store.owners().unwrap(), owners, "nothing is left for the old one");
    assert!(store.claim_default(&old).unwrap(), "and the way back");
    assert_eq!(all_of(store, &old), moved);
}
