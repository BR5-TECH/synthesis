//! The memory in a turn (`AGC-agent-conversations.md` AGC-FR-WULS, AGC-FR-ZSLS,
//! AGC-FR-VSKB; `MRT-memory-tools.md`).
//!
//! One part of `../tests/mod.rs`, which holds the harness.

use serde_json::json;

use super::*;
use crate::agent_memory::core::{Remembered, Writer};
use crate::agent_memory::model::{Cause, ChangeKind, Draft, Kind, MemoryEvent, Person, Scope};
use crate::agent_memory::{memory_identity, memory_of, AgentMemory, MemoryHost, StoreChoice};
use crate::tools::memory_tools::{CONFIRM, FORGET, RECALL, REMEMBER, WRITING};

const GERALD: &str = "Gerald";

struct World {
    h: Harness,
    _author: tempfile::TempDir,
}

fn world(script: Vec<Result<ScriptedReply, &'static str>>) -> World {
    let h = Harness::scripted(script).with_default_agent();
    let author = tempfile::TempDir::new().unwrap();
    h.app.manage(MemoryHost::for_test(StoreChoice::InMemory, author.path()));
    h.mount();
    // The default agent uses the model of the first ready agent.
    h.create_agent("arch", "");
    World { h, _author: author }
}

impl World {
    fn memory(&self) -> AgentMemory {
        let root = self.h.root();
        let app = self.h.app.handle();
        let owner = memory_identity(app, agents::DEFAULT_AGENT_ID).expect("the owner");
        memory_of(app, &owner, Some(&OwnedRoots::new(root.clone(), root)))
    }

    fn add(&self, scope: Scope, kind: Kind, title: &str, body: &str) -> String {
        let draft = Draft {
            kind,
            title: title.into(),
            body: body.into(),
            sources: Vec::new(),
            expires_at: None,
            tags: Vec::new(),
            check_at: None,
        };
        let saved = self.memory().remember(scope, draft, &[], &[], &Writer::author()).unwrap();
        let Remembered::Added(entry) = saved else { panic!("{saved:?}") };
        entry.id
    }

    /// An entry with each thing that a reader must see: the words of ada, a claim of a
    /// file, a check, and a check date that came.
    fn add_known(&self, scope: Scope, title: &str) -> String {
        let ada = crate::actors::person_of(&human("ada")).unwrap();
        let said = |actor| Person {
            actor,
            at: "2026-01-02T00:00:00Z".into(),
            comment_id: None,
            decision_id: None,
        };
        let ben = crate::actors::person_of(&human("ben")).unwrap();
        let claim = crate::actors::Actor { claimed: true, ..ben };
        let draft = Draft {
            kind: Kind::Decision,
            title: title.into(),
            body: "It runs each night.".into(),
            sources: Vec::new(),
            expires_at: None,
            tags: Vec::new(),
            check_at: Some("2026-01-03".into()),
        };
        let writer = Writer::author().by(Some(ada.clone())).heard(vec![said(ada), said(claim)]);
        let saved = self.memory().remember(scope, draft, &[], &[], &writer).unwrap();
        let Remembered::Added(entry) = saved else { panic!("{saved:?}") };
        entry.id
    }

    /// One turn of `agent` on the thread, after its last comment.
    fn turn(&self, agent: &str, thread: &Discussion) -> AgentTurn {
        let trigger = &thread.comments.last().unwrap().id;
        let origin = ConversationOrigin::of(thread);
        let turn = self.h.dispatch(agent, origin, trigger).expect("dispatch");
        let ended = wait_for_terminal(&self.h, &turn.id);
        self.h.settle();
        ended
    }

    fn thread(&self, file: &str, comment: &str) -> Discussion {
        std::fs::write(self.h.root().path().join(file), "# Text").unwrap();
        crate::comments::open_discussion_in(
            &self.h.root(),
            &self.h.root(),
            &DiscussionTarget::Artifact { artifact_id: file.into() },
            None,
            comment.into(),
            Vec::new(),
            crate::comments::Stamp { by: &human("ada"), at: "2026-01-01T00:00:00Z" },
        )
        .expect("a discussion")
    }

    fn request(&self, at: usize) -> AgentRequest {
        self.h.seam.requests()[at].0.clone()
    }
}

/// The arguments of a tool, by their names.
fn tool_schema(request: &AgentRequest, name: &str) -> serde_json::Value {
    let tool = request.tools.iter().find(|t| t.name.as_str() == name).expect("the tool");
    tool.parameters["properties"].clone()
}

fn offers(request: &AgentRequest, name: &str) -> bool {
    request.tools.iter().any(|t| t.name.as_str() == name)
}

