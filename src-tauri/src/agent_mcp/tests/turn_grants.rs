//! The turn grant and its client, over the real listener (AME-FR-JNOZ,
//! CVL-FR-IULT, CVL-FR-RWWP).

use std::sync::atomic::{AtomicBool, Ordering};

use rig::tool::{DynamicTool, ToolErrorKind, ToolExecutionError, ToolOutput};

use super::*;
use crate::agent_mcp::turn::TurnServer;

fn tool(
    name: &str,
    run: impl Fn(Value) -> Result<ToolOutput, ToolExecutionError> + Send + Sync + 'static,
) -> DynamicTool {
    let schema = json!({ "type": "object", "properties": { "z": {}, "a": {} }, "required": ["z"] });
    DynamicTool::new(
        name.try_into().expect("a tool name"),
        format!("The {name} tool."),
        schema,
        move |arguments| {
            let answer = run(arguments);
            Box::pin(async move { answer })
        },
    )
}

fn on_app<T: Send + 'static>(work: impl std::future::Future<Output = T> + Send + 'static) -> T {
    tauri::async_runtime::block_on(tauri::async_runtime::spawn(work)).expect("the task ends")
}

fn open(project: &str, tools: Vec<DynamicTool>, ends: Vec<Arc<AtomicBool>>) -> Vec<DynamicTool> {
    let server = TurnServer::open(project, tools, ends).expect("a grant");
    on_app(Arc::clone(&server).connect()).expect("the client connects");
    server.proxies()
}

fn call(tool: &DynamicTool, arguments: Value) -> Result<ToolOutput, ToolExecutionError> {
    let tool = tool.clone();
    on_app(async move { tool.execute(arguments).await })
}

