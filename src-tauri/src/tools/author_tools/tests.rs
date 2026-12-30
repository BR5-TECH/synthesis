//! The author tools against a fake desk: the fixed text, the validation, and
//! the shape of each answer.

use std::sync::Mutex;

use serde_json::json;

use super::*;

/// A desk that records what reached it and ends each wait as `end` says.
struct FakeDesk {
    end: Mutex<Option<EscalationEnd>>,
    refuse: Option<String>,
    /// The wait of a question never ends.
    holds: bool,
    escalated: Mutex<Vec<(String, Vec<GraduationEscalationQuestion>)>>,
    refused: Mutex<Vec<String>>,
    decisions: Option<DecisionsView>,
    clock: WaitClock,
    notes: Mutex<Vec<(NoteLevel, String)>>,
    follow_ups: Mutex<Vec<FollowUpArgs>>,
    messages: Mutex<Vec<AuthorMessage>>,
    /// The turn offers `request_branch_update`, with the answer of the desk.
    update: Option<Result<String, String>>,
}

impl FakeDesk {
    fn ending(end: EscalationEnd) -> Self {
        FakeDesk {
            end: Mutex::new(Some(end)),
            refuse: None,
            holds: false,
            escalated: Mutex::new(Vec::new()),
            refused: Mutex::new(Vec::new()),
            decisions: Some(DecisionsView::default()),
            clock: WaitClock::default(),
            notes: Mutex::new(Vec::new()),
            follow_ups: Mutex::new(Vec::new()),
            messages: Mutex::new(Vec::new()),
            update: None,
        }
    }
}

impl AuthorDesk for FakeDesk {
    fn question_wait(&self) -> Duration {
        Duration::from_secs(1800)
    }

    fn limit_question_wait(&self, _longest: Duration) {}

    fn offers_branch_update(&self) -> bool {
        self.update.is_some()
    }

    fn request_branch_update(&self) -> Result<String, String> {
        self.update.clone().unwrap_or_else(|| Err(String::new()))
    }

    fn escalate(
        &self,
        reason: String,
        questions: Vec<GraduationEscalationQuestion>,
    ) -> Result<EscalationWait, String> {
        if let Some(refusal) = &self.refuse {
            return Err(refusal.clone());
        }
        self.escalated.lock().unwrap().push((reason, questions));
        if self.holds {
            return Ok(Box::pin(std::future::pending()));
        }
        let end = self.end.lock().unwrap().take().unwrap_or(EscalationEnd::TurnEnded);
        Ok(Box::pin(async move { end }))
    }

    fn read_decisions(&self) -> Option<DecisionsView> {
        self.decisions.clone()
    }

    fn read_messages(&self) -> Vec<AuthorMessage> {
        std::mem::take(&mut *self.messages.lock().unwrap())
    }

    fn messages_waiting(&self) -> usize {
        self.messages.lock().unwrap().len()
    }

    fn notify(&self, level: NoteLevel, text: String) -> Result<String, String> {
        let mut notes = self.notes.lock().unwrap();
        notes.push((level, text));
        Ok(format!("n{}", notes.len()))
    }

    fn propose_follow_up(&self, follow_up: FollowUpArgs) -> Result<String, String> {
        let mut follow_ups = self.follow_ups.lock().unwrap();
        follow_ups.push(follow_up);
        Ok(format!("f{}", follow_ups.len()))
    }

    fn refused(&self, tool: &str) {
        self.refused.lock().unwrap().push(tool.to_string());
    }

    fn clock(&self) -> &WaitClock {
        &self.clock
    }
}

fn tools(desk: Option<Arc<FakeDesk>>) -> LaunchTools {
    LaunchTools {
        milestones: Arc::new(MilestoneTools::new(None, Vec::new())),
        desk: desk.map(|desk| desk as Arc<dyn AuthorDesk>),
        pull_requests: None,
        longest_call: None,
    }
}

fn block_on(call: ToolCall) -> ToolAnswer {
    match call {
        ToolCall::Ready(answer) => answer,
        ToolCall::Waiting(wait) => {
            tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(wait)
        }
    }
}