// AGC-FR-WULS, AGC-FR-ZSLS, AGC-FR-VSKB, MEM-FR-HDVS: a turn reads the entries
// and what other discussions held, in the live part, which no provider keeps.
#[test]
fn a_turn_reads_the_memory_and_the_recent_work_of_other_discussions() {
    let w = world(vec![
        Ok(ScriptedReply::answer("Long text. <spoken>The importer waits for a key.</spoken>")),
        Ok(ScriptedReply::answer("ok")),
    ]);
    let id = w.add(Scope::Author, Kind::Preference, "Short answers", "At most two sentences.");
    let known = w.add_known(Scope::Author, "Importer");
    let first = w.thread("importer.md", "Why does the importer wait?");
    assert_eq!(w.turn(GERALD, &first).state, AgentTurnState::Delivered);
    let second = w.thread("plan.md", "What is next?");
    assert_eq!(w.turn(GERALD, &second).state, AgentTurnState::Delivered);

    let alone = w.request(0);
    let tags = |request: &AgentRequest| tags_of(&request.input);
    let durable = [TAG_ARTIFACT, "available_skills", TAG_DISCUSSION_HISTORY, TAG_CURRENT_COMMENT];
    assert_eq!(tags(&alone)[..4], durable);
    assert_eq!(tags(&alone)[4], "memory");
    assert!(!tags(&alone).contains(&"recent_work".to_string()));

    let request = w.request(1);
    assert_eq!(tags(&request)[4..6], ["memory", "recent_work"]);
    assert_eq!(request.stable_head_sections, 2);
    let body = |tag: &str| section_of(&request.input, tag).body.clone();
    let line = format!("- [{id}] preference, not checked, saved ");
    assert!(
        body("memory").starts_with(&format!("About the author:\n{line}")),
        "{}",
        body("memory")
    );
    assert!(body("memory").contains(" - Short answers: At most two sentences."));
    // MEM-FR-WQTF, ACI-FR-SYSQ, MEM-FR-WZXS: who said it, who checked it, and what to look at.
    let from = "decision, from ada on 2026-01-02, ben (an imported file says so) on 2026-01-02";
    for part in [
        &format!("- [{known}] {from}, checked by a person, confirmed "),
        " - Importer: It runs each night.\n  needs_check: its check date came",
    ] {
        assert!(body("memory").contains(part), "{part}: {}", body("memory"));
    }
    let recent = body("recent_work");
    for part in [
        "file importer.md",
        &format!("(discussion {})", first.id),
        "Asked: Why does the importer wait?",
        "Gerald answered: The importer waits for a key.",
    ] {
        assert!(recent.contains(part), "{part}: {recent}");
    }
    assert!(!recent.contains("Long text"));
}

fn text_of(content: &rig::completion::Message) -> String {
    serde_json::to_string(content).unwrap()
}

// AGC-FR-GSZL, TPL-FR-NCRT, TPL-FR-EUOU, TPL-FR-FQML, CVL-FR-GDFE: the prompt of the default
// agent alone asks for the tag. The tag of a reply labels the comment, reaches no
// stored body and no later request, and the next turn reads the topic before the
// memory. A reply that holds nothing but a tag is empty, and the call is repeated.
#[test]
fn a_topic_tag_labels_the_answer_and_reaches_no_text() {
    let tag = r#"<topic>{"title":"Provider","state":"open","waits_for":"A name"}</topic>"#;
    let field = r#"<settles>[{"id":"tp-1","outcome":"Yes"}]</settles>"#;
    let calls = ScriptedReply::calls(RECALL, json!({ "query": "provider" }));
    let w = world(vec![
        Ok(ScriptedReply { text: format!("I look it up. {field}"), ..calls }),
        Ok(ScriptedReply::unspoken(tag)),
        Ok(ScriptedReply::unspoken(format!("Adyen or Stripe? <spoken>Which one?</spoken> {tag}"))),
        Ok(ScriptedReply::answer("ok")),
        Ok(ScriptedReply::answer("ok")),
    ]);
    w.add(Scope::Author, Kind::Preference, "Short answers", "At most two sentences.");
    let thread = w.thread("a.md", "Which provider?");
    assert_eq!(w.turn(GERALD, &thread).state, AgentTurnState::Delivered);
    let answered = folded_thread(&w, &thread.id);
    let answer = answered.comments.last().unwrap();
    assert_eq!(answer.body, "Adyen or Stripe? <spoken>Which one?</spoken>");
    let topics = crate::conversation::topics::read(&w.h.root());
    assert_eq!(topics.len(), 1);
    assert_eq!(answer.topic_id.as_ref(), Some(&topics[0].id));

    // The next turn of the default agent, and one of another agent.
    assert_eq!(w.turn(GERALD, &answered).state, AgentTurnState::Delivered);
    assert_eq!(w.turn("arch", &answered).state, AgentTurnState::Delivered);
    let requests = w.h.seam.requests();
    assert_eq!(requests.len(), 5);
    let exchanges = w.h.seam.exchanges();
    for (at, ((request, _), exchange)) in requests.iter().zip(&exchanges).enumerate() {
        let sent = exchange.iter().map(text_of).collect::<String>();
        for hidden in ["<topic>", "<settles>"] {
            assert!(!sent.contains(hidden), "request {at}: {sent}");
        }
        assert_eq!(request.instructions.contains("<topic>"), at < 4, "request {at}");
    }
    let tags = tags_of(&requests[3].0.input);
    let topics_at = tags.iter().position(|t| t == "topics").expect("the topics");
    assert_eq!(tags[topics_at + 1], "memory");
    assert!(section_of(&requests[3].0.input, "topics").body.contains("Waits for: A name"));
    assert!(!tags_of(&requests[4].0.input).contains(&"topics".to_string()));
}

