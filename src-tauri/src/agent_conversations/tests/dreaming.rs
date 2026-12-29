//! A dream of the default agent on an open project (`DRM-dreaming.md`).
//!
//! One part of `../tests/mod.rs`, which holds the harness.

use std::time::Instant;

use serde_json::json;

use super::*;
use crate::agent_conversations::dreaming::{dream_now, look, stop_dream};
use crate::agent_memory::model::{DreamOutcome, DreamRecord, Episode, Kind, Scope};
use crate::agent_memory::{default_identity, memory_of, AgentMemory, MemoryHost, StoreChoice};
use crate::conversation::decisions::{self, Decided, DecisionKind, DecisionSubject, Place};
use crate::conversation::work;
use crate::tools::memory_tools::{FORGET, RECALL, REMEMBER, WRITING};

const ASKED: &str = "Give me one option, not three.";

pub(super) struct World {
    pub h: Harness,
    pub thread: Discussion,
    _dirs: [tempfile::TempDir; 2],
}

/// A project with one settled topic of the Dashboard conversation.
fn world_of(h: Harness) -> World {
    let h = h.with_default_agent();
    h.mount();
    h.create_agent("arch", "");
    let author = tempfile::tempdir().unwrap();
    h.app.manage(MemoryHost::for_test(StoreChoice::InMemory, author.path()));
    let store = tempfile::tempdir().unwrap();
    let store_root = std::fs::canonicalize(store.path()).unwrap();
    h.app.manage(crate::graduation::GraduationState::rooted_at(store_root.clone()));
    let root = h.root().path().to_path_buf();
    let access_state = h.app.state::<crate::fs::FsAccessState>();
    access_state.install_for_worktree_and(&root, &store_root).unwrap();
    let project = h.app.state::<ProjectState>();
    project.set_root_with_access(root.clone(), access_state.get());
    project.set_anchor(root.to_string_lossy().into_owned());
    project.set_store(root);
    let thread = crate::comments::open_discussion_unchecked(
        &h.root(),
        &DiscussionTarget::floor(),
        None,
        ASKED.into(),
        Vec::new(),
        &human("ada"),
        &now_rfc3339(),
    )
    .unwrap();
    let w = World { h, thread, _dirs: [author, store] };
    w.answers("c1", "Noted. Here is one.", r#"{"title":"Options","state":"decided"}"#);
    w
}

pub(super) fn world(script: Vec<Result<ScriptedReply, &'static str>>) -> World {
    world_of(Harness::scripted(script))
}

fn floor_ref() -> crate::comments::ThreadRef<'static> {
    crate::comments::ThreadRef::factory_discussion(crate::comments::FactorySurface::Floor, None)
}

impl World {
    /// A comment of the author in the Dashboard conversation.
    fn asks(&self, text: &str) {
        self.asks_at(text, &now_rfc3339());
    }

    pub(super) fn asks_at(&self, text: &str, at: &str) {
        crate::comments::add_comment_to(
            &self.h.root(),
            floor_ref(),
            &self.thread.id,
            text.into(),
            Vec::new(),
            Vec::new(),
            crate::comments::Stamp { by: &human("ada"), at },
        )
        .unwrap();
    }

    fn answers(&self, id: &str, text: &str, tag: &str) {
        self.answers_at(id, text, tag, &now_rfc3339());
    }

    pub(super) fn answers_at(&self, id: &str, text: &str, tag: &str, at: &str) {
        let gerald = Participant::Agent {
            agent_id: agents::DEFAULT_AGENT_ID.into(),
            handle: "Gerald".into(),
            model: None,
            title: None,
        };
        crate::comments::append_agent_answer_with(
            &self.h.root(),
            floor_ref(),
            &self.thread.id,
            id.into(),
            crate::comments::AnswerContent {
                body: format!("{text} <topic>{tag}</topic>"),
                attachments: Vec::new(),
                tool_calls: Vec::new(),
            },
            crate::comments::Stamp { by: &gerald, at },
        )
        .unwrap();
    }

    pub(super) fn memory(&self) -> AgentMemory {
        let app = self.h.app.handle();
        let owner = default_identity(app).unwrap();
        memory_of(app, &owner, Some(&OwnedRoots::new(self.h.root(), self.h.root())))
    }

