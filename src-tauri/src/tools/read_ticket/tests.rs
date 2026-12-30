//! Tests for `RTK-read-ticket-tool.md`, against the fake GitHub tracker. No test
//! reaches a network.

use rig::tool::PortableTool;
use serde_json::{json, Value};

use super::*;
use crate::delivery::github::tests::fake::{issue, link, Mock, SECRET};
use crate::logging::{LogFilter, LogLevel};
use crate::tasks::{create_github_shadow_task, GithubClaimState, GithubIssueLink};
use crate::tools::tests::plan_fixture::PlanFixture;

const PAGE: &str = "https://github.com/acme/widgets/issues/290";

/// The plan of the fixture, and the ticket #290, which is not in the plan.
fn fixture() -> PlanFixture {
    let f = PlanFixture::new();
    let mut ticket = issue(290, Some("Bug"));
    ticket.title = "Export hangs".into();
    ticket.body = "It hangs.\n\n![a](https://x.test/a.png) and ![b](https://x.test/b.png)".into();
    f.h.fake.lock().issues.push(ticket);
    f
}

fn call(f: &PlanFixture, by_person: bool, ticket: Value) -> Result<Value, PlanRefusal> {
    let tool: ReadTicketTool<Mock> = ReadTicketTool::new(f.app(), by_person);
    let args = serde_json::from_value(json!({ "ticket": ticket })).expect("arguments");
    tauri::async_runtime::block_on(tool.call(args))
        .map(|output| serde_json::to_value(output).expect("output"))
}

// RTK-FR-PZOX, RTK-FR-TMLD, RTK-FR-WZYG, RTK-FR-XWJN, RTK-FR-JSUK: a ticket outside
// the plan is read whole, with the counts of its comments and images, and the call
// writes nothing.
#[test]
fn a_ticket_outside_the_plan_is_read() {
    let f = fixture();
    for named in [json!(290), json!("#290"), json!(PAGE)] {
        let read = call(&f, true, named.clone()).unwrap();
        assert_eq!(read["title"], "Export hangs", "{named}");
        assert_eq!(read["url"], PAGE);
        assert_eq!((&read["type"], &read["kind"]), (&json!("Bug"), &json!("defect")));
        assert_eq!((&read["comments"], &read["images"]), (&json!(2), &json!(2)));
        assert_eq!((&read["plan"], &read["tasks"]), (&Value::Null, &json!([])));
        assert_eq!(read["planUnread"], false);
    }
    assert!(f.h.fake.writes().is_empty(), "{:?}", f.h.fake.writes());
}

// RTK-FR-TMLD, RTK-FR-AQKD: the answer has each fact of the ticket as GitHub holds it
// now, and the record of the call has none of its words.
#[test]
fn an_answer_has_each_fact_and_a_record_none() {
    let f = fixture();
    {
        let mut fake = f.h.fake.lock();
        let ticket = fake.issues.iter_mut().find(|i| i.number == 290).unwrap();
        ticket.body = "It hangs.".into();
        ticket.parent = Some(link(2, "open"));
        ticket.blocked_by = vec![link(3, "open")];
        ticket.state = "closed".into();
        fake.issue_labels.insert(290, vec!["export".into()]);
    }
    let buffer: &'static LogBuffer = Box::leak(Box::default());
    let tool: ReadTicketTool<Mock> = ReadTicketTool::new(f.app(), true).with_buffer(buffer);
    let args = serde_json::from_value(json!({ "ticket": 290 })).unwrap();
    let read = tauri::async_runtime::block_on(tool.call(args)).unwrap();
    let read = serde_json::to_value(read).unwrap();
    for (key, value) in [
        ("number", json!(290)),
        ("description", json!("It hangs.")),
        ("state", json!("closed")),
        ("labels", json!(["export"])),
        ("parent", json!(2)),
        ("blockedBy", json!([3])),
        ("writer", json!("mira")),
    ] {
        assert_eq!(read[key], value, "{key}");
    }
    let filter = LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() };
    let records = buffer.query(&filter, None, 100).unwrap().records;
    assert_eq!(records.len(), 1);
    let records = format!("{records:?}");
    let private = ["hangs", "mira", "issues/290", SECRET];
    assert_eq!(private.iter().position(|text| records.contains(text)), None, "in a record");
}

// RTK-FR-TMLD: a long description is cut and says so. RTK-FR-JSUK: a Type that maps
// to nothing gives no kind.
#[test]
fn a_long_ticket_with_no_type_says_so() {
    let f = fixture();
    let mut long = issue(291, None);
    long.body = "x".repeat(BODY_MAX_CHARS + 1);
    f.h.fake.lock().issues.push(long);
    let read = call(&f, true, json!(291)).unwrap();
    assert_eq!(read["description"].as_str().unwrap().len(), BODY_MAX_CHARS);
    assert_eq!((&read["descriptionCut"], &read["kind"]), (&json!(true), &Value::Null));
}