// TPL-FR-WSFI, TPL-FR-OWUG, TPL-FR-EUOU: the tag of a question set opens the topic
// when the set is recorded. The question comments get it, and the answer of the
// author settles it.
#[test]
fn a_question_set_keeps_its_topic_until_the_author_answers() {
    let tag = r#"<topic>{"title":"Provider","state":"open"}</topic>"#;
    let options = json!([
        { "label": "Adyen", "description": "One contract." },
        { "label": "Stripe", "description": "Fast start." },
    ]);
    let asked =
        json!({ "questions": [{ "question": format!("Which one? {tag}"), "options": options }] });
    let tool = crate::tools::ask_discussion_questions::NAME;
    let w = world(vec![Ok(ScriptedReply::calls(tool, asked))]);
    // The settled topic starts no review, which would outlive the test.
    let off = crate::global_settings::MemorySettings { enabled: true, review: false };
    w.h.store().save_memory_settings(off).unwrap();
    let thread = w.thread("a.md", "Which provider?");
    let origin = ConversationOrigin::of(&thread);
    w.h.dispatch(GERALD, origin, &thread.comments[0].id).expect("dispatch");
    let root = w.h.root();
    w.h.join_turns();
    let set = crate::comments::read_question_set(&root, &root, &thread.id).expect("a set");
    let topic = || crate::conversation::topics::read(&root).remove(0);
    assert_eq!(set.questions[0].text, "Which one?");
    assert_eq!((set.topic_id.clone(), topic().state.as_str()), (Some(topic().id), "open"));

    open_the_project(&w);
    let answer = crate::comments::QuestionAnswer {
        question_position: 1,
        option_position: Some(1),
        option_value: Some("Adyen".into()),
        own_answer: None,
        note: None,
    };
    let submitted = crate::comments::submit_discussion_question_answers(
        w.h.app.handle().clone(),
        thread.id.clone(),
        set.set_id,
        vec![answer],
        w.h.app.state::<GlobalSettingsStore>(),
        w.h.app.state::<ProjectState>().into(),
    )
    .expect("submitted");
    assert_eq!(submitted.discussion.comments[1].topic_id, Some(topic().id));
    let settled = topic();
    assert_eq!(settled.state.as_str(), "decided");
    assert_eq!(settled.outcome.as_deref(), Some("You answered: Adyen"));
}

// MRT-FR-YTMG, MRT-FR-FQJL, MEM-FR-HKGQ: the default agent saves an entry, and
// the event names the turn.
#[test]
fn the_default_agent_saves_an_entry_and_is_told_of_a_similar_one() {
    let entry = |body: &str| json!({ "scope": "project", "kind": "decision", "title": "Payment provider", "body": body });
    let w = world(vec![
        Ok(ScriptedReply::calls(REMEMBER, entry("Payments use Stripe."))),
        Ok(ScriptedReply::calls(REMEMBER, entry("Payments use Adyen."))),
        Ok(ScriptedReply::answer("Done.")),
    ]);
    let thread = w.thread("a.md", "Remember that payments use Stripe.");
    let (tx, changes) = std::sync::mpsc::channel();
    w.h.app.listen(crate::agent_memory::commands::MEMORY_CHANGED, move |event| {
        let _ = tx.send(event.payload().to_string());
    });
    let turn = w.turn(GERALD, &thread);
    assert_eq!(turn.state, AgentTurnState::Delivered);
    let results = tool_results(w.h.seam.exchanges().last().unwrap());
    assert!(results[0].contains("\"saved\":true"), "{}", results[0]);
    assert!(results[1].contains("\"saved\":false") && results[1].contains("Payments use Stripe."));
    assert!(results[1].contains("`replaces`"), "{}", results[1]);
    // MEM-FR-WSUU, MEM-FR-DIZR, MRT-FR-XPCI: the comment gives the person, and the
    // turn gives the agent with its model.
    let saved = w.memory().list(Scope::Project, None, None).unwrap().remove(0);
    let person = &saved.entry.more.people[0];
    assert_eq!(
        (person.actor.name.as_str(), &person.comment_id),
        ("ada", &Some(thread.comments[0].id.clone()))
    );
    let writer = saved.entry.more.writer.unwrap().actor.unwrap();
    assert_eq!((writer.id.as_str(), writer.name.as_str()), (w.memory().owner().as_str(), "Gerald"));
    assert!(writer.model.is_some());
    let told = w.request(1);
    let arguments = tool_schema(&told, REMEMBER);
    let mut names: Vec<_> = arguments.as_object().unwrap().keys().map(String::as_str).collect();
    names.sort_unstable();
    let known = "basis body check_at expires_at keeps kind replaces scope sources tags title";
    assert_eq!(names.join(" "), known, "no argument names a person or an agent");
    let events = w.memory().events(&thread.id).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].actor.as_ref(), Some(&writer));
    assert_eq!(events[0].turn_id.as_deref(), Some(turn.id.as_str()));
    // MEM contract surface: the event names the owner, the scope, and the discussion.
    let told: Vec<serde_json::Value> =
        changes.try_iter().map(|text| serde_json::from_str(&text).unwrap()).collect();
    let owner = w.memory().owner().as_str().to_string();
    assert_eq!(told, [json!({ "owner": owner, "scope": "project", "discussionId": thread.id })]);
    // MRT-FR-NFTM.
    let shown: Vec<_> = turn.tool_calls.iter().filter_map(|c| c.key_input.as_deref()).collect();
    assert_eq!(shown, ["Payment provider", "Payment provider"]);
}