fn question_args() -> Value {
    json!({
        "reason": "  The spec names two stores.  ",
        "questions": [
            { "question": "Which store?", "options": [
                { "answer": "the file store", "summary": "File store", "description": "Keep it on disk." }
            ] },
            { "question": "Keep the old key?" }
        ]
    })
}

fn names(tools: &LaunchTools) -> Vec<String> {
    tools.definitions().iter().map(|d| d["name"].as_str().unwrap_or_default().to_string()).collect()
}

// EAC-FR-KQQR, ESU-FR-PPLP, RDC-FR-CQJV, RAM-FR-AYMX: a launch with a desk
// serves the milestone tools and the five author tools; a launch without one
// serves the milestone tools alone.
#[test]
fn a_desk_adds_the_author_tools() {
    let with = tools(Some(Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded))));
    assert_eq!(
        names(&with),
        [
            "update_milestones",
            "read_milestones",
            "escalate_to_user",
            "notify_author",
            "propose_follow_up",
            "read_author_messages",
            "read_decisions"
        ]
    );
    let definitions = with.definitions();
    assert_eq!(definitions[2]["description"], ESCALATE_DESCRIPTION);
    assert_eq!(definitions[6]["description"], READ_DECISIONS_DESCRIPTION);
    assert_eq!(definitions[2]["inputSchema"]["additionalProperties"], false);
    assert_eq!(definitions[2]["inputSchema"]["properties"]["questions"]["maxItems"], 8);
    assert_eq!(definitions[6]["inputSchema"]["properties"], json!({}));
    assert_eq!(definitions[5]["description"], READ_MESSAGES_DESCRIPTION);
    assert_eq!(
        definitions[5]["inputSchema"],
        json!({ "type": "object", "additionalProperties": false, "properties": {} })
    );
    let without = tools(None);
    assert_eq!(names(&without), ["update_milestones", "read_milestones"]);
    assert!(without.call(ESCALATE_TOOL, question_args()).is_none());
    assert!(without.call(READ_DECISIONS_TOOL, json!({})).is_none());
    assert!(without.call(READ_MESSAGES_TOOL, json!({})).is_none());
    assert!(without.call(NOTIFY_TOOL, json!({ "level": "info", "text": "T" })).is_none());
    let follow_args = json!({ "kind": "task", "title": "t", "deliverable": "D", "context": "C", "requirements": ["R"], "acceptance_checks": ["A"], "reason": "r" });
    assert!(without.call(FOLLOW_UP_TOOL, follow_args).is_none());
}

// ESU-FR-PPLP, ESU-FR-FCRX, ESU-FR-CNON: a valid call reaches the desk with the trimmed
// reason and the positioned questions, waits, and answers every answer.
#[test]
fn a_valid_call_waits_and_answers_the_answers_of_the_author() {
    let answer = GivenAnswer {
        position: 1,
        question: "Which store?".into(),
        answer: "the file store".into(),
        summary: "File store".into(),
        note: None,
        by: "author",
    };
    let desk = Arc::new(FakeDesk::ending(EscalationEnd::Answered(vec![answer])));
    let tools = tools(Some(desk.clone()));
    let call = tools.call(ESCALATE_TOOL, question_args()).expect("served");
    assert!(matches!(call, ToolCall::Waiting(_)), "the call waits");
    assert!(desk.clock.is_waiting(), "EAC-FR-MSFR: the clock stops at once");
    let ToolAnswer::Data(data) = block_on(call) else { panic!("data") };
    assert_eq!(data["answered"], true);
    assert_eq!(data["answers"][0]["position"], 1);
    assert_eq!(data["answers"][0]["by"], "author");
    assert!(data["answers"][0].get("note").is_none());
    assert!(!desk.clock.is_waiting(), "the wait ended");
    let escalated = desk.escalated.lock().unwrap();
    assert_eq!(escalated[0].0, "The spec names two stores.");
    assert_eq!(escalated[0].1.iter().map(|q| q.position).collect::<Vec<_>>(), [1, 2]);
    assert!(escalated[0].1[1].options.is_empty());
}