    /// One look when the project is quiet. Answers whether a dream ran.
    fn look(&self) -> bool {
        let quiet = Instant::now() + Duration::from_secs(11 * 60);
        let dream = look(self.h.app.handle(), quiet);
        dream.map(|dream| dream.join().unwrap()).is_some()
    }

    pub(super) fn saved(&self) -> Vec<String> {
        let mut saved = Vec::new();
        for scope in [Scope::Author, Scope::Project] {
            let entries = self.memory().list(scope, None, None).unwrap();
            saved.extend(entries.into_iter().map(|r| r.entry.title));
        }
        saved
    }

    /// The practice that the comment of the author carries.
    pub(super) fn practice(&self, words: &str) -> serde_json::Value {
        json!({
            "scope": "author", "kind": "practice", "title": "One option",
            "body": "Propose one option and say why.", "reason": "The author asked for it.",
            "basis": { "kind": "author_words", "ref": self.thread.id, "words": words },
        })
    }
}

/// An action of the agent that helped.
fn helped() -> crate::factory::maintainer::model::MaintainerAction {
    use crate::factory::maintainer::model::*;
    MaintainerAction {
        id: "ma-1".into(),
        at: now_rfc3339(),
        kind: ActionKind::Message,
        run_id: Some("g1".into()),
        item_id: Some("t-1".into()),
        cause: ActionCause::Event,
        signals: Vec::new(),
        reason: "Clean the build output.".into(),
        until: Vec::new(),
        outcome: ActionOutcome::Done,
        result: Some(ActionResult { kind: ResultKind::WentOn, at: now_rfc3339() }),
    }
}

// DRM-FR-YPGU, DRM-FR-LDDW, DRM-FR-KAYU, DRM-FR-SUQD: which discussion with no topic is
// material. For a dream that was asked for, a fresh one is too.
#[test]
fn a_discussion_at_rest_with_words_of_the_author_is_material_one_time() {
    let old = "2020-01-01T00:00:00Z";
    let later = "2999-01-01T00:00:00Z";
    let days_ago = |days: i64| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
        crate::notes::format_rfc3339_utc(now.as_secs() as i64 - days * 24 * 60 * 60)
    };
    for (name, by_author, at, resolved, read, expected) in [
        ("asked for", true, now_rfc3339(), false, None, true),
        ("quiet for a day", true, days_ago(2), false, None, true),
        ("fresh", true, now_rfc3339(), false, None, false),
        ("fresh and resolved", true, now_rfc3339(), true, None, true),
        ("no words of the author", false, days_ago(2), false, None, false),
        ("read before", true, days_ago(2), false, Some(later), false),
        ("new words after it was read", true, days_ago(2), false, Some(old), true),
    ] {
        let w = world(vec![Ok(ScriptedReply::answer("Nothing to save."))]);
        let agent = Participant::Agent {
            agent_id: agents::DEFAULT_AGENT_ID.into(),
            handle: "Gerald".into(),
            model: None,
            title: None,
        };
        let by = if by_author { human("ada") } else { agent };
        let surface = crate::comments::FactorySurface::Roadmap;
        let target = DiscussionTarget::Factory { surface, subject: None };
        let root = w.h.root();
        let body = "The queue is long.".to_string();
        let thread = crate::comments::open_discussion_unchecked(
            &root,
            &target,
            None,
            body,
            Vec::new(),
            &by,
            &at,
        )
        .unwrap();
        if resolved {
            let place = crate::comments::ThreadRef::factory_discussion(surface, None);
            let now = now_rfc3339();
            crate::comments::set_resolution_to(&root, place, &thread.id, true, &by, &now).unwrap();
        }
        let episode = Episode {
            discussion_id: thread.id.clone(),
            topic_id: None,
            subject: "the roadmap".into(),
            agent: "Gerald".into(),
            at: String::new(),
            request: "a".into(),
            answer: "b".into(),
        };
        w.memory().note_turn(episode).unwrap();
        if let Some(mark) = read {
            let read = [(thread.id.clone(), mark.to_string())];
            let stop = AtomicBool::default();
            w.memory().end_dream(&ended(0), &read, &Default::default(), &stop).unwrap();
        }
        if name == "asked for" {
            let nobody: crate::agent_conversations::DreamObserver = Box::new(|_| {});
            assert!(dream_now(w.h.app.handle(), &nobody).unwrap().is_some());
        } else {
            assert!(w.look(), "the topic of the Dashboard is there");
        }
        let given = render_sections(&w.h.seam.requests()[0].0.input);
        assert_eq!(given.contains("The queue is long."), expected, "{name}: {given}");
    }
}

