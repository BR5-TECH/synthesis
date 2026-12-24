//! The operations of `TCV-task-coverage.md` over a Flow plan on disk.

use serde_json::{json, Value};

use super::model::{CoverageReport, CoverageStatus, TaskCoverage};
use super::*;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::hld::ChangeRequestRef;
use crate::factory::orchestrator::ops_items::link_change_request_impl;
use crate::factory::orchestrator::ops_publish::record_unpublished_change_request;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
use crate::logging::{LogBuffer, LogFilter, LogLevel, BUFFER};

const TICKET: &str =
    "Summary.\n\n### S1 Ask\n\n```gherkin\nScenario: secret one\n  Given b\nScenario: two\n```\n";

/// `t1` has the OpenSpec change `c-t1`, `t2` has no change request, and the
/// draft `Two` has no task yet.
fn project() -> (Harness, FakeEffects, String) {
    let h = flow_harness();
    let fx = FakeEffects::default();
    h.write("stories/f1.md", TICKET);
    h.write("openspec/changes/c-t1/proposal.md", "Do one.\n");
    let app = h.handle();
    let cr = ChangeRequestRef::Openspec { change: "c-t1".into() };
    link_change_request_impl(&app, &BUFFER, &fx, "t1", cr).unwrap();
    let draft = crate::drafts::create_draft_impl(&h.root(), Some("Two"), None).unwrap().draft.id;
    record_unpublished_change_request(&app, &BUFFER, &fx, "f1", &draft).unwrap();
    (h, fx, draft)
}

fn answers(second: Value) -> Value {
    json!([
        { "id": "S1.1", "state": "covered", "sources": ["t1"], "evidence": "secret quote" },
        second,
    ])
}

fn report(basis: &str, requirements: Value) -> CoverageReport {
    serde_json::from_value(json!({ "basis": basis, "requirements": requirements })).unwrap()
}

fn read(h: &Harness, fx: &FakeEffects) -> super::model::CoverageInput {
    read_input(&h.handle(), &BUFFER, fx, "f1").unwrap()
}

fn record(h: &Harness, fx: &FakeEffects) -> TaskCoverage {
    let gap = json!({ "id": "S1.2", "state": "not_covered" });
    let report = report(&read(h, fx).basis, answers(gap));
    record_impl(&h.handle(), &BUFFER, fx, "f1", "planner", report).unwrap()
}

fn loaded(h: &Harness, fx: &FakeEffects) -> Vec<TaskCoverage> {
    load_impl(&h.handle(), &BUFFER, fx).unwrap()
}

// TCV-FR-TKSR, TCV-FR-YUSN, TCV-FR-TNLP, TCV-FR-GSUO: the input holds each change
// request of the feature, with and without a task, and the item with none. A
// report gives one stored result with the names, and a new one replaces it.
#[test]
fn a_report_gives_one_result_of_the_feature() {
    let (h, fx, draft) = project();
    let input = read(&h, &fx);
    let ids: Vec<&str> = input.requirements.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["S1.1", "S1.2"]);
    let names = json!([
        { "id": "c-t1", "itemId": "t1", "name": "c-t1" },
        { "id": draft, "itemId": null, "name": "Two" },
    ]);
    assert_eq!(serde_json::to_value(&input.change_requests).unwrap(), names);
    assert_eq!(input.not_judged[0].item_id, "t2");
    assert!(input.last.is_none() && loaded(&h, &fx).is_empty());

    let result = record(&h, &fx);
    assert_eq!((result.status, result.old), (CoverageStatus::Gaps, false));
    assert_eq!(result.unused, std::slice::from_ref(&draft));
    assert_eq!(serde_json::to_value(&result.change_requests).unwrap(), names);
    assert_eq!(loaded(&h, &fx), [result]);
    assert_eq!(read(&h, &fx).last.unwrap().open, ["S1.2"]);

    let all = json!({ "id": "S1.2", "state": "covered", "sources": [draft], "evidence": "e" });
    let next = report(&read(&h, &fx).basis, answers(all));
    record_impl(&h.handle(), &BUFFER, &fx, "f1", "planner", next).unwrap();
    let now = loaded(&h, &fx);
    assert_eq!((now.len(), now[0].status), (1, CoverageStatus::Enough));
}

