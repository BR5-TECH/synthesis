//! The set, the arguments, who acts, and the rules of every call.

use super::*;

fn names(tools: &PullRequestTools) -> Vec<String> {
    tools.definitions().iter().map(|d| d["name"].as_str().unwrap().to_string()).collect()
}

// PRT-FR-KPBF, PRT-FR-JWFL, PRT-FR-JKWP, AWK-FR-QRUZ: the full set and the read
// set, and a tool outside the set is not served. No set reads a comment, and only
// the full set gives the title of the run's own pull request.
#[test]
fn a_launch_gets_the_full_set_or_the_read_set() {
    let world = world();
    let full = tools_with(&world, binding(Access::Full));
    let read = tools_with(&world, binding(Access::Read));
    assert_eq!(names(&full), [GET_TOOL, CREATE_TOOL, UPDATE_TOOL, COMMENT_TOOL]);
    assert_eq!(names(&read), [GET_TOOL]);
    for name in names(&full) {
        assert!(full.serves(&name));
        assert_eq!(read.serves(&name), names(&read).contains(&name), "{name}");
    }
    assert!(read.call(CREATE_TOOL, json!({ "title": "a", "body": "" })).is_none());
    assert!(full.call("read_pull_request_comments", json!({})).is_none());
    // Every field of the answer is named, so no free text can join it unseen.
    let fields = |tools| match answer(tools, GET_TOOL, json!({})) {
        ToolAnswer::Data(data) => data.as_object().unwrap().keys().cloned().collect::<Vec<_>>(),
        ToolAnswer::Refused(text) => panic!("refused: {text}"),
    };
    let mut state = vec![
        "acting_as",
        "base",
        "checks",
        "draft",
        "head",
        "head_commit",
        "mergeable",
        "number",
        "reviews",
        "state",
        "title",
        "url",
    ];
    let sorted = |mut found: Vec<String>| {
        found.sort();
        found
    };
    assert_eq!(sorted(fields(&full)), state);
    state.retain(|field| *field != "title");
    assert_eq!(sorted(fields(&read)), state);
    assert!(world.changes().is_empty());
}

// PRT-FR-KPBF, PRT-FR-IHUX, TLC-FR-AHUL: each schema is closed, and no argument
// names a repository, a host, a directory, or a credential.
#[test]
fn the_schemas_are_closed_and_name_no_place() {
    let tools = tools_with(&world(), binding(Access::Full));
    for definition in tools.definitions() {
        let schema = &definition["inputSchema"];
        assert_eq!(schema["additionalProperties"], json!(false));
        for field in schema["properties"].as_object().unwrap().keys() {
            let known = ["number", "title", "body", "base", "draft", "ready"];
            assert!(known.contains(&field.as_str()), "{field}");
        }
    }
}

// PRT-FR-EAYN, PRT-FR-OSZO, PRT-FR-IUOR, PRT-FR-DSMJ: bad arguments are refused
// with the field, and nothing is asked of GitHub.
#[test]
fn bad_arguments_are_refused_before_any_request() {
    let world = world();
    let long = |n: usize| "x".repeat(n);
    let create = |field: &str, value: Value| {
        let mut all = json!({ "title": "a", "body": "" });
        all[field] = value;
        (CREATE_TOOL, all, field.to_string())
    };
    let one = |tool, field: &str, value: Value| {
        let mut all = if tool == COMMENT_TOOL { json!({ "body": "a" }) } else { json!({}) };
        all[field] = value;
        (tool, all, field.to_string())
    };
    for (tool, arguments, field) in [
        (CREATE_TOOL, json!({ "title": "a" }), "body".to_string()),
        create("title", json!(" ")),
        create("title", json!("a\nb")),
        create("title", json!(long(257))),
        create("title", json!(5)),
        create("body", json!(long(60_001))),
        create("base", json!(" ")),
        create("draft", json!("yes")),
        create("repo", json!("x/y")),
        one(GET_TOOL, "number", json!("7")),
        one(GET_TOOL, "number", json!(-7)),
        one(GET_TOOL, "number", json!(0)),
        one(GET_TOOL, "number", json!(1.5)),
        one(UPDATE_TOOL, "ready", json!(false)),
        one(COMMENT_TOOL, "body", json!(" \n")),
        one(COMMENT_TOOL, "body", json!(long(60_001))),
        one(COMMENT_TOOL, "reply_to", json!(4)),
    ] {
        let text = refused(&world, tool, arguments);
        assert!(text.starts_with(&format!("The field `{field}` ")), "{tool}: {text}");
    }
    assert!(refused(&world, UPDATE_TOOL, json!({ "number": 7 })).contains("at least one"));
    assert!(refused(&world, GET_TOOL, json!([7])).contains("one object"));
    assert!(held(&world.seen).is_empty());
    // The limits count characters, and the last allowed length is allowed.
    let most = json!({ "title": "é".repeat(256), "body": "é".repeat(60_000) });
    done(&world, CREATE_TOOL, most);
}

// PRT-FR-ZZUX: the answer says who acted.
#[test]
fn the_answer_says_who_acted() {
    let world = world();
    for (actor, expected) in [
        (Actor::App("helper".into()), json!({ "kind": "app", "name": "helper[bot]" })),
        (Actor::Author(Some("ann".into())), json!({ "kind": "author", "name": "ann" })),
        (Actor::Author(None), json!({ "kind": "author", "name": null })),
    ] {
        *held(&world.identity) = Some(Ok(actor));
        assert_eq!(done(&world, GET_TOOL, json!({ "number": 7 }))["acting_as"], expected);
    }
}