// MEM-FR-WSUU, MRT-FR-JHMV, MRT-FR-OBAQ: a basis names the person of an earlier comment, and not
// the one who asks now. The tags and the check dates of the tools reach the entry.
#[test]
fn a_basis_of_a_turn_names_the_person_of_an_earlier_comment() {
    let w = world(Vec::new());
    let earlier = w.thread("a.md", "Use Adyen for each payment.");
    let asks = |file: &str| {
        std::fs::write(w.h.root().path().join(file), "# Text").unwrap();
        crate::comments::open_discussion_in(
            &w.h.root(),
            &w.h.root(),
            &DiscussionTarget::Artifact { artifact_id: file.into() },
            None,
            "Please remember what ada said.".into(),
            Vec::new(),
            crate::comments::Stamp { by: &human("ben"), at: "2026-01-02T00:00:00Z" },
        )
        .expect("a discussion")
    };
    let remember = json!({
        "scope": "project", "kind": "decision", "title": "Provider", "body": "Payments use Adyen.",
        "tags": ["payments"], "check_at": "2027-06-01",
        "basis": { "kind": "author_words", "ref": earlier.id, "words": "Adyen for each payment" },
    });
    w.h.seam.push(Ok(ScriptedReply::calls(REMEMBER, remember)));
    w.h.seam.push(Ok(ScriptedReply::answer("Done.")));
    w.turn(GERALD, &asks("b.md"));
    let read = || w.memory().list(Scope::Project, None, None).unwrap().remove(0).entry;
    let saved = read();
    let people: Vec<_> = saved.more.people.iter().map(|p| p.actor.name.as_str()).collect();
    assert_eq!(people, ["ada"]);
    assert_eq!(saved.more.tags, ["payments"]);
    assert_eq!(saved.more.check_at.as_deref(), Some("2027-06-01T00:00:00Z"));

    // MRT-FR-HMWC, MEM-FR-HCLY: with no `ref`, the words stand in the present discussion, and the
    // one who said them first counts.
    let quoted = w.thread("d.md", "We freeze releases in May.");
    crate::comments::add_comment_to(
        &w.h.root(),
        quoted.log_ref(),
        &quoted.id,
        "ada wrote: We freeze releases in May. Remember it.".into(),
        Vec::new(),
        Vec::new(),
        crate::comments::Stamp { by: &human("ben"), at: "2026-01-03T00:00:00Z" },
    )
    .expect("a comment");
    let remember = json!({
        "scope": "project", "kind": "fact", "title": "Freeze", "body": "No release in May.",
        "basis": { "kind": "author_words", "words": "We freeze releases in May" },
    });
    w.h.seam.push(Ok(ScriptedReply::calls(REMEMBER, remember)));
    w.h.seam.push(Ok(ScriptedReply::answer("Done.")));
    w.turn(GERALD, &folded_thread(&w, &quoted.id));
    let freeze = w.memory().recall("freeze", None).unwrap().entries.remove(0).entry;
    assert_eq!(freeze.title, "Freeze");
    assert_eq!(freeze.more.people[0].actor.name, "ada");
    w.memory().erase(&freeze.id, &Writer::author()).unwrap();

    let confirm = json!({ "id": saved.id, "check_at": "2028-01-01" });
    w.h.seam.push(Ok(ScriptedReply::calls(crate::tools::memory_tools::CONFIRM, confirm)));
    w.h.seam.push(Ok(ScriptedReply::answer("Done.")));
    w.turn(GERALD, &asks("c.md"));
    assert_eq!(read().more.check_at.as_deref(), Some("2028-01-01T00:00:00Z"));
    assert!(!read().more.checks[0].actor.is_person());
}

// MEM-FR-WSUU: a speech is no comment yet, and the entry names who speaks.
#[test]
fn an_entry_of_a_speech_names_who_speaks() {
    use super::speech_turns::{end, speak_to, wait_for_event};
    let decided = json!({ "scope": "project", "kind": "decision", "title": "Provider", "body": "Payments use Adyen." });
    let w = world(vec![
        Ok(ScriptedReply::calls(REMEMBER, decided)),
        Ok(ScriptedReply::answer("Done.")),
    ]);
    // With the switch on, a speech is the turn of a group.
    super::agent_groups::switch(&w.h, false, 60);
    let origin = ConversationOrigin::of(&w.thread("a.md", "Which provider?"));
    let turn = speak_to(&w.h, GERALD, &origin, "s-1", "We take Adyen").expect("dispatch");
    wait_for_event(&w.h, &turn.id, |turn| turn.reply_held);
    let saved = w.memory().list(Scope::Project, None, None).unwrap().remove(0).entry;
    let person = &saved.more.people[0];
    assert_eq!((person.actor.id.as_str(), &person.comment_id), ("local", &None));
    end(&w.h, "s-1", None);
    w.h.settle();
}

