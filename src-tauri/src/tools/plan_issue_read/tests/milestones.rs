//! PIR-FR-QMLB, PIR-FR-TWKD, PIR-FR-HCYN, PIR-FR-ZNSA, PIR-FR-NBCT,
//! PIR-FR-VNGK: the tool `list_plan_milestones`.

use super::*;
use crate::delivery::github::tests::fake::milestone;
use crate::tools::plan_issue_read::milestones::{ListPlanMilestonesTool, DESCRIPTION, NAME};

type Milestones = ListPlanMilestonesTool<Mock>;

fn tool(f: &PlanFixture) -> Milestones {
    Milestones::new(f.app(), f.origin())
}

fn numbers_of(output: &Value) -> Vec<u64> {
    output["milestones"].as_array().unwrap().iter().map(|m| m["number"].as_u64().unwrap()).collect()
}

/// The plan of the fixture has milestone 1 (open, with the open task #3). The
/// repository also has the closed milestone 2 with a closed issue, and the
/// closed milestone 3 that no plan issue names.
fn with_more_milestones(f: &PlanFixture) {
    let mut second = milestone(2, Some("2026-06-01"), "closed");
    second.title = "Second".into();
    let mut third = milestone(3, None, "closed");
    third.title = "Third".into();
    let mut done = issue(10, Some("Task"));
    done.state = "closed".into();
    done.milestone = Some(2);
    {
        let mut state = f.h.fake.lock();
        state.milestones.push(second);
        state.milestones.push(third);
    }
    f.h.fake.board_issue(done, None);
    f.refresh();
}

// PIR-FR-NBCT, PIR-FR-ZNSA: the tool is named as the spec says, its description
// says that it reads milestones and that the issues come from
// `list_plan_issues`, and a call changes nothing.
#[test]
fn the_tool_is_named_described_and_read_only() {
    let f = PlanFixture::new();
    assert_eq!(NAME, "list_plan_milestones");
    assert_eq!(<Milestones as PortableTool>::NAME, NAME);
    assert_eq!(tool(&f).description(), DESCRIPTION);
    assert!(DESCRIPTION.contains("It reads milestones only."));
    assert!(DESCRIPTION.contains("The issues of a milestone come from `list_plan_issues`."));
    let schema = tool(&f).parameters();
    assert_eq!(schema["properties"]["state"]["enum"], json!(["open", "closed"]));
    assert_eq!(schema.get("required"), None);
    let cache = f.h.cache();
    run(&tool(&f), json!({})).unwrap();
    assert_eq!(f.h.fake.lock().writes, 0, "the tool makes no write");
    assert_eq!(f.h.cache().map(|c| c.milestones.len()), cache.map(|c| c.milestones.len()));
}

// PIR-FR-QMLB, PIR-FR-TWKD: every milestone of the repository, open and closed,
// each with its due date, state, URL, and the count of its open and closed plan
// issues. A milestone that no plan issue names is listed too.
#[test]
fn every_milestone_of_the_repository_is_listed_with_its_plan_issue_counts() {
    let f = PlanFixture::new();
    with_more_milestones(&f);
    let out = run(&tool(&f), json!({})).unwrap();
    assert_eq!(numbers_of(&out), [1, 2, 3]);
    assert_eq!(
        (out["total"].clone(), out["offset"].clone(), out["stale"].clone()),
        (json!(3), json!(0), json!(false))
    );
    assert!(out["readAt"].as_str().is_some_and(|t| !t.is_empty()));
    let rows = out["milestones"].as_array().unwrap();
    let counts = |i: usize| (rows[i]["openIssues"].clone(), rows[i]["closedIssues"].clone());
    assert_eq!(counts(0), (json!(1), json!(0)));
    assert_eq!(counts(1), (json!(0), json!(1)));
    assert_eq!(counts(2), (json!(0), json!(0)));
    assert_eq!(rows[0]["title"], "Milestone 1");
    assert_eq!(rows[0]["due"], "2026-12-01");
    assert_eq!(rows[0]["state"], "open");
    assert_eq!(rows[0]["url"], "https://github.com/acme/widgets/milestone/1");
    assert_eq!(rows[2]["due"], Value::Null);
    assert_eq!(rows[0]["descriptionCut"], false);
}