// TCV-FR-OPVQ, TCV-FR-YRVD, TCV-FR-XPHA: a change of the ticket, of the text of a
// change request, and of the set makes the result old, and the text of before
// makes it current again. The name of the plan and an edge change nothing.
#[test]
fn a_result_is_old_when_its_text_changed() {
    let (h, fx, draft) = project();
    record(&h, &fx);
    let old = || {
        let snapshot = Snapshot::take(&h.handle(), &fx).unwrap();
        let named = old_results(&snapshot);
        assert_eq!(!named.is_empty(), loaded(&h, &fx)[0].old, "both reads agree");
        !named.is_empty()
    };
    assert!(!old());
    for (path, before, after) in [
        ("stories/f1.md", TICKET, "### S1 Ask\n"),
        ("openspec/changes/c-t1/proposal.md", "Do one.\n", "Do more.\n"),
    ] {
        h.write(path, after);
        assert!(old(), "{path}");
        h.write(path, before);
        assert!(!old(), "{path}");
    }
    let plan = crate::factory::orchestrator::tests_fake::FLOW;
    let mut body: Value =
        serde_json::from_str(&h.root().read_text(h.root().path().join(plan)).unwrap()).unwrap();
    body["name"] = json!("Another name");
    body["edges"] = json!([]);
    h.write(plan, &body.to_string());
    assert!(!old(), "an edge is not text");
    crate::drafts::set_draft_status_impl(&h.root(), &draft, crate::drafts::DraftStatus::Archived)
        .unwrap();
    assert!(old(), "a dropped change request");
}

// TCV-FR-EPRR: the paths that a stored result rests on.
#[test]
fn a_changed_path_reaches_the_results_that_rest_on_it() {
    let (h, fx, _) = project();
    let touched = |path: &str| rests_on_any(&h.handle(), &[path.to_string()]);
    assert!(!touched("stories/f1.md"), "no result yet");
    record(&h, &fx);
    for (path, rests) in [
        ("stories/f1.md", true),
        ("openspec/changes/c-t1/tasks.md", true),
        ("openspec/changes/c-t10/tasks.md", false),
        ("README.md", false),
        ("src/main.rs", false),
    ] {
        assert_eq!(touched(path), rests, "{path}");
    }
}

// TCV-FR-OBKM, TCV-FR-DOPS: a refused report stores nothing. TCV-FR-LMOX: no log
// record holds the text of a requirement or of an evidence.
#[test]
fn a_refused_report_stores_nothing_and_no_log_holds_a_text() {
    static LOG: LogBuffer = LogBuffer::new();
    let (h, fx, _) = project();
    let app = h.handle();
    let gap = || json!({ "id": "S1.2", "state": "not_covered" });
    let basis = read(&h, &fx).basis;
    let send = |item: &str, basis: &str, requirements: Value| {
        record_impl(&app, &LOG, &fx, item, "planner", report(basis, requirements))
    };
    assert!(matches!(send("f1", "older", answers(gap())), Err(RecordError::StaleBasis)));
    assert!(
        matches!(send("f1", &basis, json!([gap()])), Err(RecordError::BadReport(p)) if p == ["S1.1: no answer."])
    );
    for (item, code) in [("t1", "not_a_feature"), ("zz", "unknown_item")] {
        assert!(
            matches!(send(item, &basis, json!([])), Err(RecordError::Factory(e)) if e.code == code),
            "{item}"
        );
    }
    assert!(loaded(&h, &fx).is_empty());
    send("f1", &basis, answers(gap())).unwrap();
    let debug = LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() };
    let text = serde_json::to_string(&LOG.query(&debug, None, 1000).unwrap().records).unwrap();
    assert!(text.contains("stale_basis") && text.contains("bad_report"));
    assert!(!text.contains("secret") && !text.contains("Secret"), "{text}");
}

// TCV-FR-FANA: a result with gaps changes no status, no approval, and no item
// of the decision inbox.
#[test]
fn a_result_with_gaps_blocks_nothing() {
    let (h, fx, _) = project();
    let app = h.handle();
    let seen = || {
        let snapshot = Snapshot::take(&app, &fx).unwrap();
        let inbox = crate::factory::inbox::ops::list_impl(&app, &BUFFER, &fx).unwrap();
        (snapshot.view.items, inbox.iter().map(|i| i.id.clone()).collect::<Vec<_>>())
    };
    let before = seen();
    record(&h, &fx);
    assert_eq!(seen(), before);
    let revision = Snapshot::take(&app, &fx).unwrap().plan.revision;
    let approved =
        crate::factory::orchestrator::ops_items::approve_impl(&app, &BUFFER, &fx, "f1", &revision);
    assert!(approved.is_ok(), "{approved:?}");
}