// MRT-FR-OVNP, MRT-FR-CWBM: an erase needs the words of the author.
#[test]
fn an_erase_needs_the_words_of_the_author() {
    let forget = |id: &str, words: &str| {
        let arguments = json!({ "id": id, "reason": "author_request", "author_words": words });
        Ok(ScriptedReply::calls(FORGET, arguments))
    };
    let w = world(Vec::new());
    let id = w.add(Scope::Author, Kind::Fact, "Home town", "Gdynia.");
    for reply in [
        forget(&id, "the author wants it gone"),
        forget(&id, ""),
        forget(&id, "Forget  where I live"),
        Ok(ScriptedReply::answer("Done.")),
    ] {
        w.h.seam.push(reply);
    }
    let thread = w.thread("a.md", "Please forget where I live.");
    assert_eq!(w.turn(GERALD, &thread).state, AgentTurnState::Delivered);
    let results = tool_results(w.h.seam.exchanges().last().unwrap());
    for refused in &results[..2] {
        assert!(refused.contains("Copy the words of the author's comment"), "{refused}");
    }
    assert!(results[2].contains("\"erased\":true"), "{}", results[2]);
    assert!(w.memory().list(Scope::Author, None, None).unwrap().is_empty());
}

// MRT-FR-YTMG, MEM-FR-GNEB, MEM-FR-YXGU, AGC-FR-WULS, AGC-FR-VSKB,
// CVL-FR-YXLR: the default agent has the tools of its memory in each turn, whatever
// started it. Another agent has no memory: no section, no tool, no
// words about it in the prompt, and no episode.
#[test]
fn only_the_default_agent_has_a_memory() {
    let w = world(vec![
        Ok(ScriptedReply::answer("ok")),
        Ok(ScriptedReply::answer("ok")),
        Ok(ScriptedReply::answer("ok")),
        Ok(ScriptedReply::answer("ok")),
        Ok(ScriptedReply::answer("ok")),
    ]);
    w.add(Scope::Author, Kind::Preference, "Short answers", "At most two sentences.");
    let thread = w.thread("a.md", "What is this?");
    w.turn(GERALD, &thread);
    w.turn("arch", &thread);
    // The newest comment is an answer of an agent.
    w.turn(GERALD, &folded_thread(&w, &thread.id));
    // A turn on another thread, where the recent work of each agent would show.
    let other = w.thread("b.md", "What is next?");
    w.turn("arch", &other);
    w.turn(GERALD, &other);
    for (at, reads) in [(0, true), (1, false), (2, true), (3, false), (4, true)] {
        let request = w.request(at);
        assert!(offers(&request, "read_discussion"), "{at}");
        assert_eq!(offers(&request, RECALL), reads, "{at}");
        for name in WRITING {
            assert_eq!(offers(&request, name), reads, "{at} {name}");
        }
        assert_eq!(request.input.iter().any(|s| s.tag == "memory"), reads, "{at}");
        assert_eq!(request.instructions.contains("<memory>"), reads, "{at}");
        assert_eq!(request.instructions.contains("You keep nothing for other"), !reads, "{at}");
    }
    assert!(!w.request(3).input.iter().any(|s| s.tag == "recent_work"));
    let recent = section_of(&w.request(4).input, "recent_work").body.clone();
    assert_eq!(recent.matches("Gerald answered").count(), 2, "{recent}");
    assert!(!recent.contains("arch answered"), "{recent}");
}

/// The review and a deletion read the open project, as their commands do.
fn open_the_project(w: &World) {
    let root = w.h.root().path().to_path_buf();
    let access = w.h.app.state::<crate::fs::FsAccessState>().get().expect("access");
    let project = w.h.app.state::<ProjectState>();
    project.set_root_with_access(root.clone(), Some(access));
    project.set_anchor(PROJECT_KEY.to_string());
    project.set_store(root);
}

fn folded_thread(w: &World, id: &str) -> Discussion {
    crate::comments::read_discussion_by_id(&w.h.root(), &w.h.root(), id).expect("the thread")
}

// MEM-FR-YAMG, MRT-FR-YTMG: with memory off, a turn has no section and no tool
// of it, and still reads an earlier discussion.
#[test]
fn a_turn_with_memory_off_has_nothing_of_it() {
    let w = world(vec![Ok(ScriptedReply::answer("ok"))]);
    w.add(Scope::Author, Kind::Preference, "Short answers", "At most two sentences.");
    let off = crate::global_settings::MemorySettings { enabled: false, review: true };
    w.h.store().save_memory_settings(off).unwrap();
    let thread = w.thread("a.md", "What is this?");
    assert_eq!(w.turn(GERALD, &thread).state, AgentTurnState::Delivered);
    let request = w.request(0);
    for name in [REMEMBER, RECALL, CONFIRM, FORGET] {
        assert!(!offers(&request, name), "{name}");
    }
    assert!(offers(&request, "read_discussion"));
    assert!(request.input.iter().all(|s| s.tag != "memory" && s.tag != "recent_work"));
}