// RTK-FR-IRSE: a ticket of the plan names its item, and a claimed ticket its task.
#[test]
fn the_place_of_a_ticket_is_named() {
    let f = fixture();
    let read = call(&f, true, json!(2)).unwrap();
    assert_eq!(read["plan"]["id"], "issue-2");
    assert_eq!(read["plan"]["status"], "not_approved");

    let link = GithubIssueLink {
        repository_host: "github.com".into(),
        repository_owner: "acme".into(),
        repository_name: "widgets".into(),
        issue_number: 290,
        issue_url: PAGE.into(),
        project_node_id: "P".into(),
        claim_state: GithubClaimState::Claimed,
    };
    let made = create_github_shadow_task(&f.h.root(), "Export hangs", "Fix it", link).unwrap();
    let read = call(&f, true, json!(290)).unwrap();
    assert_eq!(read["tasks"], json!([{ "id": made.task.id, "name": "Export hangs" }]));

    // The tasks under a feature deliver it.
    let part = crate::tasks::create_task_impl(&f.h.root(), Some("Relay"), None).unwrap().task.id;
    crate::factory::orchestrator::ops_publish::attach_task(
        &f.app(),
        &BUFFER,
        &crate::factory::orchestrator::effects::LiveEffects,
        "issue-3",
        &part,
    )
    .unwrap();
    let read = call(&f, true, json!(2)).unwrap();
    assert_eq!(read["tasks"], json!([{ "id": part, "name": "Relay" }]));
}

// RTK-FR-ZHGS, RTK-FR-BXWM: the tool needs no plan, and says when it could not read one.
#[test]
fn a_ticket_is_read_with_no_plan_and_with_one_that_is_broken() {
    use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
    let f = fixture();
    f.h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
    for (flow, unread) in
        [(r#"{ "version": 3, "items": [], "edges": [] }"#, false), ("no plan", true)]
    {
        f.h.write(".synthesis/plan.flow", flow);
        let read = call(&f, true, json!(290)).unwrap();
        assert_eq!((&read["title"], &read["plan"]), (&json!("Export hangs"), &Value::Null));
        assert_eq!(read["planUnread"], unread, "{flow}");
    }
}

// RTK-FR-ZHGS, RTK-FR-EDKU, RTK-FR-WOLG, RTK-FR-ETSG, RTK-FR-QUIO, RTK-FR-AQKD: each
// refusal has its words. One that needs no read sends no request, and no record holds
// what the author wrote.
#[test]
fn each_refusal_says_why() {
    let f = fixture();
    f.h.fake.lock().pull_requests.push(294);
    let buffer: &'static LogBuffer = Box::leak(Box::default());
    for (what, by_person, ticket, code, reads) in [
        ("an event", false, json!(290), "no_person_asked", false),
        ("a word", true, json!("the export ticket"), "not_a_ticket_address", false),
        (
            "another repository",
            true,
            json!("https://github.com/acme/other/issues/290"),
            "another_repository",
            false,
        ),
        (
            "another host",
            true,
            json!("https://git.acme.test/acme/widgets/issues/290"),
            "another_repository",
            false,
        ),
        ("a pull request", true, json!(294), "pull_request", true),
        ("nothing", true, json!(999), "no_such_ticket", true),
    ] {
        let before = f.h.fake.calls().len();
        let tool: ReadTicketTool<Mock> =
            ReadTicketTool::new(f.app(), by_person).with_buffer(buffer);
        let args = serde_json::from_value(json!({ "ticket": ticket })).unwrap();
        let refusal = tauri::async_runtime::block_on(tool.call(args)).expect_err(what);
        assert_eq!(refusal.code, code, "{what}");
        assert_eq!(f.h.fake.calls().len() > before, reads, "{what}");
    }
    f.h.fake.lock().read_error = Some("github_unreachable".into());
    let refusal = call(&f, true, json!(290)).unwrap_err();
    assert_eq!((refusal.code, refusal.retryable), ("could_not_read", true));
    let filter = LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() };
    let records = buffer.query(&filter, None, 100).unwrap().records;
    assert_eq!(records.len(), 6);
    let records = format!("{records:?}");
    let private = ["export ticket", "acme/other", SECRET];
    assert_eq!(private.iter().position(|text| records.contains(text)), None, "in a record");
    f.close();
    assert_eq!(call(&f, true, json!(290)).unwrap_err().code, "no_project_open");
}
