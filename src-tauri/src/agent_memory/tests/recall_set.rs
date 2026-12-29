//! One fixed set of conversations (`MEM-agent-memory.md`, non-functional
//! requirements): for each question, the entries that a turn must get and the ones that
//! it must not. A change of the ranking runs it on each adapter.

use serde::Deserialize;

use super::*;

#[derive(Deserialize)]
struct Set {
    entries: Vec<Kept>,
    questions: Vec<Asked>,
}

#[derive(Deserialize)]
struct Kept {
    id: String,
    title: String,
    body: String,
}

#[derive(Deserialize)]
struct Asked {
    name: String,
    comment: String,
    #[serde(default)]
    subject: String,
    #[serde(default)]
    topic: String,
    #[serde(default)]
    before: Vec<String>,
    gives: Vec<String>,
    not: Vec<String>,
}

/// What each question gives wrong, one line for each.
fn faults(store: Arc<dyn MemoryStore>) -> Vec<String> {
    let set: Set = serde_json::from_str(include_str!("recall_set.json")).expect("the set");
    let writes = set.entries.iter().map(|e| Write::put(entry(&e.id, &e.title, &e.body)));
    let batch = Batch { writes: writes.collect(), events: Vec::new() };
    store.apply(&me(), &batch).expect("the entries");
    let memory = AgentMemory::new(
        me(),
        Adapters {
            author: Err("not in this set".into()),
            project: Ok(store),
            sources: Arc::<FakeSources>::default(),
            evidence: None,
            present: None,
            clock: Arc::new(|| 1_800_000_000),
            writes: Arc::default(),
        },
    );
    let mut out = Vec::new();
    for q in &set.questions {
        let question = Question {
            comment: &q.comment,
            subject: &q.subject,
            topic: &q.topic,
            before: &q.before,
        };
        let (given, _) = memory.recall_for_turn(question);
        let given: Vec<String> = given.project.into_iter().map(|r| r.entry.id).collect();
        let missing = q.gives.iter().filter(|id| !given.contains(id));
        let wrong = q.not.iter().filter(|id| given.contains(id));
        out.extend(missing.map(|id| format!("{}: {id} is missing", q.name)));
        out.extend(wrong.map(|id| format!("{}: {id} does not belong", q.name)));
    }
    out
}

// MEM-FR-HFNG, MEM-FR-DUSQ, MEM-FR-HHEY
#[test]
fn each_question_gives_what_belongs_to_it() {
    assert_eq!(faults(Arc::new(InMemoryStore::default())), Vec::<String>::new());
    let dir = tempfile::TempDir::new().unwrap();
    let store = SqliteStore::open(&dir.path().join(FILE), None).unwrap();
    assert_eq!(faults(Arc::new(store)), Vec::<String>::new());
}
