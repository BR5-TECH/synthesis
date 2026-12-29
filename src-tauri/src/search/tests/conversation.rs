//! The hits of the Dashboard conversation (SCC-FR-YRGR, SCC-FR-XDQY).

use super::super::conversation;
use super::*;
use crate::comments::{
    append_agent_comment_with, append_decision_comment_event, open_factory_discussion_in,
    DiscussionTarget, FactorySurface, Participant, Stamp, ThreadRef,
};
use crate::logging::BUFFER;

fn gerald() -> Participant {
    Participant::Agent { agent_id: "a1".into(), handle: "Gerald".into(), model: None, title: None }
}

/// A store whose conversation of `surface` holds `bodies` as comments of the
/// agent after its opening line, one minute apart.
fn conversation(root: &crate::fs::RootFs, surface: FactorySurface, bodies: &[&str]) {
    let target = DiscussionTarget::Factory { surface, subject: None };
    let opened = Stamp { by: &Participant::synthesis(), at: "2026-12-26T09:00:00Z" };
    let (thread, _) = open_factory_discussion_in(root, &target, "Opened.", opened).unwrap();
    for (minute, body) in bodies.iter().enumerate() {
        let at = format!("2026-12-26T10:{minute:02}:00Z");
        append_agent_comment_with(
            root,
            ThreadRef::factory_discussion(surface, None),
            &thread.id,
            format!("c{minute}"),
            body.to_string(),
            Vec::new(),
            Stamp { by: &gerald(), at: &at },
        )
        .unwrap();
    }
}

fn found(root: &crate::fs::RootFs, query: &str, mode: SearchMode) -> Vec<SearchHit> {
    in_scope(root, query, mode, SearchScope::Capped)
}

fn in_scope(
    root: &crate::fs::RootFs,
    query: &str,
    mode: SearchMode,
    scope: SearchScope,
) -> Vec<SearchHit> {
    let app = tauri::test::mock_app();
    let sink = Recorder::default();
    let matcher = Matcher::compile(query, mode).unwrap();
    let wanted = (query, mode, &matcher);
    conversation::run(app.handle(), &sink, "secret-check", root, wanted, scope);
    sink.hits()
}

// SCC-FR-YRGR, SCC-FR-XDQY: a literal mode matches one line of the visible text,
// and the semantic mode takes a comment that holds every word. Each comment
// gives one hit, the newest first. No tag is a part of the text.
#[test]
fn each_mode_finds_the_comments_that_hold_the_query() {
    use SearchMode::{LiteralInsensitive as Any, Regex, Semantic, SmartCase};
    let dir = tempfile::TempDir::new().unwrap();
    let root = crate::fs::RootFs::for_root(dir.path());
    conversation(
        &root,
        FactorySurface::Floor,
        &[
            "The card vault expires after 24 hours.\n\nThe vault is a store.",
            "I ask about the Card. <spoken>One hidden word.</spoken>",
            "The vault holds no card.\n<topic>{\"title\":\"hidden card vault\"}</topic>",
            "Nothing here. <topic>{\"title\":\"hidden",
        ],
    );
    // The words of a person are shown as they are.
    let person = Participant::Human {
        login: "ada".into(),
        display_name: Some("Ada".into()),
        email: None,
        account_id: None,
    };
    let thread =
        crate::comments::find_open_factory_discussion(&root, FactorySurface::Floor, None).unwrap();
    append_decision_comment_event(
        &root,
        ThreadRef::factory_discussion(FactorySurface::Floor, None),
        &thread.id,
        "e1".into(),
        "h1".into(),
        "What is a <topic> tag?".into(),
        Stamp { by: &person, at: "2026-12-26T11:00:00Z" },
    )
    .unwrap();
    conversation(&root, FactorySurface::Roadmap, &["The card vault of the roadmap."]);
    for (query, mode, ids) in [
        ("card vault", Any, &["c0"][..]),
        ("CARD", Any, &["c2", "c1", "c0"][..]),
        ("Card", SmartCase, &["c1"][..]),
        ("expires .* \\d+ hours", Regex, &["c0"][..]),
        ("VAULT card", Semantic, &["c2", "c0"][..]),
        ("vault nothing", Semantic, &[][..]),
        ("  ", Semantic, &[][..]),
        ("hidden", Any, &[][..]),
        ("topic", Semantic, &["h1"][..]),
    ] {
        let hits = found(&root, query, mode);
        let got: Vec<&str> = hits.iter().map(|h| h.comment_id.as_deref().unwrap()).collect();
        assert_eq!(got, ids, "{query:?} {mode:?}");
        assert!(hits.iter().enumerate().all(|(rank, h)| h.ordinal == rank as u64), "{query:?}");
    }
    assert_eq!(found(&root, "tag?", Any)[0].author.as_deref(), Some("Ada"));
    let wire = serde_json::to_value(&found(&root, "24 hours", Any)[0]).unwrap();
    assert_eq!(
        wire,
        serde_json::json!({
            "id": "c0", "name": "Gerald", "path": "", "ordinal": 0, "group": "conversation",
            "matchKind": "content", "snippet": "…he card vault expires after 24 hours.",
            "commentId": "c0", "author": "Gerald", "at": "2026-12-26T10:00:00Z",
        })
    );
    // SCC-FR-XDQY: the record of a search holds no query and no text.
    let filter = serde_json::from_value(serde_json::json!({ "query": "secret-check" })).unwrap();
    let records = serde_json::to_string(&BUFFER.query(&filter, None, 100).unwrap().records);
    let records = records.unwrap();
    assert!(records.contains("the conversation was searched"));
    assert!(!records.contains("vault") && !records.contains("hours"), "{records}");
}

