//! The tool's validation and its contract surface (ADQ-FR-PVXK … ADQ-FR-ZBQH).
//!
//! The reservation itself is covered where it lives, in
//! `crate::comments::tests::question_sets`, which reaches a store without a
//! Tauri runtime.

use super::*;

/// A question whose options each carry the given label and a description
/// derived from it.
fn asked(question: &str, labels: &[&str]) -> AskedQuestion {
    AskedQuestion {
        question: question.into(),
        options: labels.iter().map(|label| option(label, &format!("Why {label}."))).collect(),
    }
}

fn option(label: &str, description: &str) -> AskedOption {
    AskedOption { label: label.into(), description: description.into() }
}

/// A label of `count` words, each `width` characters long, single-spaced.
fn words(count: usize, width: usize) -> String {
    vec!["w".repeat(width); count].join(" ")
}

fn asked_with(options: Vec<AskedOption>) -> AskedQuestion {
    AskedQuestion { question: "q?".into(), options }
}

/// ADQ-FR-PVXK, ADQ-FR-TWNS: a valid set normalizes with positions assigned in
/// the order the model wrote them, ascending from one.
#[test]
fn a_valid_set_takes_positions_in_the_order_it_was_written() {
    let questions =
        normalize(&[asked("first?", &["a", "b"]), asked("second?", &["c", "d", "e"])]).unwrap();

    assert_eq!(questions.len(), 2);
    assert_eq!(questions[0].position, 1);
    assert_eq!(questions[0].text, "first?");
    assert_eq!(questions[1].position, 2);
    assert_eq!(
        questions[1].options.iter().map(|o| (o.position, o.value.as_str())).collect::<Vec<_>>(),
        vec![(1, "c"), (2, "d"), (3, "e")],
    );
}

/// ADQ-FR-UGZQ, ADQ-FR-ZBQH: the spoken part goes out of each text before the
/// checks, so it takes no room of a limit. A text that is only a spoken part
/// keeps its words.
#[test]
fn no_text_of_a_set_keeps_a_spoken_part() {
    let long = format!("<spoken>{}</spoken>", "x ".repeat(QUESTION_LIMIT));
    let label = "x".repeat(LABEL_CHAR_LIMIT);
    for (written, kept) in [
        ("Which? <spoken>Three points.</spoken>".to_string(), "Which?"),
        ("<spoken> Which? </spoken>".into(), "Which?"),
        (format!("{label} {long}"), label.as_str()),
    ] {
        let set = normalize(&[asked_with(vec![option(&written, &written), option("b", "d")])]);
        let options = set.expect("valid").remove(0).options;
        assert_eq!(options[0].value, kept);
        assert_eq!(options[0].description.as_deref(), Some(kept));
        let set = normalize(&[asked(&written, &["a", "b"])]).expect("valid");
        assert_eq!(set[0].text, kept);
        assert_eq!(normalize_context(Some(&written)).unwrap().as_deref(), Some(kept));
    }
    let blank = normalize(&[asked("<spoken> </spoken>", &["a", "b"])]).unwrap_err();
    assert_eq!(blank, ToolRefusal::InvalidQuestion(SET_QUESTION_BLANK, 1));
}

/// ADQ-FR-PVXK: a set of no question and a set of more than ten questions are
/// each refused, retryably.
#[test]
fn a_set_outside_one_to_ten_questions_is_refused() {
    for count in [0, 11] {
        let set: Vec<AskedQuestion> = (0..count).map(|_| asked("q?", &["a", "b"])).collect();
        let refusal = normalize(&set).unwrap_err();
        assert_eq!(refusal, ToolRefusal::InvalidArguments(WRONG_QUESTION_SET_COUNT), "{count}");
        assert_eq!(refusal.kind(), rig::tool::ToolErrorKind::InvalidArgs, "{count}");
        assert!(refusal.retryable(), "{count}");
    }
}

