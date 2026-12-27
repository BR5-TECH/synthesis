//! The owner of a memory (MEM-FR-OYKK to MEM-FR-YXGU, MEM-FR-BKNM), and how the
//! default agent gets its identity (AGR-FR-KILA to AGR-FR-EIQA).

use std::sync::Arc;

use tauri::Manager;

use crate::agent_memory::core::*;
use crate::agent_memory::in_memory::InMemoryStore;
use crate::agent_memory::model::*;
use crate::agent_memory::ports::*;
use crate::agent_memory::sources::NoSources;
use crate::agent_memory::sqlite::{SqliteStore, FILE, STEPS};
use crate::agent_memory::store_contract_tests::{entry, me, someone_else};
use crate::agent_memory::{MemoryHost, StoreChoice};
use crate::global_settings::GlobalSettingsStore;

/// The memory of `owner` over one project store that it can share.
fn memory_over(owner: AgentIdentity, project: Arc<dyn MemoryStore>) -> AgentMemory {
    AgentMemory::new(
        owner,
        Adapters {
            author: Ok(Arc::<InMemoryStore>::default()),
            project: Ok(project),
            sources: Arc::new(NoSources),
            evidence: None,
            clock: Arc::new(|| 1_800_000_000),
            writes: Arc::default(),
        },
    )
}

fn writer() -> Writer {
    Writer::turn(Some("t1".into()), Some("d1".into()), true)
}

fn add(memory: &AgentMemory, body: &str) -> Remembered {
    let draft = Draft {
        kind: Kind::Decision,
        title: "Payment provider".into(),
        body: body.into(),
        sources: Vec::new(),
        expires_at: None,
    };
    memory.remember(Scope::Project, draft, &[], &[], &writer()).unwrap()
}

// MEM-FR-WEAE, MEM-FR-WLAX: two agents say different things about one subject, and
// neither one stops, finds, changes, or takes back what the other one knows.
#[test]
fn two_agents_on_one_store_know_nothing_of_each_other() {
    let store: Arc<dyn MemoryStore> = Arc::<InMemoryStore>::default();
    let (mine, theirs) = (memory_over(me(), store.clone()), memory_over(someone_else(), store));
    let Remembered::Added(own) = add(&mine, "Payments use Stripe.") else { panic!() };
    let other = add(&theirs, "Payments use Adyen.");
    let Remembered::Added(other) = other else { panic!("no similar entry: {other:?}") };
    let recalled = |memory: &AgentMemory| {
        let (turn, _) = memory.recall_for_turn("Which payment provider?");
        turn.project.into_iter().map(|r| r.entry.id).collect::<Vec<_>>()
    };
    assert_eq!((recalled(&mine), recalled(&theirs)), (vec![own.id.clone()], vec![other.id]));
    let refusals = [
        theirs.revise(&own.id, Revision::default(), &writer()).map(|_| ()),
        theirs.confirm(&own.id, &writer()).map(|_| ()),
        theirs.retire(&own.id, RetireReason::Wrong, &writer()).map(|_| ()),
        theirs.pin(&own.id, true).map(|_| ()),
        theirs.erase(&own.id, &writer()).map(|_| ()),
        theirs.undo(&mine.events("d1").unwrap()[0].id).map(|_| ()),
    ];
    for refused in refusals {
        assert_eq!(refused.unwrap_err(), MemoryError::NotFound);
    }
    let events = theirs.events("d1").unwrap();
    assert_eq!((events.len(), &events[0].owner), (1, &someone_else()));
    theirs.erase_scope(Scope::Project, &Writer::author()).unwrap();
    assert_eq!(recalled(&mine), [own.id]);
}

/// A file as the first version of the schema wrote it: an entry that was changed
/// one time, a review mark, and an episode of each of two agents.
fn first_version(path: &std::path::Path) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(STEPS[0]).unwrap();
    let now = entry("a", "Payment provider", "Payments use Adyen.");
    let before = MemoryEntry { body: "Payments use Stripe.".into(), ..now.clone() };
    let at = "2027-01-10T00:00:00Z";
    let event = Event {
        id: "e1".into(),
        at: at.into(),
        change: ChangeKind::Revised,
        entry_id: "a".into(),
        title: now.title.clone(),
        cause: Cause::Agent,
        turn_id: None,
        discussion_id: Some("d1".into()),
        before: Some(before),
        undoes: None,
        dream_id: None,
        reason: None,
        basis: None,
        kind: None,
    };
    let event = serde_json::to_string(&event).unwrap();
    conn.execute(
        "INSERT INTO entries VALUES ('a', 'project', 'fact', ?1, ?2, 'active', NULL, '[]', 'd1',
         NULL, 0, ?3, ?3, ?3, ?3)",
        [&now.title, &now.body, &now.used_at],
    )
    .unwrap();
    conn.execute("INSERT INTO entry_words VALUES ('a', ?1, ?2)", [&now.title, &now.body]).unwrap();
    conn.execute(
        "INSERT INTO events (id, at, entry_id, discussion_id, event) VALUES ('e1', ?1, 'a', 'd1', ?2)",
        [at, &event],
    )
    .unwrap();
    for (seq, agent) in [(1, "Gerald"), (2, "arch")] {
        conn.execute(
            "INSERT INTO episodes VALUES (?1, 'd1', 'note', ?2, ?3, 'Which provider?', 'Adyen.')",
            rusqlite::params![seq, agent, at],
        )
        .unwrap();
        conn.execute("INSERT INTO episode_words (rowid, text) VALUES (?1, 'Adyen')", [seq])
            .unwrap();
    }
    conn.execute("INSERT INTO reviews VALUES ('d1', '7')", []).unwrap();
    conn.execute_batch("PRAGMA user_version = 1;").unwrap();
}