// ESU-FR-HWKC, ESU-FR-MAWY: a wait that ends with no answer answers
// `answered: false` with the fixed `next` text.
#[test]
fn a_wait_that_ends_answers_the_next_text() {
    let desk = Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded));
    let tools = tools(Some(desk));
    let ToolAnswer::Data(data) = block_on(tools.call(ESCALATE_TOOL, question_args()).unwrap())
    else {
        panic!("data")
    };
    assert_eq!(data, json!({ "answered": false, "next": NEXT_TEXT, "author_messages_waiting": 0 }));
}

// AME-FR-GMVJ: a turn that ends while the call waits answers an error result.
#[test]
fn a_turn_that_ends_answers_the_turn_ended_refusal() {
    let tools = tools(Some(Arc::new(FakeDesk::ending(EscalationEnd::TurnEnded))));
    let answer = block_on(tools.call(ESCALATE_TOOL, question_args()).unwrap());
    assert_eq!(answer, ToolAnswer::Refused(TURN_ENDED.to_string()));
}

// ESU-FR-JNMP: a call that breaks a rule is refused at once with the field at
// fault, reaches no desk record, and is logged by the desk.
#[test]
fn a_call_that_breaks_a_rule_is_refused_and_records_nothing() {
    let desk = Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded));
    let tools = tools(Some(desk.clone()));
    let cases = [
        json!({ "reason": " ", "questions": [{ "question": "Q?" }] }),
        json!({ "reason": "R", "questions": [] }),
        json!({ "reason": "R", "questions": [{ "question": "Q?" }], "kind": "plan_update" }),
        json!({ "reason": "R", "questions": [{ "question": "Q?", "extra": 1 }] }),
        json!({ "reason": "R", "questions": [{ "question": "Q?", "options": [
            { "answer": "a", "summary": "", "description": "d" }
        ] }] }),
        json!({ "reason": "x".repeat(4097), "questions": [{ "question": "Q?" }] }),
        json!({ "questions": [{ "question": "Q?" }] }),
    ];
    let names = ["reason", "one and eight", "kind", "extra", "summary", "4096", "reason"];
    for (case, name) in cases.into_iter().zip(names) {
        let answer = block_on(tools.call(ESCALATE_TOOL, case.clone()).unwrap());
        let ToolAnswer::Refused(text) = answer else { panic!("refused: {case}") };
        assert!(text.contains(name), "ESU-FR-JNMP: {text} names `{name}`");
    }
    assert!(desk.escalated.lock().unwrap().is_empty());
    assert_eq!(desk.refused.lock().unwrap().len(), 7);
    let nine: Vec<Value> = (0..9).map(|i| json!({ "question": format!("Q{i}?") })).collect();
    let four = json!({ "answer": "a", "summary": "s", "description": "d" });
    for case in [
        json!({ "reason": "R", "questions": nine }),
        json!({ "reason": "R", "questions": [{ "question": "Q?", "options": [four.clone(), four.clone(), four.clone(), four] }] }),
        json!({ "reason": "R", "questions": [{ "question": "Q?", "options": [{ "answer": "a", "summary": "s", "description": "d", "why": 1 }] }] }),
    ] {
        assert!(matches!(
            block_on(tools.call(ESCALATE_TOOL, case).unwrap()),
            ToolAnswer::Refused(_)
        ));
    }
    let blank = block_on(
        tools
            .call(
                ESCALATE_TOOL,
                json!({ "reason": "R", "questions": [{ "question": "A?" }, { "question": " " }] }),
            )
            .unwrap(),
    );
    let ToolAnswer::Refused(text) = blank else { panic!("refused") };
    assert!(text.contains('2'), "names the question at fault: {text}");
}