/// ADQ-FR-PVXK, ADQ-FR-CJRM, ADQ-FR-ZBQH, ADQ-FR-LGKM: each broken rule
/// refuses the whole call, retryably, and names the question at fault, wherever
/// that question stands in the set. The word limit is checked before the
/// character limit, and any Unicode whitespace separates words.
#[test]
fn each_broken_rule_refuses_the_whole_call_and_names_its_question() {
    assert_eq!(LABEL_WORD_LIMIT, 7);
    assert_eq!(LABEL_CHAR_LIMIT, 50);
    let one = |bad: AskedOption| vec![asked_with(vec![option("a", "d"), bad])];
    let second = |bad: AskedOption| {
        vec![asked("first?", &["a", "b"]), asked_with(vec![option("a", "Fine."), bad])]
    };
    let third = |bad: AskedOption| {
        vec![
            asked("first?", &["a", "b"]),
            asked("second?", &["a", "b"]),
            asked_with(vec![option("fine", "d"), bad]),
        ]
    };
    let long_question = "x".repeat(QUESTION_LIMIT + 1);
    let long_label = "x".repeat(LABEL_CHAR_LIMIT + 1);
    let long_description = "x".repeat(DESCRIPTION_CHAR_LIMIT + 1);
    let mixed_spaces = words(LABEL_WORD_LIMIT + 1, 3).replacen(' ', "  ", 1).replacen(' ', "\t", 1);
    let unicode_spaces = "one\ntwo\u{00A0}three\u{3000}four five six seven eight";
    assert_eq!(unicode_spaces.split_whitespace().count(), LABEL_WORD_LIMIT + 1);
    let long_words_at_limit = words(LABEL_WORD_LIMIT, 10);
    assert!(long_words_at_limit.chars().count() > LABEL_CHAR_LIMIT);

    let blank_second =
        vec![asked("first?", &["a", "b"]), asked("   ", &["a", "b"]), asked("third?", &["a", "b"])];
    for (name, questions, message, position) in [
        ("blank question", blank_second, SET_QUESTION_BLANK, 2),
        ("long question", vec![asked(&long_question, &["a", "b"])], SET_QUESTION_TOO_LONG, 1),
        ("one option", vec![asked("q?", &["only"])], WRONG_OPTION_COUNT, 1),
        ("four options", vec![asked("q?", &["a", "b", "c", "d"])], WRONG_OPTION_COUNT, 1),
        ("no option", vec![asked("q?", &[])], WRONG_OPTION_COUNT, 1),
        ("blank label", one(option("  ", "d")), SET_OPTION_BLANK, 1),
        ("Unicode blank label", one(option("\u{00A0}\u{3000}\n", "d")), SET_OPTION_BLANK, 1),
        ("empty description", second(option("b", "")), SET_OPTION_DESCRIPTION_BLANK, 2),
        ("blank description", second(option("b", "   \n\t")), SET_OPTION_DESCRIPTION_BLANK, 2),
        ("eight words", one(option(&mixed_spaces, "d")), SET_LABEL_TOO_MANY_WORDS, 1),
        ("eight Unicode words", one(option(unicode_spaces, "d")), SET_LABEL_TOO_MANY_WORDS, 1),
        ("long label", one(option(&long_label, "d")), SET_OPTION_TOO_LONG, 1),
        ("seven long words", one(option(&long_words_at_limit, "d")), SET_OPTION_TOO_LONG, 1),
        (
            "eight long words",
            one(option(&words(LABEL_WORD_LIMIT + 1, 10), "d")),
            SET_LABEL_TOO_MANY_WORDS,
            1,
        ),
        (
            "long description",
            one(option("b", &long_description)),
            SET_OPTION_DESCRIPTION_TOO_LONG,
            1,
        ),
        (
            "eight words, third question",
            third(option(&words(LABEL_WORD_LIMIT + 1, 1), "d")),
            SET_LABEL_TOO_MANY_WORDS,
            3,
        ),
        (
            "empty description, third question",
            third(option("a", "")),
            SET_OPTION_DESCRIPTION_BLANK,
            3,
        ),
        (
            "long description, third question",
            third(option("a", &long_description)),
            SET_OPTION_DESCRIPTION_TOO_LONG,
            3,
        ),
        ("long label, third question", third(option(&long_label, "d")), SET_OPTION_TOO_LONG, 3),
    ] {
        let refusal = normalize(&questions).unwrap_err();
        assert_eq!(refusal, ToolRefusal::InvalidQuestion(message, position), "{name}");
        assert_eq!(refusal.kind(), rig::tool::ToolErrorKind::InvalidArgs, "{name}");
        assert!(refusal.retryable(), "{name}");
        assert!(
            refusal.to_string().contains(&format!("question {position} of the set")),
            "{name}: {refusal}",
        );
    }
}