// MEM-FR-BKNM, MEM-FR-XPRJ, MEM-FR-RHGJ, MEM-FR-LLCU: a file with no owners keeps
// what the default agent knew, an undo from before works, and what other agents
// said is gone.
#[test]
fn a_file_with_no_owners_goes_to_the_default_agent() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join(FILE);
    first_version(&path);
    let store = SqliteStore::open(&path, None).unwrap();
    assert!(store.owners().unwrap().is_empty() && store.list(&me(), None).unwrap().is_empty());
    assert!(store.claim_default(&me()).unwrap());
    drop(store);
    let store = SqliteStore::open(&path, None).unwrap();
    assert!(!store.claim_default(&me()).unwrap(), "the claim stays");
    assert_eq!(store.owners().unwrap(), [me()]);
    assert_eq!(store.read_mark(&me(), "d1").unwrap().as_deref(), Some("7"));
    assert_eq!(store.search(&me(), "adyen", 5, Match::Any).unwrap().len(), 1);
    let agents = |found: Vec<Episode>| found.into_iter().map(|e| e.agent).collect::<Vec<_>>();
    assert_eq!(agents(store.recent_episodes(&me(), 9).unwrap()), ["Gerald"]);
    assert_eq!(agents(store.search_episodes(&me(), "adyen", 9).unwrap()), ["Gerald"]);
    let memory = memory_over(me(), Arc::new(store));
    memory.undo("e1").unwrap();
    let back = memory.list(Scope::Project, None, None).unwrap();
    assert_eq!(back[0].entry.body, "Payments use Stripe.");
}

fn host(choice: StoreChoice, dir: &tempfile::TempDir) -> MemoryHost {
    MemoryHost::for_test(choice, dir.path())
}

// AGR-FR-KILA, AGR-FR-RKST, GSS-FR-MFNJ: one identity for one installation, also
// after its settings are lost, and with two processes that start together.
#[test]
fn an_installation_keeps_one_identity() {
    let dir = tempfile::TempDir::new().unwrap();
    let settings = GlobalSettingsStore::in_memory();
    let first = host(StoreChoice::Sqlite, &dir).default_identity(&settings).unwrap();
    assert_eq!(settings.load_default_agent_identity().unwrap(), Some(first.clone()));
    // Settings that were lost, or that hold a value that is no identity.
    for kept in ["", "[defaultAgent]\ntitle = \"T\"\nidentity = \"gerald\"\n"] {
        let file = tempfile::TempDir::new().unwrap();
        std::fs::write(file.path().join("synthesis.toml"), kept).unwrap();
        let lost = GlobalSettingsStore::with_path(file.path().join("synthesis.toml"));
        let again = host(StoreChoice::Sqlite, &dir).default_identity(&lost).unwrap();
        assert_eq!(again, first, "{kept:?}");
        let reopened = GlobalSettingsStore::with_path(file.path().join("synthesis.toml"));
        assert_eq!(reopened.load_default_agent_identity().unwrap(), Some(first.clone()));
        let record = reopened.load_default_agent_record().unwrap().unwrap();
        assert_eq!(record.title.is_empty(), kept.is_empty(), "the rest stays");
    }
    // Two processes that found no owner: the first one that names it counts.
    let other = tempfile::TempDir::new().unwrap();
    let open = || SqliteStore::open(&other.path().join(FILE), None).unwrap();
    let (a, b) = (open(), open());
    assert_eq!(a.default_or(me()).unwrap(), me());
    assert_eq!(b.default_or(someone_else()).unwrap(), me());
}

// AGR-FR-EIQA.
#[test]
fn no_identity_is_made_where_the_file_can_not_be_read_and_none_is_kept_in_memory() {
    let dir = tempfile::TempDir::new().unwrap();
    let settings = GlobalSettingsStore::in_memory();
    let in_memory = host(StoreChoice::InMemory, &dir);
    let of_process = in_memory.default_identity(&settings).unwrap();
    assert_eq!(in_memory.default_identity(&settings).unwrap(), of_process);
    std::fs::write(dir.path().join(FILE), "This is no database. ".repeat(80)).unwrap();
    assert!(host(StoreChoice::Sqlite, &dir).default_identity(&settings).is_err());
    assert_eq!(settings.load_default_agent_identity().unwrap(), None);
    // One that the settings hold is known also with a damaged author file.
    let known = GlobalSettingsStore::in_memory();
    known.save_default_agent_identity(&me()).unwrap();
    assert_eq!(host(StoreChoice::Sqlite, &dir).default_identity(&known).unwrap(), me());
    std::fs::remove_file(dir.path().join(FILE)).unwrap();
    let made = host(StoreChoice::Sqlite, &dir).default_identity(&settings).unwrap();
    assert_eq!(settings.load_default_agent_identity().unwrap(), Some(made));
}

// MEM-FR-YXGU, MEM-FR-EZGH: another agent has no memory, and an external one has none.
#[test]
fn only_the_default_agent_has_the_identity_of_a_memory() {
    let dir = tempfile::TempDir::new().unwrap();
    let app = tauri::test::mock_app();
    app.manage(GlobalSettingsStore::in_memory());
    app.manage(host(StoreChoice::InMemory, &dir));
    assert!(crate::agent_memory::memory_identity(app.handle(), "gerald").is_some());
    for agent in ["a1", "synthesis", "external:c1"] {
        assert_eq!(crate::agent_memory::memory_identity(app.handle(), agent), None, "{agent}");
    }
}