// PRT-FR-BEDD, PRT-FR-TLUW, PRT-FR-WPDU: a failed identity refuses the call
// with its own text, before a request. The refusal is an answer of the tool.
#[test]
fn a_failed_identity_refuses_the_call() {
    let world = world();
    for (code, part) in [
        ("github_app_rejected", "refused the author's GitHub App"),
        ("github_app_suspended", "suspended"),
        ("github_token_missing", "stored no GitHub credential"),
        ("tls_untrusted:unknown_issuer:github.com", "certificate"),
    ] {
        *held(&world.identity) = Some(Err(code.to_string()));
        let text = refused(&world, GET_TOOL, json!({ "number": 7 }));
        assert!(text.contains(part), "{code}: {text}");
    }
    assert!(held(&world.seen).is_empty());
}

// PRT-FR-COVU: a write works to its end also where its answer is dropped, and
// the write after it starts only then.
#[test]
fn writes_run_in_order_and_to_their_end() {
    let world = world();
    let tools = tools_with(&world, binding(Access::Full));
    let (open, gate) = mpsc::channel::<()>();
    let mut gate = Some(gate);
    *held(&world.in_write) = Some(Box::new(move || {
        if let Some(gate) = gate.take() {
            let _ = gate.recv();
        }
    }));
    drop(tools.call(COMMENT_TOOL, json!({ "number": 7, "body": "one" })));
    let second = tools.call(COMMENT_TOOL, json!({ "number": 7, "body": "two" })).unwrap();
    // PRT-FR-QWIU: a read does not wait for the write that is held. It reads a pull
    // request that is not there, so the order of the reads below stays the one of
    // the writes.
    let read = answer(&tools, GET_TOOL, json!({ "number": 99 }));
    assert!(matches!(read, ToolAnswer::Refused(text) if text.contains("no pull request")));
    // The end of a turn drops the tools while the writes still wait.
    drop(tools);
    open.send(()).unwrap();
    let ToolCall::Waiting(second) = second else { panic!("a write waits") };
    tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(second);
    assert_eq!(*held(&world.sent), [json!({ "body": "one" }), json!({ "body": "two" })]);
    // The second write starts only after the first one, so its read of the pull
    // request comes after the first comment.
    let lines: Vec<String> = held(&world.seen)
        .iter()
        .filter(|l| l.ends_with("/pulls/7") || l.starts_with("POST"))
        .map(|l| l.split(' ').next().unwrap().to_string())
        .collect();
    assert_eq!(lines, ["GET", "POST", "GET", "POST"]);
}

// PRT-FR-COVU: a write that panics is refused, and the next one still runs.
#[test]
fn a_write_that_panics_does_not_stop_the_next_one() {
    let world = world();
    let tools = tools_with(&world, binding(Access::Full));
    let mut first = true;
    *held(&world.in_write) = Some(Box::new(move || {
        if std::mem::take(&mut first) {
            panic!("a defect");
        }
    }));
    let write = || answer(&tools, COMMENT_TOOL, json!({ "number": 7, "body": "a" }));
    assert!(matches!(write(), ToolAnswer::Refused(_)));
    assert!(matches!(write(), ToolAnswer::Data(_)));
}

// PRT-FR-IHUX: the work runs in the project of the desk, also where the caller
// of the tool has no project.
#[test]
fn the_work_runs_in_the_project_of_the_desk() {
    let world = world();
    let seen = Arc::new(Mutex::new(None));
    let into = seen.clone();
    *held(&world.in_write) = Some(Box::new(move || {
        *held(&into) = crate::project_scope::context::current();
    }));
    let mut desk = a_desk();
    desk.backend = Arc::new(Fake(world.clone()));
    desk.scope = Some("project-2".into());
    let tools = PullRequestTools::new(desk);
    answer(&tools, COMMENT_TOOL, json!({ "number": 7, "body": "a" }));
    assert_eq!(held(&seen).as_deref(), Some("project-2"));
}

// PRT-FR-VXXB: the records name the call and hold no text of it.
#[test]
fn the_log_holds_no_text() {
    let world = world();
    let bound = Binding { project_key: "log-test".into(), ..binding(Access::Full) };
    let tools = tools_with(&world, bound);
    *held(&world.writes) = vec![Err(GithubWriteFailure::Invalid("quoted-reason".into()))];
    let arguments = json!({ "number": 7, "body": "private-words" });
    for _ in 0..2 {
        answer(&tools, COMMENT_TOOL, arguments.clone());
    }
    let filter = crate::logging::LogFilter {
        min_level: crate::logging::LogLevel::Debug,
        ..crate::logging::LogFilter::default()
    };
    let records = BUFFER.query(&filter, None, 5000).unwrap().records;
    let ours: Vec<_> = records
        .iter()
        .filter(|r| r.fields.get("project_key").and_then(Value::as_str) == Some("log-test"))
        .collect();
    let text = serde_json::to_string(&ours).unwrap();
    assert_eq!(ours.len(), 4, "{text}");
    assert!(text.contains("acme/app") && text.contains("refused_by_github"), "{text}");
    let last = &ours.iter().max_by_key(|r| r.sequence).unwrap().fields;
    assert_eq!((&last["number"], &last["acting_as"]), (&json!(7), &json!("app")));
    assert!(last.contains_key("duration_ms") && last["tool"] == COMMENT_TOOL);
    for hidden in ["private-words", "quoted-reason", SECRET] {
        assert!(!text.contains(hidden), "{hidden}");
    }
}