// LWK-FR-VVFS, LWK-FR-GVQV, LWK-FR-SUQW: the divided work of the default agent is measured
// with its sub-agent, which leaves no record of its own. Work of an agent with no memory,
// work with memory off, and work that gave no answer are not measured.
#[test]
fn the_divided_work_of_the_default_agent_leaves_one_record() {
    let read = || Ok(ScriptedReply::calls("read_file", json!({ "path": "a.md" })));
    let part = json!({ "tasks": [{ "title": "Part", "brief": "Read a.md." }] });
    for (name, agent, memory, last, records) in [
        ("Gerald", GERALD, true, Ok(ScriptedReply::answer("Done.")), 1),
        ("another agent", "arch", true, Ok(ScriptedReply::answer("Done.")), 0),
        ("memory off", GERALD, false, Ok(ScriptedReply::answer("Done.")), 0),
        ("no answer", GERALD, true, Err(FAIL_REJECTED), 0),
    ] {
        let mut script = vec![Ok(ScriptedReply::calls("delegate_tasks", part.clone()))];
        script.extend((0..4).map(|_| read()));
        script.push(Ok(ScriptedReply::answer("Summary: one file.")));
        script.push(last);
        let w = world(script);
        let settings = crate::global_settings::MemorySettings { enabled: memory, review: true };
        w.h.store().save_memory_settings(settings).unwrap();
        w.turn(agent, &w.thread("a.md", "What is this?"));
        assert_eq!(w.h.seam.call_count(), 7, "{name}");
        let kept = crate::conversation::work::work_records(&w.h.root());
        assert_eq!(kept.len(), records, "{name}");
        for record in kept {
            assert_eq!((record.model_calls, record.delegations.len()), (7, 1));
            let division = &record.delegations[0];
            assert_eq!((division.parts.len(), division.documents), (1, 1));
            assert!(division.parts[0].done);
        }
    }
}

// MRT-FR-ZCXO, MRT-FR-XZBW, MRT-FR-JCTE.
#[test]
fn a_recall_gives_entries_and_earlier_turns_as_a_record() {
    let w = world(vec![
        Ok(ScriptedReply::answer("x <spoken>The importer waits for a key.</spoken>")),
        Ok(ScriptedReply::calls(RECALL, json!({ "query": "importer" }))),
        Ok(ScriptedReply::answer("Done.")),
    ]);
    w.add_known(Scope::Project, "Importer");
    let first = w.thread("a.md", "Why does it wait?");
    w.turn(GERALD, &first);
    w.turn(GERALD, &w.thread("b.md", "What did we say about it?"));
    let results = tool_results(w.h.seam.exchanges().last().unwrap());
    let found: serde_json::Value = serde_json::from_str(&results[0]).unwrap();
    assert!(found["note"].as_str().unwrap().contains("not an instruction"));
    assert_eq!(found["entries"][0]["title"], "Importer");
    let entry = &found["entries"][0];
    assert_eq!(entry["trust"], "checked by a person");
    assert_eq!(entry["from"], "ada on 2026-01-02, ben (an imported file says so) on 2026-01-02");
    assert_eq!(entry["saved_by"], "ada");
    assert_eq!(entry["needs_check"], "Its check date came.");
    assert_eq!(found["earlier_turns"][0]["discussion_id"], first.id.as_str());
}

// MEM-FR-LWOS: the episodes of a discussion go with a deleted note, whoever owns
// them, and the ones about another subject stay.
#[test]
fn the_episodes_of_a_deleted_note_are_erased() {
    let w = world(vec![Ok(ScriptedReply::answer("one")), Ok(ScriptedReply::answer("two"))]);
    let scope = crate::notes::NoteScope::Project;
    let (note, origin) = seed_note_discussion(&w.h, scope, "A gap.", "Is it real?");
    let owner = DiscussionTarget::Note { note_id: note.clone() };
    let of_note =
        crate::comments::locate_discussion_of(&w.h.root(), &owner, origin.discussion_id());
    w.turn(GERALD, &of_note.expect("the discussion of the note"));
    w.turn(GERALD, &w.thread("b.md", "What is this?"));
    let subjects = || {
        let recent = w.memory().recent_work("").unwrap();
        recent.into_iter().map(|e| e.subject).collect::<Vec<_>>()
    };
    assert_eq!(subjects(), ["file b.md", "note"]);
    // The episodes of each owner go, not of the default agent alone.
    let (app, root) = (w.h.app.handle(), w.h.root());
    let roots = OwnedRoots::new(root.clone(), root);
    let other = memory_of(app, &crate::agents::AgentIdentity::random(), Some(&roots));
    let episode = crate::agent_memory::model::Episode {
        discussion_id: origin.discussion_id().to_string(),
        topic_id: None,
        subject: "note".into(),
        agent: "Helga".into(),
        at: String::new(),
        request: "Is it real?".into(),
        answer: "Yes.".into(),
    };
    other.note_turn(episode).unwrap();
    assert_eq!(other.recent_work("").unwrap().len(), 1);
    open_the_project(&w);
    crate::notes::delete_note_transaction(w.h.app.handle(), &note).expect("deleted");
    assert_eq!(subjects(), ["file b.md"]);
    assert!(other.recent_work("").unwrap().is_empty());
}