// ESU-FR-08, ESU-FR-JNMP: a refusal of the desk, such as an escalation that
// already waits, reaches the agent as it is.
#[test]
fn a_refusal_of_the_desk_reaches_the_agent() {
    let mut desk = FakeDesk::ending(EscalationEnd::WaitEnded);
    desk.refuse = Some("A question already waits for the author.".into());
    let tools = tools(Some(Arc::new(desk)));
    let answer = block_on(tools.call(ESCALATE_TOOL, question_args()).unwrap());
    assert_eq!(answer, ToolAnswer::Refused("A question already waits for the author.".into()));
}

// RDC-FR-TLCO, RDC-FR-EMIU, RDC-FR-GDBT, RDC-FR-RMOT: `read_decisions` takes no
// argument, answers the view of the desk, and refuses where the run cannot
// be read.
#[test]
fn read_decisions_answers_the_view_or_refuses() {
    let mut desk = FakeDesk::ending(EscalationEnd::WaitEnded);
    desk.decisions = Some(DecisionsView {
        decisions: vec![DecisionView {
            question: "Q?".into(),
            answer: "A".into(),
            summary: "S".into(),
            note: Some("N".into()),
            turn: "work".into(),
            pass: 1,
        }],
        author_steering: vec![SteeringView {
            from: "author",
            text: "T".into(),
            turn: "work".into(),
            pass: 1,
        }],
    });
    let desk = Arc::new(desk);
    let tools = tools(Some(desk.clone()));
    let ToolAnswer::Data(data) = block_on(tools.call(READ_DECISIONS_TOOL, json!({})).unwrap())
    else {
        panic!("data")
    };
    assert_eq!(
        data,
        json!({
            "decisions": [{ "question": "Q?", "answer": "A", "summary": "S", "note": "N", "turn": "work", "pass": 1 }],
            "author_steering": [{ "text": "T", "from": "author", "turn": "work", "pass": 1 }],
            "author_messages_waiting": 0
        })
    );
    let refused = block_on(tools.call(READ_DECISIONS_TOOL, json!({ "all": true })).unwrap());
    assert!(matches!(refused, ToolAnswer::Refused(_)));
    assert_eq!(desk.refused.lock().unwrap().as_slice(), ["read_decisions"]);

    let mut unreadable = FakeDesk::ending(EscalationEnd::WaitEnded);
    unreadable.decisions = None;
    let tools = super::tests::tools(Some(Arc::new(unreadable)));
    let answer = block_on(tools.call(READ_DECISIONS_TOOL, json!({})).unwrap());
    assert_eq!(answer, ToolAnswer::Refused(DECISIONS_UNREADABLE.to_string()));
}

// EAC-FR-MSFR: the clock adds each wait and counts the current one.
#[test]
fn the_wait_clock_adds_each_wait() {
    let clock = WaitClock::default();
    assert_eq!(clock.waited(), Duration::ZERO);
    clock.begin();
    assert!(clock.is_waiting());
    clock.end();
    assert!(!clock.is_waiting());
    let first = clock.waited();
    clock.begin();
    clock.begin();
    clock.end();
    assert!(clock.waited() >= first);
    clock.end();
    assert!(!clock.is_waiting());
}

// MLT-FR-VEYF: the milestone tools answer through the launch tools as before.
#[test]
fn the_milestone_tools_answer_through_the_launch_tools() {
    let tools = tools(Some(Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded))));
    let answer = block_on(
        tools
            .call(
                "update_milestones",
                json!({ "milestones": [{ "title": "Look", "status": "in_progress" }] }),
            )
            .unwrap(),
    );
    assert!(matches!(answer, ToolAnswer::Data(_)));
    assert_eq!(tools.milestones.state().milestones[0].title, "Look");
}

// EAC-FR-MSFR: a waiting call that the endpoint drops before it polls it
// ends the wait of the clock, and a refused call never starts it.
#[test]
fn a_dropped_call_ends_the_wait_and_a_refusal_never_starts_it() {
    let desk = Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded));
    let tools = tools(Some(desk.clone()));
    let call = tools.call(ESCALATE_TOOL, question_args()).unwrap();
    assert!(desk.clock.is_waiting());
    drop(call);
    assert!(!desk.clock.is_waiting(), "the clock runs again");

    let mut refusing = FakeDesk::ending(EscalationEnd::WaitEnded);
    refusing.refuse = Some("No.".into());
    let refusing = Arc::new(refusing);
    let tools = super::tests::tools(Some(refusing.clone()));
    let _ = block_on(tools.call(ESCALATE_TOOL, question_args()).unwrap());
    assert!(!refusing.clock.is_waiting());
    assert_eq!(refusing.clock.waited(), Duration::ZERO);
}

