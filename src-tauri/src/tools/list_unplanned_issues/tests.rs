//! Tests for `LUI-list-unplanned-issues-tool.md`, against the fake GitHub
//! tracker. No test reaches a network.

use rig::tool::PortableTool;
use serde_json::{json, Value};

use super::*;
use crate::delivery::github::tests::fake::{issue, Mock, SECRET};
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::logging::{LogFilter, LogLevel};
use crate::tools::tests::plan_fixture::PlanFixture;

/// The plan of the fixture (#1 to #3), and four issues more: #290 and #291 are
/// open and not in the plan, #292 is closed, and #293 is in the Project with a
/// Type that the plan does not map.
fn fixture() -> PlanFixture {
    let f = PlanFixture::new();
    {
        let mut fake = f.h.fake.lock();
        let mut bug = issue(290, Some("Bug"));
        bug.title = "Export hangs".into();
        let mut closed = issue(292, Some("Bug"));
        closed.state = "closed".into();
        fake.issues.extend([issue(291, None), bug, closed]);
        fake.issue_labels.insert(290, vec!["export".into()]);
    }
    f.h.fake.board_issue(issue(293, Some("Question")), Some("Todo"));
    f
}

fn call(f: &PlanFixture, args: Value) -> Result<Value, PlanRefusal> {
    let tool: ListUnplannedIssuesTool<Mock> = ListUnplannedIssuesTool::new(f.app(), true);
    let args = serde_json::from_value(args).expect("arguments");
    tauri::async_runtime::block_on(tool.call(args))
        .map(|output| serde_json::to_value(output).expect("output"))
}

fn numbers(page: &Value) -> Vec<u64> {
    let rows = page["issues"].as_array().expect("rows");
    rows.iter().map(|row| row["number"].as_u64().expect("a number")).collect()
}

// LUI-FR-KVQD, LUI-FR-WMBT, LUI-FR-DRAX, LUI-FR-PCUY, LUI-FR-NGEK: the open issues
// with no plan item, with their facts and no more, in pages in the order of the
// number. The call writes nothing.
#[test]
fn the_open_issues_outside_the_plan_are_listed_in_pages() {
    let f = fixture();
    let all = call(&f, json!({})).unwrap();
    assert_eq!(numbers(&all), [290, 291, 293]);
    assert_eq!(
        all["issues"][0],
        json!({ "number": 290, "title": "Export hangs", "type": "Bug", "state": "open", "labels": ["export"] })
    );
    assert_eq!(all["issues"][1]["type"], Value::Null);
    assert_eq!(
        (&all["total"], &all["cut"], &all["planStale"]),
        (&json!(3), &json!(false), &json!(false))
    );
    for (args, offset, found) in [
        (json!({ "limit": 2 }), 0, vec![290, 291]),
        (json!({ "limit": 2, "offset": 2 }), 2, vec![293]),
        (json!({ "limit": 0 }), 0, vec![290]),
        (json!({ "offset": 9 }), 9, vec![]),
    ] {
        let page = call(&f, args.clone()).unwrap();
        assert_eq!((numbers(&page), &page["offset"]), (found, &json!(offset)), "{args}");
        assert_eq!(page["total"], 3, "{args}");
    }
    assert!(f.h.fake.writes().is_empty(), "{:?}", f.h.fake.writes());
}

// LUI-FR-TVLO: a repository with more open issues than one read takes says so.
#[test]
fn a_cut_read_says_so() {
    let open = OpenIssues { issues: Vec::new(), cut: true };
    assert!(page_of(open, &Planned::default(), 0, 1).cut);
}