/// ADQ-FR-PVXK, ADQ-FR-ZBQH, ADQ-FR-LGKM: a value at its limit is accepted. The
/// label and description limits count characters, not bytes, and they count the
/// trimmed text.
#[test]
fn a_set_at_its_limits_is_accepted() {
    let one = |label: &str, description: &str| {
        vec![asked_with(vec![option("a", "d"), option(label, description)])]
    };
    let trimmed = vec![asked_with(vec![
        option(
            &format!("  {}\t", "x".repeat(LABEL_CHAR_LIMIT)),
            &format!("\n {} ", "d".repeat(DESCRIPTION_CHAR_LIMIT)),
        ),
        option(&format!("  {}  ", words(LABEL_WORD_LIMIT, 3)), "d"),
    ])];
    let ten: Vec<AskedQuestion> = (0..10).map(|_| asked("q?", &["a", "b"])).collect();
    for (name, questions) in [
        ("ten questions", ten),
        ("two options", vec![asked("q?", &["a", "b"])]),
        ("three options", vec![asked("q?", &["a", "b", "c"])]),
        ("question", vec![asked(&"x".repeat(QUESTION_LIMIT), &["a", "b"])]),
        ("words of a label", one(&words(LABEL_WORD_LIMIT, 3), "d")),
        ("characters of a label", one(&"x".repeat(LABEL_CHAR_LIMIT), "d")),
        ("multibyte label", one(&"é".repeat(LABEL_CHAR_LIMIT), "d")),
        ("multibyte description", one("b", &"é".repeat(DESCRIPTION_CHAR_LIMIT))),
        ("whitespace around the limits", trimmed),
    ] {
        let accepted = normalize(&questions).unwrap_or_else(|refusal| panic!("{name}: {refusal}"));
        assert_eq!(accepted.len(), questions.len(), "{name}");
    }
}

/// ADQ-FR-QNJU, ADQ-FR-RWTP, ADQ-FR-NOVR, ADQ-FR-VDGT, ADQ-FR-HBLN: each
/// failure of the reservation is its own refusal. A set that waits and a
/// resolved discussion are not retryable. A set that waits says so, and tells
/// the agent to reply with a comment. Any other failure is the retryable
/// `Other`.
#[test]
fn each_failure_to_reserve_is_its_own_refusal() {
    use rig::tool::ToolErrorKind::{Other, PermissionDenied};
    let no_text: &[&str] = &[];
    let waiting: &[&str] = &["will not succeed", "Reply to the author's comment with a comment"];
    for (error, expected, kind, retryable, texts) in [
        (
            crate::comments::ERR_QUESTION_SET_ALREADY_PENDING,
            ToolRefusal::QuestionSetAlreadyPending,
            PermissionDenied,
            false,
            waiting,
        ),
        (
            crate::comments::ERR_DISCUSSION_RESOLVED,
            ToolRefusal::QuestionSetConversationResolved,
            PermissionDenied,
            false,
            no_text,
        ),
        ("some disk problem", ToolRefusal::QuestionSetNotRecorded, Other, true, no_text),
    ] {
        let refusal = refusal_for(error);
        assert_eq!(refusal, expected, "{error}");
        assert_eq!(refusal.kind(), kind, "{error}");
        assert_eq!(refusal.retryable(), retryable, "{error}");
        for text in texts {
            assert!(refusal.to_string().contains(text), "{error}: {refusal}");
        }
    }
}

