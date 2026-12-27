//! The spend of a turn on a `factory` target (`FDS-factory-discussions.md`
//! FDS-FR-KBFS; `SPL-spend-and-limits.md` SPL-FR-QAOP, SPL-FR-MKSC).

use super::*;
use crate::comments::FactorySurface;

/// A provider that reports the tokens of each call, and the cost where set.
struct ReportingTokens(Option<f64>);

impl CompletionSeam for ReportingTokens {
    fn complete(
        &self,
        _request: &AgentRequest,
        _exchange: &[rig::completion::Message],
        _endpoint: &AiApiCall,
        _timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        Ok(ModelReply {
            text: said("The queue holds two items."),
            prompt_tokens: Some(120),
            output_tokens: Some(30),
            reported_money: self.0,
            ..Default::default()
        })
    }
}

/// Run one `factory` turn on a provider that reports `money`, and answer the
/// harness, the discussion, the spend records of the project, and the folder that
/// holds them.
fn factory_turn(
    money: Option<f64>,
) -> (
    Harness,
    crate::comments::Discussion,
    Vec<crate::factory::spend::model::SpendRecord>,
    tempfile::TempDir,
) {
    let h = Harness::with_patient_seam(Box::new(ReportingTokens(money))).with_default_agent();
    h.mount();
    h.create_agent("arch", "");
    let app = h.app.handle().clone();
    // The spend ledger is in the Factory folder of the open project.
    let store = tempfile::tempdir().expect("store root");
    let store_root = std::fs::canonicalize(store.path()).expect("a real directory");
    app.manage(crate::graduation::GraduationState::rooted_at(store_root.clone()));
    let root = h.root().path().to_path_buf();
    let access_state = app.state::<crate::fs::FsAccessState>();
    access_state.install_for_worktree_and(&root, &store_root).expect("an instance");
    let access = access_state.get().expect("access");
    let project = app.state::<ProjectState>();
    project.set_root_with_access(root.clone(), Some(access));
    project.set_anchor(root.to_string_lossy().into_owned());
    project.set_store(root);
    let thread = crate::comments::open_discussion_unchecked(
        &h.root(),
        &DiscussionTarget::Factory { surface: FactorySurface::Floor, subject: None },
        None,
        "@arch what waits?".into(),
        Vec::new(),
        &human("ada"),
        "2026-03-01T10:00:00Z",
    )
    .expect("a discussion");
    let turn = h
        .dispatch("arch", ConversationOrigin::of(&thread), &thread.comments[0].id)
        .expect("dispatch");
    let ended = wait_for_terminal(&h, &turn.id);
    assert_eq!(ended.state, AgentTurnState::Delivered, "{ended:?}");
    crate::statistics::wait_for_writer();

    let home = crate::factory::orchestrator::store::home(&app).expect("factory home");
    let records = crate::factory::spend::ledger::read_records(&home);
    (h, thread, records, store)
}

// FDS-FR-KBFS, SPL-FR-QAOP, SPL-FR-MKSC: the provider-reported usage of a
// `factory` turn reaches the spend ledger as a `discussion` record of the
// conversation, which names no item and counts in the project scope alone.
// The provider reported no cost, so the record holds no money. The turn
// records no draft statistics.
#[test]
fn a_factory_turn_records_its_usage_as_discussion_spend() {
    let (h, thread, records, _store) = factory_turn(None);
    assert_eq!(records.len(), 1, "{records:?}");
    let record = &records[0];
    assert_eq!(record.turn, crate::factory::spend::model::TurnKind::Discussion);
    assert_eq!(record.conversation_id.as_deref(), Some(thread.id.as_str()));
    assert_eq!((record.item_id.as_deref(), record.run_id.as_deref()), (None, None));
    assert_eq!((record.milestone.as_deref(), record.release.as_deref()), (None, None));
    assert_eq!((record.input, record.output, record.money), (120, 30, None));
    let scope = crate::factory::spend::model::SpendScope::Project;
    let project_spend = crate::factory::spend::model::spend_of(&records, &scope, &[]);
    assert_eq!((project_spend.tokens.input, project_spend.tokens.output), (120, 30));
    assert!(!h.root().is_dir(crate::statistics::STATISTICS_REL), "no draft statistics");
    // CMS-FR-HBDL: the answer keeps the tokens of its turn, and the question has none.
    let held = crate::comments::locate_discussion_of(&h.root(), &thread.target, &thread.id);
    let usage: Vec<_> = held.unwrap().comments.into_iter().map(|c| c.facts.usage).collect();
    let told = crate::comments::AnswerUsage { input: 120, cached_input: 0, output: 30 };
    assert_eq!(usage, [None, Some(told)]);
}

// FDS-FR-KBFS, SPL-FR-MKSC: where the provider reports the cost of the call,
// the discussion record holds that money in US dollars.
#[test]
fn a_factory_turn_records_the_money_the_provider_reported() {
    let (_h, _thread, records, _store) = factory_turn(Some(0.25));
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].money, Some(0.25));
}