// TLC-FR-BEAS: every served tool but `escalate_to_user` answers at once.
#[test]
fn every_other_served_tool_answers_at_once() {
    let tools = tools(Some(Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded))));
    for (name, arguments) in [
        ("read_decisions", json!({})),
        ("read_milestones", json!({})),
        ("update_milestones", json!({ "milestones": [{ "title": "A", "status": "pending" }] })),
    ] {
        let call = tools.call(name, arguments).expect("served");
        assert!(matches!(call, ToolCall::Ready(_)), "{name} answers at once");
    }
}

// RDC-FR-TLCO: the refusal of an argument names the field; `null` reads as no
// argument, and an array is refused.
#[test]
fn read_decisions_names_the_field_it_refuses() {
    let tools = tools(Some(Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded))));
    let ToolAnswer::Refused(text) =
        block_on(tools.call(READ_DECISIONS_TOOL, json!({ "all": true })).unwrap())
    else {
        panic!("refused")
    };
    assert!(text.contains("`all`"), "{text}");
    assert!(matches!(
        block_on(tools.call(READ_DECISIONS_TOOL, Value::Null).unwrap()),
        ToolAnswer::Data(_)
    ));
    assert!(matches!(
        block_on(tools.call(READ_DECISIONS_TOOL, json!([1])).unwrap()),
        ToolAnswer::Refused(_)
    ));
}

// NAT-FR-NERY, NAT-FR-BXPS, NAT-FR-BZUF, PFU-FR-WDYB, PFU-FR-LYAB, PFU-FR-CIBH:
// the two tools have their fixed text, record a trimmed entry through the
// desk, and answer its id at once.
#[test]
fn notify_and_follow_up_record_through_the_desk_and_answer_at_once() {
    let desk = Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded));
    let tools = tools(Some(desk.clone()));
    let definitions = tools.definitions();
    let of = |name: &str| definitions.iter().find(|d| d["name"] == name).cloned().unwrap();
    assert_eq!(of(NOTIFY_TOOL)["description"], NOTIFY_DESCRIPTION);
    assert_eq!(of(FOLLOW_UP_TOOL)["description"], FOLLOW_UP_DESCRIPTION);
    assert_eq!(of(NOTIFY_TOOL)["inputSchema"]["properties"]["text"]["maxLength"], 2000);
    assert_eq!(of(FOLLOW_UP_TOOL)["inputSchema"]["properties"]["title"]["maxLength"], 120);
    let note = &of(NOTIFY_TOOL)["inputSchema"];
    assert_eq!(note["additionalProperties"], false);
    assert_eq!(note["required"], json!(["level", "text"]));
    assert_eq!(note["properties"]["level"]["enum"], json!(["info", "warning"]));
    let follow = &of(FOLLOW_UP_TOOL)["inputSchema"];
    assert_eq!(follow["additionalProperties"], false);
    assert_eq!(
        follow["required"],
        json!([
            "kind",
            "title",
            "deliverable",
            "context",
            "requirements",
            "acceptance_checks",
            "reason"
        ])
    );
    assert_eq!(follow["properties"]["kind"]["enum"], json!(["task", "defect"]));
    assert_eq!(follow["properties"]["deliverable"]["maxLength"], 400);
    assert_eq!(follow["properties"]["requirements"]["maxItems"], 10);
    assert_eq!(follow["properties"]["reason"]["maxLength"], 1000);
    let call = tools
        .call(NOTIFY_TOOL, json!({ "level": "warning", "text": "  Line one\nLine two " }))
        .unwrap();
    assert!(matches!(call, ToolCall::Ready(_)), "it never waits");
    assert_eq!(
        block_on(call),
        ToolAnswer::Data(json!({ "id": "n1", "author_messages_waiting": 0 }))
    );
    assert_eq!(
        desk.notes.lock().unwrap()[0],
        (NoteLevel::Warning, "Line one\nLine two".to_string())
    );
    let call = tools
        .call(
            FOLLOW_UP_TOOL,
            json!({ "kind": "defect", "title": " Fix the cache ", "deliverable": "A cache.", "context": "C", "requirements": ["R"], "acceptance_checks": ["A"], "reason": "Not in scope." }),
        )
        .unwrap();
    assert_eq!(
        block_on(call),
        ToolAnswer::Data(json!({ "id": "f1", "author_messages_waiting": 0 }))
    );
    let recorded = desk.follow_ups.lock().unwrap()[0].clone();
    assert_eq!(
        (recorded.kind, recorded.title.as_str()),
        (FollowUpKindArg::Defect, "Fix the cache")
    );
}