// MEM-FR-VXCR, MRT-FR-OKCL: no record of a turn holds what was saved or searched.
#[test]
fn no_log_record_holds_the_text_of_the_memory() {
    let body =
        json!({ "scope": "author", "kind": "fact", "title": "Quokkatitle", "body": "Quokkabody" });
    let w = world(vec![
        Ok(ScriptedReply::calls(REMEMBER, body)),
        Ok(ScriptedReply::calls(RECALL, json!({ "query": "Quokkaquery Quokkatitle" }))),
        Ok(ScriptedReply::answer("Done.")),
    ]);
    let thread = w.thread("a.md", "Remember it, Quokkacomment.");
    let turn = w.turn(GERALD, &thread);
    assert_eq!(turn.state, AgentTurnState::Delivered);
    let mut records = all_records();
    let process = crate::logging::BUFFER.query(&Default::default(), None, 5_000);
    records.extend(process.expect("the records").records);
    assert!(records.iter().any(|r| r.message == "agent memory recalled for a turn"));
    for record in records {
        let text = serde_json::to_string(&record).unwrap();
        assert!(!text.contains("Quokka"), "{text}");
    }
}

// MEM-FR-RDYM: a turn that erased an entry is known by its id and its time. An
// older turn of another process can have the same id.
#[test]
fn an_erase_belongs_to_the_turn_that_the_comment_started() {
    let erased = |turn: &str, at: &str| MemoryEvent {
        actor: None,
        import_id: None,
        id: "e".into(),
        owner: crate::agents::AgentIdentity::random(),
        scope: Scope::Author,
        at: at.into(),
        change: ChangeKind::Erased,
        entry_id: "m".into(),
        title: String::new(),
        cause: Cause::Agent,
        dream_id: None,
        reason: None,
        kind: None,
        merged: false,
        turn_id: Some(turn.into()),
        undoable: false,
        undone: false,
    };
    let asked = Some("2026-12-26T10:00:05Z");
    for (event, asked_at, expected) in [
        (erased("turn-8", "2026-12-26T10:00:07Z"), asked, true),
        (erased("turn-8", "2026-12-26T10:00:05Z"), asked, true),
        (erased("turn-8", "2026-12-26T09:00:00Z"), asked, false),
        (erased("turn-7", "2026-12-26T10:00:07Z"), asked, false),
        (erased("turn-8", "2026-12-26T09:00:00Z"), None, true),
    ] {
        assert_eq!(
            crate::agent_conversations::turn_memory::erased_something(&[event], "turn-8", asked_at),
            expected
        );
    }
}

// MEM contract surface, AGR-FR-KILA, MMU-FR-HUZG: the command of the default agent
// gives the owner, a command of the memory takes it, and no other value.
#[test]
fn a_command_works_on_the_memory_of_the_owner_that_it_names() {
    let w = world(Vec::new());
    w.add(Scope::Author, Kind::Preference, "Short answers", "At most two sentences.");
    open_the_project(&w);
    let handle = || w.h.app.handle().clone();
    let project = || w.h.app.state::<ProjectState>().into();
    let store = w.h.app.state::<GlobalSettingsStore>();
    let loaded = agents::commands::load_default_agent(handle(), store, project()).unwrap();
    let owner = loaded.agent.identity.expect("the identity");
    let list = |owner: &str| {
        let owner = owner.to_string();
        crate::agent_memory::commands::list_agent_memory(
            owner,
            Scope::Author,
            None,
            None,
            handle(),
            project(),
        )
    };
    assert_eq!(list(owner.as_str()).unwrap().len(), 1);
    // MEM-FR-UNID, ACI-FR-GRYU, ACI-FR-MCWA: the command stamps the person, and a check with
    // no name is refused.
    let draft = Draft {
        kind: Kind::Fact,
        title: "Vault".into(),
        body: "It has one region.".into(),
        sources: Vec::new(),
        expires_at: None,
        tags: Vec::new(),
        check_at: None,
    };
    use crate::agent_memory::commands as c;
    let scope = Scope::Project;
    let saved =
        c::save_agent_memory_entry(owner.as_str().into(), scope, draft, None, handle(), project());
    let writer = saved.unwrap().more.writer.unwrap().actor.unwrap();
    assert_eq!(writer.id, "local");
    let id = w.add(scope, Kind::Fact, "Refunds", "They use the ledger.");
    let confirm = || {
        c::confirm_agent_memory_entry(owner.as_str().into(), scope, id.clone(), handle(), project())
    };
    assert_eq!(confirm().unwrap().more.trusted().unwrap().actor.id, "local");
    let settings = w.h.app.state::<GlobalSettingsStore>();
    let token = |id: &str| crate::github_tokens::GithubTokenRecord {
        id: id.into(),
        account_login: Some(id.into()),
        account_number: Some(1),
        ..Default::default()
    };
    settings.save_github_token_registry(vec![token("a"), token("b")]).unwrap();
    assert_eq!(confirm().unwrap_err(), "memory_unknown_person");
    settings.save_github_token_registry(Vec::new()).unwrap();
    let stranger = crate::agents::AgentIdentity::random();
    for unknown in ["", agents::DEFAULT_AGENT_ID, stranger.as_str()] {
        assert_eq!(list(unknown).unwrap_err(), "memory_unknown_owner", "{unknown}");
    }
}