// LUI-FR-BHRS: a first page reads the plan now, and a later page reads the cache.
// Where the read of the plan fails, the cache answers and the page says so.
#[test]
fn a_first_page_reads_the_plan_again() {
    let f = fixture();
    let joined = f.h.fake.lock().issues.iter().find(|i| i.number == 290).cloned().unwrap();
    f.h.fake.lock().issues.retain(|i| i.number != 290);
    f.h.fake.board_issue(joined, Some("Todo"));
    assert_eq!(numbers(&call(&f, json!({ "offset": 1 })).unwrap()), [291, 293], "from the cache");
    assert_eq!(numbers(&call(&f, json!({})).unwrap()), [291, 293]);
    f.h.fake.lock().project_read_error = Some("github_unreachable".into());
    let stale = call(&f, json!({})).unwrap();
    assert_eq!((numbers(&stale), &stale["planStale"]), (vec![291, 293], &json!(true)));
}

// LUI-FR-SQJF: a ticket line of a Flow item takes its issue out of the list, and a
// project with no plan lists each open issue.
#[test]
fn a_flow_plan_and_no_plan_decide_by_their_own_items() {
    let f = fixture();
    f.h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
    let item = r#"{ "id": "issue-291", "kind": "feature", "name": "X", "description": "Text.\n\nTicket: https://github.com/Acme/widgets/issues/290" }"#;
    f.h.write(
        ".synthesis/plan.flow",
        &format!(r#"{{ "version": 3, "items": [{item}], "edges": [] }}"#),
    );
    assert_eq!(numbers(&call(&f, json!({})).unwrap()), [1, 2, 3, 291, 293]);
    f.h.save_delivery_settings(&DeliverySettings::default());
    std::fs::remove_file(f.h.root().path().join(".synthesis/plan.flow")).unwrap();
    f.h.select_project(None);
    assert_eq!(numbers(&call(&f, json!({})).unwrap()), [1, 2, 3, 290, 291, 293]);
}

// LUI-FR-HZNE, LUI-FR-CWIM, LUI-FR-XAUZ, LUI-FR-JOPD: each refusal has its code. A
// turn that no person started sends no request, a plan that is not read gives no
// issue, and no record holds a title or a label.
#[test]
fn each_refusal_says_why_and_no_record_holds_an_issue() {
    let f = fixture();
    let buffer: &'static LogBuffer = Box::leak(Box::default());
    let refused = |by_person: bool| {
        let tool: ListUnplannedIssuesTool<Mock> =
            ListUnplannedIssuesTool::new(f.app(), by_person).with_buffer(buffer);
        let outcome = tauri::async_runtime::block_on(tool.call(Default::default()));
        outcome.map(|page| page.total).map_err(|r| (r.code, r.retryable))
    };
    let before = f.h.fake.calls().len();
    assert_eq!(refused(false), Err(("no_person_asked", false)));
    assert_eq!(f.h.fake.calls().len(), before);
    assert_eq!(refused(true), Ok(3));

    f.h.fake.lock().read_error = Some("github_unreachable".into());
    assert_eq!(refused(true), Err(("could_not_read", true)));
    f.h.fake.lock().read_error = None;
    // A Project with no read cache, so a failed read has no answer.
    f.h.select_project(Some("PVT_other"));
    for (error, code, retryable) in [
        ("github_unreachable", "plan_not_read", true),
        ("project_unavailable", "plan_unavailable", false),
    ] {
        f.h.fake.lock().project_read_error = Some(error.into());
        assert_eq!(refused(true), Err((code, retryable)), "{error}");
    }
    f.h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
    f.h.write(".synthesis/plan.flow", "no plan");
    assert_eq!(refused(true), Err(("plan_unavailable", false)));

    let filter = LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() };
    let records = buffer.query(&filter, None, 100).unwrap().records;
    assert_eq!(records.len(), 6);
    let records = format!("{records:?}");
    let private = ["Export hangs", "export", SECRET];
    assert_eq!(private.iter().position(|text| records.contains(text)), None, "in a record");
    f.close();
    assert_eq!(refused(true), Err(("no_project_open", false)));
    let none = issues_refusal(TicketError::NoRepository);
    assert_eq!((none.code, none.retryable), ("no_repository", false));
}