// NAT-FR-CZYN, PFU-FR-CEAH: a call that breaks a rule is refused with the
// field at fault, records nothing, and is logged by the desk.
#[test]
fn notify_and_follow_up_refuse_what_breaks_a_rule() {
    let desk = Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded));
    let tools = tools(Some(desk.clone()));
    let follow = |kind: &str, title: &str, deliverable: &str, reason: &str| json!({ "kind": kind, "title": title, "deliverable": deliverable, "context": "C", "requirements": ["R"], "acceptance_checks": ["A"], "reason": reason });
    let long = |n: usize| "x".repeat(n);
    let cases = [
        (NOTIFY_TOOL, json!({ "level": "loud", "text": "T" }), "`level` must be"),
        (NOTIFY_TOOL, json!({ "level": "info", "text": 5 }), "invalid type"),
        (NOTIFY_TOOL, json!({ "text": "T" }), "missing field `level`"),
        (NOTIFY_TOOL, json!({ "level": "info", "text": "  " }), "`text` is blank"),
        (NOTIFY_TOOL, json!({ "level": "info", "text": long(2001) }), "`text` is longer than 2000"),
        (NOTIFY_TOOL, json!({ "level": "info", "text": "a\u{7}b" }), "`text` holds a control"),
        (NOTIFY_TOOL, json!({ "level": "info", "text": "T", "extra": 1 }), "extra"),
        (FOLLOW_UP_TOOL, follow("task", "a\nb", "d", "r"), "`title` holds a control"),
        (FOLLOW_UP_TOOL, follow("task", &long(121), "d", "r"), "`title` is longer than 120"),
        (FOLLOW_UP_TOOL, follow("task", " ", "d", "r"), "`title` is blank"),
        (FOLLOW_UP_TOOL, follow("task", "t", "", "r"), "`deliverable` is blank"),
        (FOLLOW_UP_TOOL, follow("task", "t", &long(401), "r"), "`deliverable` is longer than 400"),
        (FOLLOW_UP_TOOL, follow("task", "t", "d", &long(1001)), "`reason` is longer than 1000"),
        (
            FOLLOW_UP_TOOL,
            json!({ "kind": "task", "title": "t", "deliverable": "D", "context": "C", "requirements": ["R"], "acceptance_checks": ["A"] }),
            "missing field `reason`",
        ),
        (FOLLOW_UP_TOOL, follow("idea", "t", "d", "r"), "`kind` must be"),
    ];
    for (tool, arguments, field) in cases {
        let ToolAnswer::Refused(text) = block_on(tools.call(tool, arguments.clone()).unwrap())
        else {
            panic!("{tool} refuses {arguments}")
        };
        assert!(text.contains(field), "{tool}: `{text}` names `{field}`");
    }
    assert!(desk.notes.lock().unwrap().is_empty());
    assert!(desk.follow_ups.lock().unwrap().is_empty());
    assert_eq!(desk.refused.lock().unwrap().len(), 15);
}