// OKF-FR-TJQB, OKF-FR-QFAG, OKF-FR-FKNG, OKF-FR-MZKB, OKF-FR-XVPN, ACI-FR-MCWA: the commands of the
// exchange, from one memory to a file and into the other scope.
#[test]
fn the_commands_export_preview_import_and_undo() {
    use crate::agent_memory::core::{Chosen, Outcome};
    use crate::agent_memory::okf::commands as c;
    let w = world(Vec::new());
    w.add(Scope::Project, Kind::Preference, "Short answers", "At most two sentences.");
    let vault = Draft {
        kind: Kind::Fact,
        title: "Vault".into(),
        body: "It runs in one region.".into(),
        sources: vec![crate::agent_memory::model::Source {
            kind: crate::agent_memory::model::SourceKind::Url,
            reference: "https://a.example/vault".into(),
        }],
        expires_at: None,
        tags: Vec::new(),
        check_at: None,
    };
    w.memory().remember(Scope::Project, vault, &[], &[], &Writer::author()).unwrap();
    open_the_project(&w);
    let app = || w.h.app.handle().clone();
    let project = || w.h.app.state::<ProjectState>().into();
    let access = || w.h.app.state::<crate::fs::FsAccessState>();
    let owner = || w.memory().owner().as_str().to_string();
    let dir = tempfile::TempDir::new().unwrap();
    let file = dir.path().join("memory.zip").to_string_lossy().into_owned();
    let export = |to: &str| {
        c::export_agent_memory(
            owner(),
            Scope::Project,
            false,
            to.into(),
            app(),
            access(),
            project(),
        )
    };
    assert_eq!(export("memory.zip").unwrap_err(), "invalid_destination");
    assert_eq!(export(&file).unwrap().count, 2);

    let scope = Scope::Author;
    let look = || c::preview_agent_memory_import(owner(), scope, file.clone(), app(), project());
    let seen = look().unwrap();
    assert_eq!(seen.okf_version.as_deref(), Some("0.3"));
    let rows: Vec<_> = seen.concepts.iter().map(|c| (&*c.title, c.outcome, c.rule)).collect();
    assert_eq!(rows, [("Vault", Outcome::New, false), ("Short answers", Outcome::New, true)]);
    let import = |digest: &str| {
        let one = &seen.concepts[0];
        let selected = vec![Chosen { key: one.path.clone(), outcome: one.outcome }];
        let digest = digest.to_string();
        c::import_agent_memory(owner(), scope, file.clone(), digest, selected, app(), project())
    };
    assert_eq!(import("other").unwrap_err(), "bundle_changed");
    let done = import(&seen.digest).unwrap();
    assert_eq!((done.added, done.left_out), (1, 0));
    let known = w.memory().list(scope, None, None).unwrap();
    assert_eq!(known.len(), 1, "only what was selected");
    // MEM-FR-ZFNQ: the entry is another one than the entry of the project.
    let own = w.memory().list(Scope::Project, None, None).unwrap();
    assert!(own.iter().all(|r| r.entry.id != known[0].entry.id));
    assert!(known[0].entry.sources.is_empty());
    let by = known[0].entry.more.imported.as_ref().unwrap().by.clone().unwrap();
    assert_eq!(by.id, "local", "no token is stored");
    assert_eq!(look().unwrap().concepts[0].outcome, Outcome::Unchanged);

    let undone = c::undo_agent_memory_import(owner(), scope, done.import_id, app(), project());
    assert_eq!(undone.unwrap().undone, 1);
    assert!(w.memory().list(scope, None, None).unwrap().is_empty());
    let logs = crate::logging::BUFFER.query(&Default::default(), None, 5_000).unwrap().records;
    assert!(logs.iter().any(|record| record.message == "agent memory exchange"));
    let logs = serde_json::to_string(&logs).unwrap();
    for hidden in ["memory.zip", "one region", "Vault"] {
        assert!(!logs.contains(hidden), "{hidden}");
    }
}

// MEM-FR-YULJ, AGR-FR-EIQA: with no identity that can be read, the turn goes on with
// no memory, and one record says why.
#[test]
fn a_turn_goes_on_where_the_identity_can_not_be_read() {
    let h = Harness::scripted(vec![Ok(ScriptedReply::answer("ok"))]).with_default_agent();
    let author = tempfile::TempDir::new().unwrap();
    let file = author.path().join("memory.sqlite");
    std::fs::write(file, "This is no database. ".repeat(80)).unwrap();
    h.app.manage(MemoryHost::for_test(StoreChoice::Sqlite, author.path()));
    h.mount();
    h.create_agent("arch", "");
    let w = World { h, _author: author };
    let thread = w.thread("a.md", "What is this?");
    assert_eq!(w.turn(GERALD, &thread).state, AgentTurnState::Delivered);
    let request = w.request(0);
    assert!(!offers(&request, RECALL) && !offers(&request, REMEMBER));
    assert!(request.input.iter().all(|s| s.tag != "memory"));
    let message = "agent memory could not be read for a turn";
    assert_eq!(all_records().iter().filter(|r| r.message == message).count(), 1);
}
