//! `RTC-task-coverage-tools.md`: the two tools of the task coverage check. The
//! rules of a report are tested in `factory::coverage`.

use serde_json::{json, Value};

use super::*;
use crate::factory::orchestrator::tests_fake::flow_harness;

// RTC-FR-YEEM, RTC-FR-HRHR, RTC-FR-BVJB: an agent reads the input, a wrong
// report comes back with each problem, and the right one gives the status that
// the application computed.
#[test]
fn an_agent_reads_reports_and_gets_the_computed_status() {
    let h = flow_harness();
    h.write("stories/f1.md", "### S1 Ask\n\n```gherkin\nScenario: one\n```\n");
    let read = ReadTaskCoverageTool::new(h.handle());
    let author = crate::comments::Participant::Agent {
        agent_id: "agent-1".into(),
        handle: "planner".into(),
        model: None,
        title: None,
    };
    let tool = ReportTaskCoverageTool::new(h.handle(), author);
    let input = || {
        let args = serde_json::from_value(json!({ "feature_id": " f1 " })).unwrap();
        serde_json::to_value(read.run(args).unwrap()).unwrap()
    };
    let report = |feature: &str, basis: &Value, requirements: Value| {
        let other = json!([{ "text": "Fast.", "state": "not_covered" }]);
        let args = json!({ "feature_id": feature, "basis": basis, "requirements": requirements, "other": other });
        tool.run(serde_json::from_value(args).unwrap())
    };
    let basis = input()["basis"].clone();
    assert_eq!(input()["last"], json!(null));
    let refused = report("f1", &basis, json!([])).unwrap_err();
    assert_eq!((refused.code, refused.retryable), ("bad_report", true));
    assert!(refused.message.ends_with("\n- S1.1: no answer."), "{}", refused.message);
    let gap = json!([{ "id": "S1.1", "state": "not_covered", "sources": null }]);
    assert_eq!(report("f1", &json!("x"), gap.clone()).unwrap_err().code, "stale_basis");
    assert_eq!(report("t1", &basis, gap.clone()).unwrap_err().code, "unknown_feature");
    let done = serde_json::to_value(report("f1", &basis, gap).unwrap()).unwrap();
    let expected = json!({ "status": "gaps", "open": ["S1.1", "Fast."], "unused": [], "notJudged": ["t1", "t2"] });
    assert_eq!(done, expected);
    assert_eq!(
        input()["last"],
        json!({ "status": "gaps", "old": false, "open": ["S1.1", "Fast."] })
    );
}

// RTC-FR-BVJB: a long list of problems is bounded and says so.
#[test]
fn a_bad_report_names_at_most_forty_problems() {
    let problems: Vec<String> = (0..43).map(|n| format!("AC{n}: no answer.")).collect();
    let message = FactoryToolRefusal::bad_report(&problems).message;
    assert_eq!(message.lines().count(), 42);
    assert!(message.ends_with("- and 3 more"));
}