// NAT-FR-BXPS, PFU-FR-LYAB, PFU-FR-HCVO: a tab and a line break are kept, and a
// CRLF line break reads as one line break; a title takes neither.
#[test]
fn a_tab_and_a_crlf_line_break_are_kept_as_text() {
    let (_, text) = read_note(json!({ "level": "info", "text": "a\tb\r\nc" })).unwrap();
    assert_eq!(text, "a\tb\nc");
    let follow_up = read_follow_up(json!({
        "kind": "task", "title": "t", "deliverable": "D", "context": "x\r\n\ty", "requirements": ["R"], "acceptance_checks": ["A"], "reason": "r\tq"
    }))
    .unwrap();
    assert!(follow_up.description.contains("x\n\ty") && follow_up.reason == "r\tq");
    assert!(read_follow_up(
        json!({ "kind": "task", "title": "a\tb", "deliverable": "D", "context": "C", "requirements": ["R"], "acceptance_checks": ["A"], "reason": "r" })
    )
    .is_err());
    assert!(read_note(json!({ "level": "info", "text": "a\rb" })).is_err(), "a lone CR is refused");
}

// RAM-FR-AYMX, RAM-FR-XDDL, RAM-FR-QNOJ, RAM-FR-QBZZ: `read_author_messages`
// answers what the desk gives, at once; a call with arguments is refused and
// recorded; every object answer of a launch with a desk counts the messages
// that wait, and a refusal carries no count.
#[test]
fn read_author_messages_answers_the_waiting_messages_once() {
    let desk = Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded));
    let message = |id: &str, mode: &'static str| AuthorMessage {
        from: "author",
        id: id.into(),
        text: format!("Do {id}."),
        mode,
    };
    desk.messages.lock().unwrap().extend([message("s1", "interrupt"), message("s2", "after_step")]);
    let tools = tools(Some(desk.clone()));
    let of = tools.definitions().into_iter().find(|d| d["name"] == READ_MESSAGES_TOOL).unwrap();
    assert_eq!(of["description"], READ_MESSAGES_DESCRIPTION);
    let ToolAnswer::Data(read) = block_on(tools.call("read_milestones", json!({})).unwrap()) else {
        panic!("data")
    };
    assert_eq!(read[MESSAGES_WAITING_FIELD], 2, "a milestone answer counts the messages");
    let call = tools.call(READ_MESSAGES_TOOL, json!({})).unwrap();
    assert!(matches!(call, ToolCall::Ready(_)));
    let ToolAnswer::Data(first) = block_on(call) else { panic!("data") };
    assert_eq!(
        first["messages"][0],
        json!({ "id": "s1", "text": "Do s1.", "mode": "interrupt", "from": "author" })
    );
    assert_eq!(first["messages"][1]["id"], "s2");
    assert_eq!(first[MESSAGES_WAITING_FIELD], 0, "the count after the delivery");
    let ToolAnswer::Data(second) = block_on(tools.call(READ_MESSAGES_TOOL, Value::Null).unwrap())
    else {
        panic!("data")
    };
    assert_eq!(second["messages"], json!([]));
    let refused = block_on(tools.call(READ_MESSAGES_TOOL, json!({ "all": true })).unwrap());
    let ToolAnswer::Refused(text) = refused else { panic!("refused") };
    assert!(text.contains("`all`"));
    let refused = block_on(tools.call(READ_MESSAGES_TOOL, json!(["x"])).unwrap());
    let ToolAnswer::Refused(text) = refused else { panic!("refused") };
    assert!(text.contains("`arguments`"), "{text}");
    assert_eq!(*desk.refused.lock().unwrap(), [READ_MESSAGES_TOOL, READ_MESSAGES_TOOL]);
    // A launch without a desk adds no count.
    let ToolAnswer::Data(plain) =
        block_on(super::tests::tools(None).call("read_milestones", json!({})).unwrap())
    else {
        panic!("data")
    };
    assert!(plain.get(MESSAGES_WAITING_FIELD).is_none());
}