/// ADQ-FR-WBQL: the parameter schema declares the documented arguments with
/// the documented descriptions and the documented bounds.
///
/// ADQ-FR-HTGC: and nothing else. No argument names a conversation, a thread, a
/// target, or a participant — its absence is the containment.
#[test]
fn the_parameter_schema_declares_the_documented_arguments_and_no_other() {
    let schema = parameters();
    // ADQ-FR-EXXW: the context is optional.
    assert_eq!(schema["properties"]["context"]["description"], CONTEXT_DESCRIPTION);
    assert_eq!(schema["required"], serde_json::json!(["questions"]));
    let questions = &schema["properties"]["questions"];
    assert_eq!(questions["description"], QUESTIONS_DESCRIPTION);
    assert_eq!(questions["minItems"], 1);
    assert_eq!(questions["maxItems"], 10);

    let item = &questions["items"];
    assert_eq!(item["properties"]["question"]["description"], QUESTION_DESCRIPTION,);
    assert_eq!(item["properties"]["options"]["description"], OPTIONS_DESCRIPTION,);
    assert_eq!(item["properties"]["options"]["minItems"], 2);
    assert_eq!(item["properties"]["options"]["maxItems"], 3);

    // ADQ-FR-PVXK: each option is a label and a description, both required.
    let option = &item["properties"]["options"]["items"];
    assert_eq!(option["type"], "object");
    assert_eq!(option["properties"]["label"]["description"], LABEL_DESCRIPTION);
    assert_eq!(option["properties"]["description"]["description"], OPTION_DESCRIPTION_DESCRIPTION);
    assert_eq!(option["required"], serde_json::json!(["label", "description"]));

    let properties = schema["properties"].as_object().unwrap();
    assert_eq!(properties.len(), 2, "{properties:?}");
}

/// ADQ-FR-WBQL, ADQ-FR-FQPA, ADQ-FR-NOVR, ADQ-FR-ZBQH, ADQ-FR-LGKM: the texts
/// that the model reads state the rules. The first sentence of the description
/// tells this tool from `ask_user_comment`, and the description names that tool
/// for an open question. It says that the turn ends here, and that a set that
/// waits asks for a comment. The descriptions and the refusals name the limits
/// that the tool enforces.
#[test]
fn the_texts_that_the_model_reads_state_the_rules() {
    assert!(DESCRIPTION.starts_with("Put several questions to the author at once"));
    for (text, phrase) in [
        (DESCRIPTION, "ask_user_comment"),
        (DESCRIPTION, "your turn ends there"),
        (
            DESCRIPTION,
            "While a set already waits for the author's answers, do not call it: reply to the author's comment with a comment, and the set that waits stays.",
        ),
        (DESCRIPTION, "give it in `context`"),
        // ADQ-FR-UGZQ
        (DESCRIPTION, "Write no `<spoken>` tag"),
        (CONTEXT_DESCRIPTION, "at most 2 KiB"),
        (SET_CONTEXT_TOO_LONG, "longer than 2 KiB"),
        (DESCRIPTION, "at most 7 words and 50 characters"),
        (LABEL_DESCRIPTION, "at most 7 words and 50 characters"),
        (DESCRIPTION, "at most 300 characters"),
        (OPTION_DESCRIPTION_DESCRIPTION, "at most 300 characters"),
        (SET_LABEL_TOO_MANY_WORDS, "more than 7 words"),
        (SET_OPTION_TOO_LONG, "longer than 50 characters"),
        (SET_OPTION_DESCRIPTION_TOO_LONG, "longer than 300 characters"),
    ] {
        assert!(text.contains(phrase), "{phrase:?} is not in {text:?}");
    }
}

/// ADQ-FR-PVXK, ADQ-FR-CJRM: an option written as a bare string, or with a null
/// or missing description, decodes and is refused as a blank description naming its
/// question, rather than as an undecodable call that names nothing.
#[test]
fn an_option_in_another_shape_is_refused_as_a_blank_description() {
    for options in [
        serde_json::json!(["a", "b"]),
        serde_json::json!([{ "label": "a", "description": "Fine." }, { "label": "b" }]),
        serde_json::json!([
            { "label": "a", "description": "Fine." },
            { "label": "b", "description": null },
        ]),
    ] {
        let args: AskDiscussionQuestionsArgs = serde_json::from_value(serde_json::json!({
            "questions": [
                { "question": "first?", "options": [
                    { "label": "a", "description": "d" },
                    { "label": "b", "description": "d" },
                ] },
                { "question": "second?", "options": options },
            ],
        }))
        .expect("decodes");
        let refusal = normalize(&args.questions).unwrap_err();
        assert!(
            matches!(refusal, ToolRefusal::InvalidQuestion(SET_OPTION_DESCRIPTION_BLANK, 2)),
            "{refusal:?}",
        );
    }
}