/// A dream of today.
fn ended(input_tokens: u64) -> DreamRecord {
    DreamRecord {
        id: "earlier".into(),
        started_at: now_rfc3339(),
        ended_at: now_rfc3339(),
        outcome: DreamOutcome::Done,
        calls: 1,
        input_tokens,
    }
}

/// Large work of the agent on the first comment of the conversation.
fn large_work(w: &World, id: &str) -> work::WorkRecord {
    work::WorkRecord {
        id: id.into(),
        at: now_rfc3339(),
        discussion_id: w.thread.id.clone(),
        comment_id: w.thread.comments[0].id.clone(),
        model: "m".into(),
        seconds: 90,
        model_calls: 8,
        input_tokens: 900,
        cached_input_tokens: 700,
        output_tokens: 11,
        money: None,
        delegations: Vec::new(),
    }
}

// LWK-FR-GFKW, LWK-FR-VNRM, DRM-FR-YPGU, DRM-FR-LDDW, DRM-FR-RHLV: a dream gets the measures
// of large work together from the third new one on, with the older ones, and a practice can
// rest on one.
#[test]
fn a_dream_compares_the_large_work_of_the_agent() {
    let w = world(vec![]);
    let note = |record| work::note_work(&w.h.root(), &record).unwrap();
    let end = || Ok(ScriptedReply::calls("end_dream", json!({ "next_in_hours": 1 })));
    let dreams = |replies: Vec<Result<ScriptedReply, &'static str>>| {
        let before = w.h.seam.requests().len();
        replies.into_iter().for_each(|reply| w.h.seam.push(reply));
        let nobody: crate::agent_conversations::DreamObserver = Box::new(|_| {});
        dream_now(w.h.app.handle(), &nobody).unwrap();
        render_sections(&w.h.seam.requests()[before].0.input)
    };
    note(large_work(&w, "w-0"));
    note(large_work(&w, "w-1"));
    note(work::WorkRecord { comment_id: "gone".into(), ..large_work(&w, "w-lost") });
    let given = dreams(vec![end()]);
    assert!(!given.contains("large pieces of work"), "two are too few: {given}");

    note(large_work(&w, "w-2"));
    let practice = json!({
        "scope": "project", "kind": "practice", "title": "Divide less",
        "body": "Do a comparison of relays alone.", "reason": "The parts read the same.",
        "basis": { "kind": "outcome", "ref": "w-2" },
    });
    let given = dreams(vec![Ok(ScriptedReply::calls(REMEMBER, practice)), end()]);
    for part in ["- outcome w-0,", "- outcome w-2,", ASKED] {
        assert!(given.contains(part), "{part}: {given}");
    }
    assert!(!given.contains("w-lost"), "{given}");
    assert!(w.saved().contains(&"Divide less".to_string()));

    w.asks("One more thing.");
    w.answers("c9", "Noted.", r#"{"title":"Third","state":"decided"}"#);
    assert!(!dreams(vec![end()]).contains("large pieces of work"), "it was read");

    (3..21).for_each(|at| note(large_work(&w, &format!("w-{at}"))));
    let given = dreams(vec![end()]);
    assert!(given.contains("- outcome w-1,") && given.contains("- outcome w-20,"), "{given}");
    assert!(!given.contains("- outcome w-0,"), "only the newest twenty: {given}");
}