// RAM-FR-QBZZ: a call that waits counts the messages when its answer arrives,
// not when it starts.
#[test]
fn a_waiting_answer_counts_the_messages_at_its_end() {
    let desk = Arc::new(FakeDesk::ending(EscalationEnd::WaitEnded));
    let tools = tools(Some(desk.clone()));
    let call = tools.call(ESCALATE_TOOL, question_args()).unwrap();
    assert!(matches!(call, ToolCall::Waiting(_)));
    desk.messages.lock().unwrap().push(AuthorMessage {
        from: "author",
        id: "s1".into(),
        text: "Stop.".into(),
        mode: "interrupt",
    });
    let ToolAnswer::Data(data) = block_on(call) else { panic!("data") };
    assert_eq!(data[MESSAGES_WAITING_FIELD], 1);
}

// EAC-FR-PAFB: a CLI that cancels a slow call gets the fixed answer 5 seconds before
// it does, and a CLI without a limit waits.
#[tokio::test(start_paused = true)]
async fn a_slow_call_is_answered_before_the_cli_cancels_it() {
    for (longest, expected) in [(Some(60), Some(55)), (None, None)] {
        let mut desk = FakeDesk::ending(EscalationEnd::WaitEnded);
        desk.holds = true;
        let mut tools = tools(Some(Arc::new(desk)));
        tools.longest_call = longest.map(Duration::from_secs);
        let Some(ToolCall::Waiting(wait)) = tools.call(ESCALATE_TOOL, question_args()) else {
            panic!("the call waits")
        };
        let started = Instant::now();
        let answer = tokio::time::timeout(Duration::from_secs(3600), wait).await.ok();
        assert_eq!(answer.is_some().then(|| started.elapsed().as_secs()), expected);
        if let Some(answer) = answer {
            assert!(
                matches!(answer, ToolAnswer::Refused(text) if text == "This work takes longer than your tool can wait. The application continues it and completes it. Do not repeat the call at once. Read the state first: for a pull request, with get_pull_request.")
            );
        }
    }
}

// RBT-FR-EQLD, RBT-FR-KNWA, RBT-FR-CXSJ, RBT-FR-OUDG, RBT-FR-VYPT,
// RBT-FR-HZAM: the tool is there only where the desk offers it, takes no
// argument, and answers what the desk recorded.
#[test]
fn the_branch_update_tool_is_served_where_the_desk_offers_it() {
    let desk = |update| {
        let mut desk = FakeDesk::ending(EscalationEnd::WaitEnded);
        desk.update = update;
        Arc::new(desk)
    };
    let without = tools(Some(desk(None)));
    assert!(!names(&without).contains(&BRANCH_UPDATE_TOOL.to_string()));
    assert!(without.call(BRANCH_UPDATE_TOOL, json!({})).is_none());

    let offered = desk(Some(Ok("main".to_string())));
    let with = tools(Some(offered.clone()));
    let definition = with.definitions().into_iter().find(|d| d["name"] == BRANCH_UPDATE_TOOL);
    let definition = definition.expect("the tool");
    assert_eq!(definition["description"], BRANCH_UPDATE_DESCRIPTION);
    assert_eq!(definition["inputSchema"]["properties"], json!({}));

    let ToolAnswer::Data(data) = block_on(with.call(BRANCH_UPDATE_TOOL, json!({})).unwrap()) else {
        panic!("a recorded request answers data");
    };
    assert_eq!(data["requested"], true);
    assert_eq!(data["source_branch"], "main");
    assert_eq!(data["next"], BRANCH_UPDATE_NEXT);

    let with_argument = with.call(BRANCH_UPDATE_TOOL, json!({ "branch": "x" })).unwrap();
    let ToolAnswer::Refused(text) = block_on(with_argument) else { panic!("refused") };
    assert!(text.contains("`branch`"), "{text}");
    assert_eq!(offered.refused.lock().unwrap().as_slice(), [BRANCH_UPDATE_TOOL]);

    let refusing = tools(Some(desk(Some(Err("fixed text".to_string())))));
    let answer = block_on(refusing.call(BRANCH_UPDATE_TOOL, json!({})).unwrap());
    assert!(matches!(answer, ToolAnswer::Refused(text) if text == "fixed text"));
}