// SCC-FR-XDQY: a `capped` search gives the 20 newest messages, and `full` all.
#[test]
fn a_capped_search_gives_the_twenty_newest() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = crate::fs::RootFs::for_root(dir.path());
    conversation(&root, FactorySurface::Floor, &["needle"; 25]);
    let capped = found(&root, "needle", SearchMode::SmartCase);
    assert_eq!(capped.len(), conversation::CAPPED_HITS);
    assert_eq!(capped[0].comment_id.as_deref(), Some("c24"));
    let full = in_scope(&root, "needle", SearchMode::Semantic, SearchScope::Full);
    assert_eq!(full.len(), 25);
}

// SCC-FR-YRGR, SCC-FR-XDQY, SCC-FR-UYZW: a search gives the hits of the
// conversation before the hits of the files, in a literal mode and in the
// semantic mode, and they do not count in the limit of the files.
#[test]
fn a_search_gives_the_conversation_before_the_files() {
    use tauri::Manager;
    let dir = tempfile::TempDir::new().unwrap();
    let store = tempfile::TempDir::new().unwrap();
    for n in 0..CAPPED_HIT_LIMIT + 5 {
        write(dir.path(), &format!("docs/n{n:02}.txt"), "needle\n");
    }
    let root = crate::fs::RootFs::for_root(dir.path());
    let store = crate::fs::RootFs::for_root(store.path());
    conversation(&store, FactorySurface::Floor, &["The needle."]);
    let app = tauri::test::mock_app();
    app.manage(CandidateStore::default());
    app.manage(ProgressRegistry::default());
    app.manage(crate::bm25_index::Bm25Indexer::default());
    for (mode, files) in [(SearchMode::SmartCase, CAPPED_HIT_LIMIT), (SearchMode::Semantic, 0)] {
        let sink = Recorder::default();
        let matcher = Arc::new(Matcher::compile("needle", mode).unwrap());
        let wanted = Wanted { query: "needle", mode, matcher, scope: SearchScope::Capped };
        let progress = app.state::<ProgressRegistry>();
        let operation = progress::register_and_publish(
            app.handle(),
            &progress,
            "search",
            "Searching…",
            None,
            None,
        );
        let roots = (Some(root.clone()), Some(store.clone()));
        search_all(app.handle(), &sink, "s", roots, wanted, &Stop::new(), operation);
        let groups: Vec<SearchGroup> = sink.hits().iter().map(|hit| hit.group).collect();
        assert_eq!(groups[0], SearchGroup::Conversation, "{mode:?}");
        assert_eq!(groups.len(), files + 1, "{mode:?}");
        assert!(groups[1..].iter().all(|g| *g == SearchGroup::File), "{mode:?}");
        sink.end_reason();
    }
}

// TPL-FR-FOUI, SCC-FR-XDQY: a hit names the topic of its comment, where it is known.
#[test]
fn a_hit_names_the_topic_of_its_comment() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = crate::fs::RootFs::for_root(dir.path());
    conversation(&root, FactorySurface::Floor, &["The card.", "The card.", "The card."]);
    let mut comments =
        crate::comments::find_open_factory_discussion(&root, FactorySurface::Floor, None)
            .unwrap()
            .comments;
    comments[1].topic_id = Some("tp1".into());
    comments[2].topic_id = Some("gone".into());
    let topics = std::collections::HashMap::from([("tp1".to_string(), "Vault".to_string())]);
    let matcher = Matcher::compile("card", SearchMode::LiteralInsensitive).unwrap();
    let wanted = conversation::Wanted::of("card", SearchMode::LiteralInsensitive, &matcher);
    let hits = conversation::hits_of(&comments, &topics, &wanted, SearchScope::Capped);
    let named: Vec<Option<&str>> = hits.iter().map(|h| h.topic.as_deref()).collect();
    assert_eq!(named, [None, None, Some("Vault")]);
}