// PIR-FR-QMLB: the list is filtered by `state` and paged by `limit` and
// `offset`, and the total is the count that matches.
#[test]
fn the_list_is_filtered_and_paged() {
    let f = PlanFixture::new();
    with_more_milestones(&f);
    let closed = run(&tool(&f), json!({ "state": "closed" })).unwrap();
    assert_eq!((numbers_of(&closed), closed["total"].clone()), (vec![2, 3], json!(2)));
    let open = run(&tool(&f), json!({ "state": "OPEN" })).unwrap();
    assert_eq!(numbers_of(&open), [1]);
    let page = run(&tool(&f), json!({ "limit": 1, "offset": 1 })).unwrap();
    assert_eq!(
        (numbers_of(&page), page["total"].clone(), page["offset"].clone()),
        (vec![2], json!(3), json!(1))
    );
    let past = run(&tool(&f), json!({ "offset": 9 })).unwrap();
    assert_eq!((numbers_of(&past), past["total"].clone()), (Vec::<u64>::new(), json!(3)));
    let wide = run(&tool(&f), json!({ "limit": 5000 })).unwrap();
    assert_eq!(numbers_of(&wide).len(), 3, "the limit is at most 100");
}

// PIR-FR-TWKD: a description is cut at 2000 characters with a flag.
#[test]
fn a_long_description_is_cut_with_a_flag() {
    let f = PlanFixture::new();
    {
        let mut state = f.h.fake.lock();
        state.milestones[0].description = "x".repeat(2500);
    }
    f.refresh();
    let out = run(&tool(&f), json!({})).unwrap();
    let row = &out["milestones"][0];
    assert_eq!(row["description"].as_str().unwrap().chars().count(), 2000);
    assert_eq!(row["descriptionCut"], true);
}

// PIR-FR-HCYN: the milestones are read from GitHub, so a milestone that was
// created after the last read of the plan is listed, and the read cache takes
// it.
#[test]
fn the_milestones_are_read_from_github_now() {
    let f = PlanFixture::new();
    let mut fresh = milestone(7, None, "open");
    fresh.title = "Fresh".into();
    f.h.fake.lock().milestones.push(fresh);
    f.h.fake.lock().calls.clear();
    let out = run(&tool(&f), json!({})).unwrap();
    assert_eq!(numbers_of(&out), [1, 7]);
    assert!(f.h.fake.calls().contains(&"read_milestones".to_string()));
    assert!(f.h.cache().unwrap().milestone(7).is_some());
}

// PIR-FR-HCYN: where the GitHub read fails, the answer comes from the read
// cache, marked `stale`, with the plan milestones alone: the open ones, and the
// closed ones that a plan issue names. The output names the error.
#[test]
fn a_failed_read_answers_the_plan_milestones_of_the_cache() {
    let f = PlanFixture::new();
    with_more_milestones(&f);
    let cached = f.h.cache().unwrap();
    f.h.fake.lock().read_error = Some("github_request_failed".into());
    let out = run(&tool(&f), json!({})).unwrap();
    assert_eq!(out["stale"], true);
    assert_eq!(out["error"], "github_request_failed");
    assert_eq!(out["readAt"], json!(cached.read_at));
    assert_eq!(numbers_of(&out), [1, 2], "milestone 3 is no plan milestone");
    assert_eq!(out["total"], 2);
}

// PIR-FR-HRXN, PIR-FR-APMQ: the refusals of the plan tools. A source that is no
// valid GitHub Project is **plan unavailable**, and no project open is the
// shared refusal. A refused call reads nothing.
#[test]
fn the_tool_refuses_without_a_plan_and_without_a_project() {
    let f = PlanFixture::new();
    f.h.select_project(None);
    f.h.fake.lock().calls.clear();
    let refused = run(&tool(&f), json!({})).unwrap_err();
    assert_eq!(refused.kind, ToolErrorKind::NotFound);
    assert!(!refused.retryable);
    assert_eq!(refused.message, unavailable("The project has no delivery source."));
    assert!(f.h.fake.calls().is_empty());
    f.close();
    let refused = run(&tool(&f), json!({})).unwrap_err();
    assert_eq!(refused, PlanRefusal::from(ToolRefusal::NoProjectOpen));
}

// PIR-FR-VNGK, TLC-FR-14: one DEBUG record names the tool and the count, and no
// record carries a title, a description, or a token.
#[test]
fn a_call_is_logged_without_content() {
    static BUFFER: crate::logging::LogBuffer = crate::logging::LogBuffer::new();
    let f = PlanFixture::new();
    {
        let mut state = f.h.fake.lock();
        state.milestones[0].title = "ZEBRA-TITLE".into();
        state.milestones[0].description = "ZEBRA-WORDS".into();
    }
    run(&Milestones::new(f.app(), f.origin()).with_buffer(&BUFFER), json!({})).unwrap();
    let records = BUFFER
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 1000)
        .unwrap()
        .records;
    let done: Vec<_> = records.iter().filter(|r| r.message == "tool call completed").collect();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].fields["tool"], "list_plan_milestones");
    assert_eq!(done[0].fields["count"], 1);
    let text = serde_json::to_string(&records).unwrap();
    assert!(!text.contains("ZEBRA") && !text.contains(SECRET));
}