// ---------------------------------------------------------------------------
// The call itself (ADQ-FR-GMDK, ADQ-FR-RMBC, ADQ-FR-LZHV, ADQ-FR-KOWX)
// ---------------------------------------------------------------------------

use rig::tool::PortableTool;
use tempfile::TempDir;

use crate::comments::Participant;
use crate::logging::{Domain, LogBuffer, LogFilter, LogLevel};
use crate::tools::tests::{block_on, closed_project, mounted, sorted_keys};

static ADQ_LOG: LogBuffer = LogBuffer::new();

fn human() -> Participant {
    Participant::Human {
        login: "raver119".into(),
        display_name: None,
        email: None,
        account_id: None,
    }
}

/// The agent the set is recorded as (ADQ-FR-GMDK).
fn agent() -> Participant {
    Participant::Agent {
        agent_id: "agent-1".into(),
        handle: "arch".into(),
        model: Some("m".into()),
        title: Some("Architect".into()),
    }
}

/// A project holding one task with one discussion on it.
struct Fixture {
    open: crate::tools::tests::Fixture,
    path: std::path::PathBuf,
    task_id: String,
    thread_id: String,
    recorded: std::sync::Arc<AtomicBool>,
}

impl Fixture {
    fn new() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().to_path_buf();
        let root = crate::fs::RootFs::for_root(&path);
        let task_id =
            crate::tasks::create_task_at_root(&root, Some("ontology")).expect("draft").task.id;
        let thread = crate::comments::open_discussion_in(
            &root,
            &root,
            &crate::comments::DiscussionTarget::Task { task_id: task_id.clone() },
            None,
            "@arch which way?".into(),
            Vec::new(),
            crate::comments::Stamp { by: &human(), at: "2026-01-01T00:00:00Z" },
        )
        .expect("discussion");
        Fixture {
            open: mounted(dir),
            path,
            task_id,
            thread_id: thread.id,
            recorded: std::sync::Arc::new(AtomicBool::new(false)),
        }
    }

    fn root(&self) -> crate::fs::RootFs {
        crate::fs::RootFs::for_root(&self.path)
    }

    fn roots(&self) -> crate::agent_conversations::OwnedRoots {
        crate::agent_conversations::OwnedRoots::new(self.root(), self.root())
    }

    fn tool(&self) -> AskDiscussionQuestionsTool<tauri::test::MockRuntime> {
        AskDiscussionQuestionsTool::new(
            self.open.handle(),
            self.roots(),
            ConversationOrigin::stub_task(self.thread_id.clone(), self.task_id.clone(), false),
            agent(),
            std::sync::Arc::clone(&self.recorded),
        )
    }

    fn reporting_into(
        &self,
        buffer: &'static LogBuffer,
    ) -> AskDiscussionQuestionsTool<tauri::test::MockRuntime> {
        self.tool().with_buffer(buffer)
    }

    fn set(&self) -> Option<crate::comments::PendingQuestionSet> {
        crate::comments::read_question_set(&self.root(), &self.root(), &self.thread_id)
    }
}

fn args(questions: Vec<AskedQuestion>) -> AskDiscussionQuestionsArgs {
    AskDiscussionQuestionsArgs { context: None, questions }
}

fn two_questions() -> Vec<AskedQuestion> {
    vec![asked("first?", &["a", "b"]), asked("second?", &["c", "d"])]
}

fn records_of(buffer: &LogBuffer, domain: Domain) -> Vec<crate::logging::LogRecord> {
    buffer
        .query(
            &LogFilter {
                min_level: LogLevel::Debug,
                domains: vec![domain],
                ..LogFilter::default()
            },
            None,
            1000,
        )
        .unwrap()
        .records
}