// AME-FR-JNOZ, AME-FR-ZJRC, AME-FR-PTSI, CVL-FR-RWWP, CVL-FR-KQJD: a proxy has
// the definition of its tool, and gives the output or the refusal of its tool
// with every field the loop reads.
#[test]
fn a_proxy_answers_as_its_tool_does() {
    let text = "line one\n\"two\"";
    let tools = vec![
        tool("document", move |_| Ok(ToolOutput::text(text))),
        tool("data", |arguments| Ok(ToolOutput::json(json!({ "got": arguments })))),
        tool("refuse", |_| {
            Err(ToolExecutionError::new(ToolErrorKind::NotFound, "No such file.")
                .with_retryable(true)
                .with_code("gone"))
        }),
        tool("panic", |_| panic!("a tool that breaks")),
        tool("unsure", |_| Err(ToolExecutionError::other("It failed."))),
    ];
    let proxies = open("", tools.clone(), Vec::new());
    for (proxy, tool) in proxies.iter().zip(&tools) {
        let (a, b) = (proxy.definition(), tool.definition());
        assert_eq!((a.name, a.description), (b.name, b.description));
        assert_eq!(a.parameters.to_string(), b.parameters.to_string(), "byte for byte");
    }
    assert_eq!(call(&proxies[0], json!({})).unwrap().render(), text);
    let data = call(&proxies[1], json!({ "z": 1, "a": 2 })).unwrap();
    assert_eq!(data.render(), r#"{"got":{"z":1,"a":2}}"#);
    let refused = call(&proxies[2], json!({})).unwrap_err();
    assert_eq!(refused.message(), "No such file.");
    assert_eq!(
        (refused.kind(), refused.retryable(), refused.code()),
        (ToolErrorKind::NotFound, Some(true), Some("gone"))
    );
    let broken = call(&proxies[3], json!({})).unwrap_err();
    assert_eq!((broken.retryable(), broken.code()), (Some(false), Some("tool_failed")));
    let logged = crate::logging::BUFFER
        .query(&crate::logging::LogFilter::default(), None, crate::logging::BUFFER_CAPACITY)
        .unwrap();
    let failed = logged.records.iter().find(|r| r.message == "agent MCP tool call failed");
    assert_eq!(failed.expect("a defect is an error").level, crate::logging::LogLevel::Error);
    let unsure = call(&proxies[4], json!({})).unwrap_err();
    assert_eq!((unsure.retryable(), unsure.code()), (None, None), "what the tool did not state");
}

// CVL-FR-15, AME-FR-ZJRC: the turn ends on the call that set a flag, and not on
// the call that did not.
#[test]
fn a_result_says_whether_the_turn_ends() {
    let flag = Arc::new(AtomicBool::new(false));
    let set = Arc::clone(&flag);
    let tools = vec![
        tool("read", |_| Ok(ToolOutput::text("read"))),
        tool("propose", move |_| {
            set.store(true, Ordering::SeqCst);
            Ok(ToolOutput::text("proposed"))
        }),
    ];
    let server = TurnServer::open("", tools, vec![flag]).expect("a grant");
    on_app(Arc::clone(&server).connect()).expect("the client connects");
    let proxies = server.proxies();
    call(&proxies[0], json!({})).unwrap();
    assert!(!server.ended());
    call(&proxies[1], json!({})).unwrap();
    assert!(server.ended());
}

// AME-FR-TLTT: two calls of one grant run at the same time. The first one ends
// only after the second one ran.
#[test]
fn two_calls_of_one_grant_do_not_wait_for_each_other() {
    let (ran, wait) = std::sync::mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    let tools = vec![
        tool("first", move |_| {
            let limit = std::time::Duration::from_secs(20);
            lock(&wait).recv_timeout(limit).expect("the second call ran");
            Ok(ToolOutput::text("first"))
        }),
        tool("second", move |_| {
            let _ = ran.send(());
            Ok(ToolOutput::text("second"))
        }),
    ];
    let mut proxies = open("", tools, Vec::new()).into_iter();
    let (first, second) = (proxies.next().unwrap(), proxies.next().unwrap());
    let waiting = std::thread::spawn(move || call(&first, json!({})).unwrap().render());
    assert_eq!(call(&second, json!({})).unwrap().render(), "second");
    assert_eq!(waiting.join().expect("the first call ends"), "first");
}

// CVL-FR-IULT, AME-FR-BYBK: the grant ends when the turn drops its server and
// its tools.
#[test]
fn the_grant_ends_with_the_turn() {
    let grants = || lock(&agent_mcp_endpoint().unwrap().shared.grants).len();
    let tools = open("", vec![tool("a", |_| Ok(ToolOutput::text("a")))], Vec::new());
    assert_eq!(grants(), 1);
    drop(tools);
    assert_eq!(grants(), 0);
}

// AME-FR-GPRQ, PWN-FR-CTXT: two turns of two projects run at the
// same time, each in its own project. The first call ends only after the second
// one ran, so neither holds the other.
#[test]
fn two_projects_run_at_the_same_time_each_in_its_own_context() {
    let (ran, wait) = std::sync::mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    let here = || {
        let project = crate::project_scope::context::current().unwrap_or_default();
        Ok(ToolOutput::text(project))
    };
    let first = open(
        "/one",
        vec![tool("where", move |_| {
            let limit = std::time::Duration::from_secs(20);
            lock(&wait).recv_timeout(limit).expect("the other project ran");
            here()
        })],
        Vec::new(),
    );
    let second = open(
        "/two",
        vec![tool("where", move |_| {
            let _ = ran.send(());
            here()
        })],
        Vec::new(),
    );
    let waiting = std::thread::spawn(move || call(&first[0], json!({})).unwrap().render());
    assert_eq!(call(&second[0], json!({})).unwrap().render(), "/two");
    assert_eq!(waiting.join().expect("the first call ends"), "/one");
}

// AME-FR-ERCC, AME-FR-QVGE: a request of the current revision needs no session
// and no handshake, and a turn grant takes a body over the limit of a launch.
#[test]
fn a_turn_grant_takes_a_large_argument() {
    let proxies = open(
        "",
        vec![tool("size", |a| Ok(ToolOutput::text(a["z"].as_str().unwrap().len().to_string())))],
        Vec::new(),
    );
    assert_eq!(rmcp::model::ProtocolVersion::LATEST.as_str(), "2026-07-28");
    let large = "x".repeat(LAUNCH_BODY_LIMIT * 2);
    assert_eq!(call(&proxies[0], json!({ "z": large })).unwrap().render(), "131072");
}