// MEM-FR-KWVT, SPL-FR-QAOP: the memory review of a Factory discussion, and of a
// topic of one, counts in the spend, also where its reply can not be read. The
// review of a discussion about a file does not.
#[test]
fn a_memory_review_of_a_factory_discussion_is_discussion_spend() {
    use crate::agent_conversations::{review_in_background, review_topic_in_background};
    use crate::agent_memory::{MemoryHost, StoreChoice};
    let (h, thread, _, _store) = factory_turn(None);
    let author = tempfile::tempdir().expect("the folder of the author");
    h.app.manage(MemoryHost::for_test(StoreChoice::InMemory, author.path()));
    let app = h.app.handle().clone();
    let root = h.root();
    std::fs::write(root.path().join("a.md"), "# Text").unwrap();
    let about_a_file = crate::comments::open_discussion_unchecked(
        &root,
        &DiscussionTarget::Artifact { artifact_id: "a.md".into() },
        None,
        "What is this?".into(),
        Vec::new(),
        &human("ada"),
        "2026-03-01T10:00:00Z",
    )
    .expect("a discussion");
    let gerald = crate::comments::Participant::Agent {
        agent_id: agents::default_agent::DEFAULT_AGENT_ID.into(),
        handle: "Gerald".into(),
        model: None,
        title: None,
    };
    let answered = |mut discussion: Discussion| {
        let mut answer = discussion.comments[0].clone();
        answer.author = gerald.clone();
        discussion.comments.push(answer);
        discussion
    };
    let roots = || OwnedRoots::new(h.root(), h.root());
    let home = crate::factory::orchestrator::store::home(&app).expect("factory home");
    let spent = || crate::factory::spend::ledger::read_records(&home);

    let review = review_in_background(&app, roots(), answered(about_a_file));
    review.expect("a review").join().expect("its end");
    assert_eq!(spent().len(), 1, "only the turn: {:?}", spent());
    let review = review_in_background(&app, roots(), answered(thread.clone()));
    review.expect("a review").join().expect("its end");
    assert_eq!(spent().len(), 2, "{:?}", spent());

    crate::comments::append_agent_answer_with(
        &root,
        crate::comments::ThreadRef::factory_discussion(FactorySurface::Floor, None),
        &thread.id,
        "c-topic".into(),
        crate::comments::AnswerContent {
            body: "Sixty. <topic>{\"title\":\"Days\",\"state\":\"decided\"}</topic>".into(),
            attachments: Vec::new(),
            tool_calls: Vec::new(),
        },
        crate::comments::Stamp { by: &gerald, at: "2026-03-01T10:05:00Z" },
    )
    .expect("an answer");
    let topic = crate::conversation::topics::read(&root).pop().expect("the topic");
    let review = review_topic_in_background(&app, roots(), topic);
    review.expect("a review").join().expect("its end");
    let records = spent();
    assert_eq!(records.len(), 3, "{records:?}");
    for record in &records[1..] {
        assert_eq!(record.conversation_id.as_deref(), Some(thread.id.as_str()));
        assert_eq!((record.input, record.output), (120, 30));
    }
}

// SPL-FR-MKSC, FDS-FR-KBFS: the OpenRouter carrier takes the cost that
// OpenRouter reports for the call, and no cost where it reports none.
#[test]
fn the_openrouter_reply_carries_the_reported_cost() {
    let answer = |cost: Option<f64>| {
        let mut value = serde_json::json!({
            "id": "gen-1",
            "choices": [{
                "index": 0,
                "message": { "role": "assistant", "content": "Settled." },
                "finish_reason": "stop",
            }],
            "created": 0,
            "model": "m",
            "object": "chat.completion",
            "usage": { "prompt_tokens": 10, "completion_tokens": 2, "total_tokens": 12 },
        });
        if let Some(cost) = cost {
            value["usage"]["cost"] = serde_json::json!(cost);
        }
        let response: openrouter_rs::types::completion::CompletionsResponse =
            serde_json::from_value(value).expect("the fixture parses as an answer");
        reply_from_openrouter(&response, "m", 1)
    };
    assert_eq!(answer(Some(0.0125)).reported_money, Some(0.0125));
    assert_eq!(answer(None).reported_money, None);
}

// MNT-FR-YOAL, MNT-FR-MLLC, MNT-FR-OGSE, SPL-FR-QAOP: the triage of an event is one
// call that counts in the spend of the discussion. Its reply here is a sentence and no
// decision, so the agent looks at the event.
#[test]
fn the_triage_of_an_event_is_discussion_spend() {
    use crate::factory::maintainer::model::{Signal, SignalKind, SignalSubject};
    use crate::factory::maintainer::triage::{ask, Triage};
    let (h, thread, _, _store) = factory_turn(None);
    let signal = Signal {
        kind: SignalKind::ItemMerged,
        subject: SignalSubject::Floor,
        key: "merged:t1".into(),
        text: "t1 merged.".into(),
        retried: false,
    };
    let app = h.app.handle();
    assert_eq!(ask(app, &thread.target, &[signal], Some(&thread.id)), Triage::Act);
    let home = crate::factory::orchestrator::store::home(app).expect("factory home");
    let records = crate::factory::spend::ledger::read_records(&home);
    assert_eq!(records.len(), 2, "{records:?}");
    assert_eq!(records[1].conversation_id.as_deref(), Some(thread.id.as_str()));
    assert_eq!((records[1].input, records[1].output), (120, 30));
}