/// ADQ-FR-GMDK, ADQ-FR-TWNS, ADQ-FR-DHZK: a successful call records one set
/// carrying a fresh id, the turn's agent, and every question in the order given.
/// It appends **no comment**.
#[test]
fn a_successful_call_records_the_set_against_the_bound_discussion() {
    let fixture = Fixture::new();
    let discussion = || {
        crate::comments::fold_discussion(&fixture.root(), &fixture.task_id)
            .into_iter()
            .find(|t| t.id == fixture.thread_id)
            .expect("thread")
    };
    let before = discussion();
    let output = block_on(fixture.tool().call(args(two_questions()))).expect("recorded");
    assert_eq!(output, AskDiscussionQuestionsOutput { recorded: true });

    let set = fixture.set().expect("a set stands");
    assert_eq!(set.discussion_id, fixture.thread_id, "ADQ-FR-HTGC: the bound discussion");
    assert_eq!(set.asked_by, agent(), "CMS-FR-41: the turn's own participant");
    assert!(!set.set_id.is_empty());
    assert_eq!(
        set.questions.iter().map(|q| (q.position, q.text.as_str())).collect::<Vec<_>>(),
        vec![(1, "first?"), (2, "second?")],
    );
    // CVL-FR-15: and the loop is told the set actually went out.
    assert!(fixture.recorded.load(Ordering::SeqCst));
    assert_eq!(before, discussion(), "ADQ-FR-DHZK: the discussion's log is what it was");
}

/// ADQ-FR-QNJU: a second call is refused and the standing set is untouched.
#[test]
fn a_second_call_is_refused_and_the_standing_set_is_unchanged() {
    let fixture = Fixture::new();
    block_on(fixture.tool().call(args(two_questions()))).expect("recorded");
    let standing = fixture.set().expect("a set stands");

    let refusal = block_on(fixture.tool().call(args(vec![asked("third?", &["e", "f"])])))
        .expect_err("refused");
    assert!(matches!(refusal, ToolRefusal::QuestionSetAlreadyPending));
    assert_eq!(fixture.set().as_ref(), Some(&standing));
}

/// ADQ-FR-GMDK, ADQ-FR-PZWD: the recorded set carries each option's trimmed
/// label and description.
#[test]
fn a_recorded_set_carries_each_options_description() {
    let fixture = Fixture::new();
    block_on(fixture.tool().call(args(vec![asked_with(vec![
        option(" One spec ", "  Easy to find.  "),
        option("Paired specs", "Each stays small."),
    ])])))
    .expect("recorded");

    let set = fixture.set().expect("a set stands");
    let options: Vec<(&str, Option<&str>)> = set.questions[0]
        .options
        .iter()
        .map(|o| (o.value.as_str(), o.description.as_deref()))
        .collect();
    assert_eq!(
        options,
        vec![("One spec", Some("Easy to find.")), ("Paired specs", Some("Each stays small."))],
    );
}

/// ADQ-FR-EXXW, ADQ-FR-ZBQH: the context is recorded trimmed and with no topic
/// tag, a blank or a null one is none, and one above its limit refuses the call.
#[test]
fn the_context_of_a_set_is_optional_and_bounded() {
    let at_limit = "x".repeat(CONTEXT_LIMIT);
    let above = "x".repeat(CONTEXT_LIMIT + 1);
    for (name, context, stored) in [
        (
            "a text",
            serde_json::json!("  It touches **two** rules.\n"),
            Ok(Some("It touches **two** rules.")),
        ),
        (
            "a topic tag first",
            serde_json::json!(
                "<topic>{\"title\":\"Refunds\",\"state\":\"open\"}</topic> It touches one rule."
            ),
            Ok(Some("It touches one rule.")),
        ),
        (
            "a topic tag alone",
            serde_json::json!("<topic>{\"title\":\"Refunds\",\"state\":\"open\"}</topic>"),
            Ok(None),
        ),
        ("at its limit", serde_json::json!(at_limit), Ok(Some(at_limit.as_str()))),
        ("blank", serde_json::json!(" \n\t"), Ok(None)),
        ("null", serde_json::Value::Null, Ok(None)),
        ("too long", serde_json::json!(above), Err(SET_CONTEXT_TOO_LONG)),
    ] {
        let fixture = Fixture::new();
        let args: AskDiscussionQuestionsArgs = serde_json::from_value(serde_json::json!({
            "context": context,
            "questions": [{ "question": "one or two?", "options": [
                { "label": "one", "description": "d" },
                { "label": "two", "description": "d" },
            ] }],
        }))
        .expect("decodes");
        let answer = block_on(fixture.tool().call(args));
        match stored {
            Ok(text) => {
                answer.unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(fixture.set().expect(name).context.as_deref(), text, "{name}");
            }
            Err(message) => {
                assert_eq!(
                    answer.expect_err(name),
                    ToolRefusal::InvalidArguments(message),
                    "{name}"
                );
                assert!(fixture.set().is_none(), "{name}: nothing is recorded");
            }
        }
    }
}