// DRM-FR-YPGU, DRM-FR-NUDI, DRM-FR-EHLG, DRM-FR-KAYU, DRM-FR-WKEQ, DRM-FR-AMOT,
// DRM-FR-SMYA: a dream reads what is new, changes the memory on evidence alone, and
// goes over nothing two times.
#[test]
fn a_dream_goes_over_what_is_new_one_time() {
    let w = world(vec![]);
    let words = "You decided: 60 days";
    let place = Place { discussion_id: Some(w.thread.id.clone()), ..Place::default() };
    let decided = Decided::new(DecisionKind::Answer, DecisionSubject::project(), words, place);
    decisions::record_author_decision(w.h.app.handle(), decided).unwrap();
    let decision = decisions::read(&w.h.root()).pop().unwrap().id;
    // DRM-FR-NJGD.
    let why = Place { reason: Some("We have\nit already.".into()), ..Place::default() };
    let refused = Decided::new(DecisionKind::Plan, DecisionSubject::project(), "You said no", why);
    decisions::record_author_decision(w.h.app.handle(), refused.refused_if(true)).unwrap();
    let home = crate::factory::orchestrator::store::home(w.h.app.handle()).unwrap();
    crate::factory::maintainer::update(&home, |state| {
        state.actions.push(helped());
        Ok(())
    })
    .unwrap();
    let script = [
        ScriptedReply::calls(REMEMBER, w.practice("one option, not three"))
            // The words of an agent are no words of the author.
            .and_calls(REMEMBER, w.practice("Noted. Here is one."))
            .and_calls(
                REMEMBER,
                json!({
                    "scope": "project", "kind": "decision", "title": "Days", "body": "60 days.",
                    "reason": "The author clicked it.",
                    "basis": { "kind": "decision", "ref": decision },
                }),
            )
            .and_calls(
                REMEMBER,
                json!({
                    "scope": "project", "kind": "practice", "title": "Runs with a full disk",
                    "body": "Tell the run to clean its build output.", "reason": "It helped.",
                    "basis": { "kind": "outcome", "ref": "ma-1" },
                }),
            )
            .routed_by("x", 500),
        ScriptedReply::calls("end_dream", json!({ "next_in_hours": 2, "agenda": "Look at t-1." }))
            .routed_by("x", 700),
    ];
    script.into_iter().for_each(|reply| w.h.seam.push(Ok(reply)));
    assert!(w.look());
    let mut saved = w.saved();
    saved.sort();
    assert_eq!(saved, ["Days", "One option", "Runs with a full disk"]);
    // MEM-FR-NEAS, MEM-FR-DIZR: the basis gives the person, and a result has none.
    let whole = [Scope::Author, Scope::Project]
        .into_iter()
        .flat_map(|scope| w.memory().list(scope, None, None).unwrap());
    let mut from: Vec<_> = whole
        .map(|r| {
            assert!(r.entry.more.writer.unwrap().actor.unwrap().model.is_some());
            let people = r.entry.more.people.into_iter();
            (r.entry.title, people.map(|p| (p.actor.name, p.decision_id)).collect::<Vec<_>>())
        })
        .collect();
    from.sort();
    let decided = vec![("Me".to_string(), Some(decision.clone()))];
    assert_eq!(
        from,
        [
            ("Days".to_string(), decided),
            ("One option".to_string(), vec![("ada".to_string(), None)]),
            ("Runs with a full disk".to_string(), vec![]),
        ]
    );

    let (request, _) = &w.h.seam.requests()[0];
    let material: Vec<_> = request.input.iter().filter(|s| s.tag == "material").collect();
    assert_eq!(material.len(), 3, "{material:?}");
    let all = render_sections(&request.input);
    for part in [
        "the topic &quot;Options&quot;",
        &format!("ada (the author):\n{ASKED}"),
        "Gerald (an agent):\nNoted. Here is one.",
        // DRM-FR-MIRN.
        &format!("- decision {decision}, by Me, "),
        "- outcome ma-1",
        words,
        "You said no. The author said why: \"We have it already.\"",
    ] {
        assert!(all.contains(part), "{part}: {all}");
    }
    let offers = |name: &str| request.tools.iter().any(|t| t.name == name);
    assert!(WRITING.iter().all(|name| offers(name)) && offers(RECALL) && offers("read_discussion"));
    assert!(!offers("propose_plan_changes") && !offers("message_run") && !offers("show_surface"));
    let forget = request.tools.iter().find(|t| t.name == FORGET).unwrap();
    assert!(!forget.parameters.to_string().contains("author_request"));
    let results = serde_json::to_string(w.h.seam.exchanges().last().unwrap()).unwrap();
    assert!(results.contains("The basis does not hold"), "{results}");

    let plan = w.memory().dream_plan().unwrap();
    assert_eq!((plan.agenda.as_str(), plan.failures), ("Look at t-1.", 0));
    let dreams = w.memory().dreams(9).unwrap();
    assert_eq!((dreams.len(), dreams[0].changes.len()), (1, 3));
    assert_eq!((dreams[0].record.calls, dreams[0].record.input_tokens), (2, 1200));
    let spent = crate::factory::spend::ledger::read_records(&home);
    assert_eq!(spent.len(), 2);
    assert!(spent.iter().all(|r| r.conversation_id.as_ref() == Some(&w.thread.id)));

    assert!(!w.look(), "its time did not come");
    w.memory().end_dream(&dreams[0].record, &[], &Default::default(), &Default::default()).unwrap();
    assert!(!w.look(), "nothing is new");
    w.asks("And how many days for a trial?");
    w.answers("c2", "How many do you want?", r#"{"title":"Trial","state":"open"}"#);
    let again = || {
        let dream = look(w.h.app.handle(), Instant::now() + Duration::from_secs(22 * 60));
        dream.map(|dream| dream.join().unwrap()).is_some()
    };
    assert!(!again(), "an open topic is not at rest");
    assert_eq!(w.h.seam.call_count(), 2);
    w.asks("Ten.");
    w.answers("c3", "Ten days.", r#"{"title":"Trial","state":"decided"}"#);
    w.h.seam.push(Ok(ScriptedReply::answer("Nothing to save.")));
    assert!(again(), "it is closed now");
    let last = render_sections(&w.h.seam.requests().last().unwrap().0.input);
    assert!(last.contains("Ten.") && !last.contains(ASKED), "{last}");
}

/// A model that is stopped by the author while it works.
struct Stopped(Arc<std::sync::OnceLock<tauri::AppHandle<tauri::test::MockRuntime>>>);

impl CompletionSeam for Stopped {
    fn complete(
        &self,
        request: &AgentRequest,
        exchange: &[rig::completion::Message],
        endpoint: &AiApiCall,
        timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        stop_dream(self.0.get().unwrap());
        let call = json!({
            "scope": "project", "kind": "fact", "title": "Late", "body": "Too late.",
            "reason": "x", "basis": { "kind": "source", "ref": "a.md" },
            "sources": [{ "kind": "file", "ref": "a.md" }],
        });
        let script = ScriptedCompletion::scripted(vec![Ok(ScriptedReply::calls(REMEMBER, call))]);
        script.complete(request, exchange, endpoint, timeout)
    }
}

// DRM-FR-HJKT, DRM-FR-KAYU: a dream that is stopped changes nothing more, and its
// material comes again.
#[test]
fn a_stopped_dream_changes_nothing_and_loses_nothing() {
    let handle = Arc::new(std::sync::OnceLock::new());
    let w = world_of(Harness::with_patient_seam(Box::new(Stopped(Arc::clone(&handle)))));
    std::fs::write(w.h.root().path().join("a.md"), "# Text").unwrap();
    handle.set(w.h.app.handle().clone()).unwrap();
    for _ in 0..2 {
        assert!(w.look(), "it is due again");
        assert!(w.saved().is_empty());
        assert_eq!(w.memory().dream_plan().unwrap().next_at, None);
    }
    assert!(w.memory().dreams(9).unwrap().is_empty(), "no change, no line");
}

// DRM-FR-HJKT, DRM-FR-KAYU: a stop between two tools of one reply. What was saved stays,
// the rest is refused, and the material comes again.
#[test]
fn a_dream_that_is_stopped_between_two_changes_keeps_the_first() {
    use tauri::Listener as _;
    let w = world(vec![]);
    let mut second = w.practice("one option, not three");
    second["title"] = json!("Say why");
    second["body"] = json!("Name the reason of a proposal.");
    let first = w.practice("one option, not three");
    let calls = ScriptedReply::calls(REMEMBER, first).and_calls(REMEMBER, second);
    w.h.seam.push(Ok(calls));
    let app = w.h.app.handle().clone();
    let changed = crate::agent_memory::commands::MEMORY_CHANGED;
    let listener = w.h.app.listen(changed, move |_| stop_dream(&app));
    assert!(w.look());
    assert_eq!(w.saved(), ["One option"]);
    assert_eq!(w.memory().dream_plan().unwrap().next_at, None);
    w.h.app.unlisten(listener);
    w.h.seam.push(Ok(ScriptedReply::answer("Nothing more.")));
    assert!(w.look(), "its material is unread");
}

// DRM-FR-XQGS: a dream reads the entries of an import that are similar to others, one time.
#[test]
fn a_dream_reads_what_an_import_doubled_one_time() {
    use crate::agent_memory::core::{Chosen, Incoming, Outcome, Writer};
    use crate::agent_memory::model::{Draft, More, Written};
    let w = world(vec![]);
    let vault = Draft {
        kind: Kind::Fact,
        title: "Card vault".into(),
        body: "It runs in Frankfurt.".into(),
        sources: Vec::new(),
        expires_at: None,
        tags: Vec::new(),
        check_at: None,
    };
    w.memory().remember(Scope::Project, vault, &[], &[], &Writer::author()).unwrap();
    let twin = Incoming {
        key: "a.md".into(),
        id: None,
        kind: Kind::Fact,
        title: "Card vault".into(),
        body: "It has one region.".into(),
        sources: Vec::new(),
        discussion_id: None,
        expires_at: None,
        pinned: false,
        created_at: None,
        written: Written { actor: None, at: "2026-01-01T00:00:00Z".into() },
        more: More::default(),
    };
    let chosen = [Chosen { key: "a.md".into(), outcome: Outcome::Similar }];
    assert_eq!(w.memory().import(Scope::Project, &[twin], &chosen, None).unwrap().added, 1);
    w.h.seam.push(Ok(ScriptedReply::answer("Both are true.")));
    assert!(w.look());
    let given = render_sections(&w.h.seam.requests()[0].0.input);
    for part in
        ["Card vault: It has one region.", "similar: [", "Card vault: It runs in Frankfurt."]
    {
        assert!(given.contains(part), "{part}: {given}");
    }
    w.memory().end_dream(&ended(0), &[], &Default::default(), &Default::default()).unwrap();
    assert!(!w.look(), "it was read");
}

// DRM-FR-HJKT: each change of the memory by the author stops the dream.
#[test]
fn a_change_of_the_memory_by_the_author_stops_a_dream() {
    use crate::agent_memory::commands as c;
    let w = world(vec![]);
    let app = || w.h.app.handle().clone();
    let project = || w.h.app.state::<ProjectState>().into();
    let owner = || default_identity(&app()).unwrap().as_str().to_string();
    let draft = crate::agent_memory::model::Draft {
        kind: Kind::Fact,
        title: "T".into(),
        body: "B".into(),
        sources: Vec::new(),
        expires_at: None,
        tags: Vec::new(),
        check_at: None,
    };
    let (scope, id) = (Scope::Author, || "x".to_string());
    type Command<'a> = Box<dyn Fn() + 'a>;
    let commands: [(&str, Command<'_>); 7] = [
        (
            "save",
            Box::new(|| {
                let _ = c::save_agent_memory_entry(
                    owner(),
                    scope,
                    draft.clone(),
                    None,
                    app(),
                    project(),
                );
            }),
        ),
        (
            "pin",
            Box::new(|| {
                let _ = c::pin_agent_memory_entry(owner(), scope, id(), true, app(), project());
            }),
        ),
        (
            "confirm",
            Box::new(|| {
                let _ = c::confirm_agent_memory_entry(owner(), scope, id(), app(), project());
            }),
        ),
        (
            "undo an import",
            Box::new(|| {
                let _ = crate::agent_memory::okf::commands::undo_agent_memory_import(
                    owner(),
                    scope,
                    id(),
                    app(),
                    project(),
                );
            }),
        ),
        (
            "retire",
            Box::new(|| {
                let _ = c::retire_agent_memory_entry(owner(), scope, id(), app(), project());
            }),
        ),
        (
            "erase",
            Box::new(|| {
                let _ = c::erase_agent_memory(owner(), scope, None, app(), project());
            }),
        ),
        (
            "undo",
            Box::new(|| {
                let _ = c::undo_agent_memory_change(owner(), id(), app(), project());
            }),
        ),
    ];
    let turns = w.h.turns();
    for (name, command) in commands {
        let stop = turns.dreams.begin(turns.dreams.moves()).unwrap();
        command();
        assert!(stop.load(Ordering::SeqCst), "{name}");
        turns.dreams.over();
    }
}

// DRM-FR-HJKT: a comment of the author that starts a turn stops the dream, and an event
// of the application does not.
#[test]
fn only_the_author_stops_a_dream() {
    let w = world(vec![Ok(ScriptedReply::answer("ok")), Ok(ScriptedReply::answer("ok"))]);
    let synthesis = Participant::synthesis();
    let by = crate::comments::Stamp { by: &synthesis, at: &now_rfc3339() };
    crate::comments::append_agent_comment_with(
        &w.h.root(),
        w.thread.log_ref(),
        &w.thread.id,
        "event".into(),
        "An event.".into(),
        Vec::new(),
        by,
    )
    .unwrap();
    for (comment, stops) in [("event", false), (w.thread.comments[0].id.as_str(), true)] {
        let turns = w.h.turns();
        let stop = turns.dreams.begin(turns.dreams.moves()).unwrap();
        let turn = w.h.dispatch("Gerald", ConversationOrigin::of(&w.thread), comment).unwrap();
        assert_eq!(stop.load(Ordering::SeqCst), stops, "{comment}");
        wait_for_terminal(&w.h, &turn.id);
        w.h.settle();
        turns.dreams.over();
    }
    let turns = w.h.turns();
    let stop = turns.dreams.begin(turns.dreams.moves()).unwrap();
    w.h.seam.push(Ok(ScriptedReply::answer("ok")));
    let origin = ConversationOrigin::of(&w.thread);
    super::speech_turns::speak_to(&w.h, "Gerald", &origin, "s-1", "Please look").unwrap();
    assert!(stop.load(Ordering::SeqCst), "a speech");
    super::speech_turns::end(&w.h, "s-1", None);
    w.h.settle();
}

/// A model whose call panics.
struct Panics;

impl CompletionSeam for Panics {
    fn complete(
        &self,
        _: &AgentRequest,
        _: &[rig::completion::Message],
        _: &AiApiCall,
        _: Duration,
    ) -> Result<ModelReply, CallFailure> {
        panic!("a fault")
    }
}

// DRM-FR-UEQG: a dream that panics counts as one that failed, so it does not come again
// every ten minutes.
#[test]
fn a_dream_that_panics_waits_as_one_that_failed() {
    let w = world_of(Harness::with_patient_seam(Box::new(Panics)));
    assert!(w.look());
    let plan = w.memory().dream_plan().unwrap();
    assert!(plan.failures == 1 && plan.next_at.is_some());
}

// DRM-FR-YWPE, MEM-FR-HXJH: when none starts.
#[test]
fn no_dream_starts_with_the_setting_off_beside_a_turn_or_over_the_limit_of_the_day() {
    let w = world(vec![]);
    let switch = |review| {
        let settings = crate::global_settings::MemorySettings { enabled: true, review };
        w.h.store().save_memory_settings(settings).unwrap();
    };
    switch(false);
    assert!(!w.look());
    switch(true);
    let mut agent = w.h.create_agent("other", "");
    agent.nickname = "Gerald".into();
    let origin = ConversationOrigin::of(&w.thread);
    let (turn, _) = w.h.turns().register(&agent, origin, None, PROJECT_KEY, None, None);
    assert!(!w.look(), "a turn runs");
    w.h.turns().terminate(&turn.id, AgentTurnState::Delivered, None);
    // DRM-FR-TXCE: the end of the turn starts the quiet time again.
    let soon = Instant::now() + Duration::from_secs(5 * 60);
    assert!(look(w.h.app.handle(), soon).is_none(), "a turn ended five minutes before");
    // DRM-FR-BNAN: the dreams of one day have one limit together.
    let stop = AtomicBool::default();
    let end = |tokens| w.memory().end_dream(&ended(tokens), &[], &Default::default(), &stop);
    end(270_000).unwrap();
    assert!(!w.look(), "too few tokens are left today");
    assert_eq!(w.h.seam.call_count(), 0);
}

// DRM-FR-UEQG.
#[test]
fn a_failed_dream_waits() {
    let w = world(vec![Err(FAIL_REJECTED)]);
    assert!(w.look());
    assert_eq!(w.h.seam.call_count(), 1, "a refused key is not tried again");
    let plan = w.memory().dream_plan().unwrap();
    assert_eq!(plan.failures, 1);
    assert!(!w.look(), "it waits an hour");
}

// DRM-FR-BNAN: the last call is told to end, and a dream that never ends itself stops
// there with its material read.
#[test]
fn a_dream_ends_at_its_last_call() {
    let ask = || Ok(ScriptedReply::calls(RECALL, json!({ "query": "option" })));
    for (name, first, calls) in [
        ("the count of calls", ask(), 24),
        (
            "the tokens",
            Ok(ScriptedReply::calls(RECALL, json!({ "query": "x" })).routed_by("x", 270_000)),
            2,
        ),
    ] {
        let mut script = vec![first];
        script.extend((0..30).map(|_| ask()));
        let w = world(script);
        assert!(w.look());
        assert_eq!(w.h.seam.call_count(), calls, "{name}");
        let last = |exchange: &Vec<rig::completion::Message>| {
            serde_json::to_string(exchange).unwrap().contains("This is your last call")
        };
        let told: Vec<bool> = w.h.seam.exchanges().iter().map(last).collect();
        assert_eq!(told.iter().filter(|told| **told).count(), 1, "{name}");
        assert!(told.last().unwrap(), "{name}");
        let plan = w.memory().dream_plan().unwrap();
        assert!(plan.next_at.is_some() && plan.failures == 0, "{name}");
    }
}

// MEM-FR-KXZN, AGC-FR-ZSLS: a turn reads the practices in a part of their own.
#[test]
fn a_turn_reads_its_practices() {
    let w = world(vec![Ok(ScriptedReply::answer("ok"))]);
    let draft = crate::agent_memory::model::Draft {
        kind: Kind::Practice,
        title: "One option".into(),
        body: "Propose one option.".into(),
        sources: Vec::new(),
        expires_at: None,
        tags: Vec::new(),
        check_at: None,
    };
    let writer = crate::agent_memory::core::Writer::author();
    w.memory().remember(Scope::Project, draft, &[], &[], &writer).unwrap();
    let origin = ConversationOrigin::of(&w.thread);
    let turn = w.h.dispatch("Gerald", origin, &w.thread.comments[0].id).unwrap();
    wait_for_terminal(&w.h, &turn.id);
    w.h.settle();
    let request = w.h.seam.requests()[0].0.clone();
    let memory = &section_of(&request.input, "memory").body;
    assert!(memory.contains("Your practices:\n- ["), "{memory}");
    assert!(memory.contains(" - One option: Propose one option."), "{memory}");
}

// DRM-FR-ZHFK: a dream does not read what was said before an erase, and reads what comes
// after it.
#[test]
fn a_dream_does_not_read_a_talk_from_before_an_erase() {
    let w = world(vec![Ok(ScriptedReply::answer("Nothing to save."))]);
    let place = Place { discussion_id: Some(w.thread.id.clone()), ..Place::default() };
    let words = "You decided: 60 days";
    let decided = Decided::new(DecisionKind::Answer, DecisionSubject::project(), words, place);
    decisions::record_author_decision(w.h.app.handle(), decided).unwrap();
    // LWK-FR-GFKW: work from before the erase is no material too.
    for id in ["w-1", "w-2", "w-3"] {
        work::note_work(&w.h.root(), &large_work(&w, id)).unwrap();
    }
    let draft = crate::agent_memory::model::Draft {
        kind: Kind::Practice,
        title: "One option".into(),
        body: "Propose one option.".into(),
        sources: Vec::new(),
        expires_at: None,
        tags: Vec::new(),
        check_at: None,
    };
    use crate::agent_memory::core::{Remembered, Writer};
    let turn = Writer::turn(Some("t1".into()), Some(w.thread.id.clone()), true);
    let saved = w.memory().remember(Scope::Author, draft, &[], &[], &turn).unwrap();
    let Remembered::Added(entry) = saved else { panic!("{saved:?}") };
    w.memory().erase(&entry.id, &Writer::author()).unwrap();
    assert!(!w.look(), "nothing is left to read");
    assert_eq!(w.h.seam.call_count(), 0);
    let later = "2999-01-01T00:00:00Z";
    crate::comments::add_comment_to(
        &w.h.root(),
        floor_ref(),
        &w.thread.id,
        "Keep the queue short.".into(),
        Vec::new(),
        Vec::new(),
        crate::comments::Stamp { by: &human("ada"), at: later },
    )
    .unwrap();
    let answered = "2999-01-01T00:00:01Z";
    w.answers_at("c2", "Noted.", r#"{"title":"Queue","state":"decided"}"#, answered);
    let again = Instant::now() + Duration::from_secs(22 * 60);
    look(w.h.app.handle(), again).expect("new words").join().unwrap();
    let given = render_sections(&w.h.seam.requests()[0].0.input);
    assert!(given.contains("Keep the queue short."), "{given}");
    assert!(!given.contains(ASKED) && !given.contains(words) && !given.contains("Options"));
}