/// ADQ-FR-CJRM: a refused call records nothing at all, also where one option of
/// an otherwise valid set breaks the rule.
#[test]
fn a_refused_call_records_nothing() {
    let fixture = Fixture::new();
    let refusal = block_on(fixture.tool().call(args(vec![
        asked("first?", &["a", "b"]),
        asked_with(vec![option("a", "d"), option("b", "  ")]),
    ])))
    .expect_err("refused");
    assert!(matches!(refusal, ToolRefusal::InvalidQuestion(SET_OPTION_DESCRIPTION_BLANK, 2)));
    assert!(fixture.set().is_none());
    assert!(!fixture.recorded.load(Ordering::SeqCst));
}

/// ADQ-FR-KOWX: with no project open the tool gives the shared refusal.
#[test]
fn a_closed_project_is_the_shared_refusal() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().to_path_buf();
    let open = closed_project();
    let tool = AskDiscussionQuestionsTool::new(
        open.handle().clone(),
        crate::agent_conversations::OwnedRoots::new(
            crate::fs::RootFs::for_root(&path),
            crate::fs::RootFs::for_root(&path),
        ),
        ConversationOrigin::stub_task("t", "d", false),
        agent(),
        std::sync::Arc::new(AtomicBool::new(false)),
    );
    let refusal = block_on(tool.call(args(two_questions()))).expect_err("refused");
    assert!(matches!(refusal, ToolRefusal::NoProjectOpen));
}

/// ADQ-FR-RMBC, ADQ-FR-LZHV: one INFO when a set is recorded and one WARN when
/// it refuses, naming the tool, the discussion, and the question **count** — and
/// nothing the model composed.
#[test]
fn a_call_reports_the_tool_the_discussion_and_the_count_and_nothing_it_composed() {
    ADQ_LOG.clear();
    let fixture = Fixture::new();

    block_on(fixture.reporting_into(&ADQ_LOG).call(AskDiscussionQuestionsArgs {
        context: Some("This touches the glossary.".into()),
        ..args(vec![
            asked("Should the ontology live in one spec or two?", &["one spec", "two specs"]),
            asked("Where does the flow diagram go?", &["the ui spec", "the core spec"]),
        ])
    }))
    .expect("recorded");
    // The refusal path where the arguments are in hand at the emit site.
    block_on(
        fixture
            .reporting_into(&ADQ_LOG)
            .call(args(vec![asked("and the archive part?", &["keep", "drop"])])),
    )
    .expect_err("refused");

    for domain in [Domain::Ai, Domain::Backend] {
        let records = records_of(&ADQ_LOG, domain);
        assert_eq!(records.len(), 2, "ADQ-FR-RMBC: one INFO and one WARN");
        assert_eq!(records[0].level, LogLevel::Info);
        assert_eq!(records[1].level, LogLevel::Warn);
        // Pinned by key SET rather than by the absence of a few strings: a
        // record that gained `questionChars` or a truncated prefix would slip
        // past a substring scan, and each of those is a leak of what the model
        // composed (ADQ-FR-LZHV).
        assert_eq!(
            sorted_keys(&records[0]),
            vec!["discussionId", "originKind", "questions", "tool"],
        );
        assert_eq!(
            sorted_keys(&records[1]),
            vec!["discussionId", "originKind", "questions", "reason", "retryable", "tool"],
        );
    }

    // And no record anywhere carries a question, an option, or a body.
    let rendered = format!("{:?}", records_of(&ADQ_LOG, Domain::Ai));
    for composed in [
        "glossary",
        "ontology",
        "one spec",
        "two specs",
        "flow diagram",
        "the ui spec",
        "archive",
        "keep",
    ] {
        assert!(!rendered.contains(composed), "ADQ-FR-LZHV: a record carried {composed:?}",);
    }
}
