//! The operations of `TCV-task-coverage.md` over a Flow plan on disk.

use serde_json::{json, Value};

use super::model::{CoverageReport, CoverageStatus, TaskCoverage};
use super::*;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::hld::ChangeRequestRef;
use crate::factory::orchestrator::events::FACTORY_CHANGED;
use crate::factory::orchestrator::model::ItemStatus;
use crate::factory::orchestrator::ops_create_tasks::{create_feature_tasks_impl, CreateTasks};
use crate::factory::orchestrator::ops_items::link_change_request_impl;
use crate::factory::orchestrator::ops_publish::record_unpublished_change_request;
use crate::factory::orchestrator::recompute;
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
    h.write("openspec/changes/c-t1/proposal.md", "Do one. A secret quote of the change.\n");
    let app = h.handle();
    let cr = ChangeRequestRef::Openspec { change: "c-t1".into() };
    link_change_request_impl(&app, &BUFFER, &fx, "t1", cr).unwrap();
    let made = crate::drafts::create_draft_impl(&h.root(), Some("Two"), None).unwrap();
    let draft = made.draft.id;
    crate::drafts::save_draft_file_impl(&h.root(), &draft, &made.file, "Do two.\n").unwrap();
    record_unpublished_change_request(&app, &BUFFER, &fx, "f1", &draft).unwrap();
    (h, fx, draft)
}

fn answers(second: Value) -> Value {
    json!([
        { "id": "S1.1", "state": "covered", "sources": ["t1"], "evidence": "a secret quote of the change" },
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
        { "id": "c-t1", "kind": "openspec", "itemId": "t1", "name": "c-t1" },
        { "id": draft, "kind": "draft", "itemId": null, "name": "Two" },
    ]);
    assert_eq!(serde_json::to_value(&input.change_requests).unwrap(), names);
    assert_eq!(input.not_judged[0].item_id, "t2");
    assert!(input.last.is_none() && loaded(&h, &fx).is_empty());

    let result = record(&h, &fx);
    assert_eq!((result.status, result.old), (CoverageStatus::Gaps, false));
    assert_eq!(result.unused, std::slice::from_ref(&draft));
    // The whole payload, as the surface reads it.
    let mut wire = serde_json::to_value(loaded(&h, &fx)).unwrap();
    assert!(wire[0].as_object_mut().unwrap().remove("at").is_some_and(|at| at.is_string()));
    let expected = json!([{
        "featureId": "f1", "status": "gaps", "old": false, "agent": "planner",
        "requirements": [
            { "id": "S1.1", "kind": "scenario", "title": "secret one", "state": "covered",
              "sources": ["c-t1"], "evidence": "a secret quote of the change", "missing": "" },
            { "id": "S1.2", "kind": "scenario", "title": "two", "state": "not_covered",
              "sources": [], "evidence": "", "missing": "" },
        ],
        "other": [], "unused": [draft], "changeRequests": names,
        "notJudged": [{ "itemId": "t2", "name": "T2" }],
    }]);
    assert_eq!(wire, expected);

    let all =
        json!({ "id": "S1.2", "state": "covered", "sources": [draft], "evidence": "Do two." });
    let next = report(&read(&h, &fx).basis, answers(all));
    record_impl(&h.handle(), &BUFFER, &fx, "f1", "planner", next).unwrap();
    let now = loaded(&h, &fx);
    assert_eq!((now.len(), now[0].status), (1, CoverageStatus::Enough));

    // A result with a status that this version does not have is no result.
    let snapshot = Snapshot::take(&h.handle(), &fx).unwrap();
    let path = snapshot.home.dir.path().join("coverage.json");
    let text = snapshot.home.dir.read_text(&path).unwrap();
    let old = text.replace("\"status\": \"enough\"", "\"status\": \"incomplete\"");
    assert_ne!(old, text);
    snapshot.home.dir.write_text_atomic(&path, &old).unwrap();
    assert!(loaded(&h, &fx).is_empty());
    record(&h, &fx);
    assert_eq!(loaded(&h, &fx).len(), 1);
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
        assert_eq!(!named.is_empty(), read(&h, &fx).last.unwrap().old, "the agent too");
        !named.is_empty()
    };
    assert!(!old());
    for (path, before, after) in [
        ("stories/f1.md", TICKET, "### S1 Ask\n"),
        (
            "openspec/changes/c-t1/proposal.md",
            "Do one. A secret quote of the change.\n",
            "Do more.\n",
        ),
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

// TCV-FR-EPRR, FOR-FR-NUTN: a change of a path that a stored result rests on
// makes a pass of the orchestrator.
#[test]
fn a_changed_path_reaches_the_results_that_rest_on_it() {
    let (h, fx, _) = project();
    let touched = |path: &str| {
        let before = recompute::scheduled_for_test();
        recompute::note_changed_paths(&h.handle(), &h.root(), &[path.to_string()]);
        recompute::scheduled_for_test() > before
    };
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

// TCV-FR-XPHA, FOR-FR-NUTN: a stored report tells the surfaces, and so does the
// pass that finds a result old. A pass with no change is silent. An edit of a
// draft makes a pass.
#[test]
fn the_surfaces_hear_of_a_new_and_of_an_old_result() {
    use tauri::Listener as _;
    let (h, fx, _) = project();
    let app = h.handle();
    let seen = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = seen.clone();
    app.listen_any(FACTORY_CHANGED, move |_| {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    let events = || seen.swap(0, std::sync::atomic::Ordering::SeqCst);
    let pass = || recompute::recompute_impl(&app, &BUFFER, &fx);
    pass();
    events();
    record(&h, &fx);
    assert_eq!(events(), 1, "a stored report");
    pass();
    assert_eq!(events(), 0, "nothing changed");
    h.write("stories/f1.md", "### S1 Ask\n");
    pass();
    assert_eq!(events(), 1, "the result is old now");
    assert!(recompute::SOURCE_EVENTS.contains(&crate::draft_watcher::DRAFT_PROMPT_CHANGED));
}

// TCV-FR-OPVQ, TCV-FR-TKSR: the author creates the tasks after the check, and the
// result stays current: the texts are the same.
#[test]
fn the_creation_of_the_tasks_keeps_the_result() {
    let (h, fx, draft) = project();
    record(&h, &fx);
    let plan_revision = Snapshot::take(&h.handle(), &fx).unwrap().plan.revision;
    let args = CreateTasks {
        feature_id: "f1",
        plan_revision: &plan_revision,
        order: &[],
        only: None,
        approve: false,
    };
    assert!(create_feature_tasks_impl(&h.handle(), &BUFFER, &fx, args).unwrap().complete);
    let now = &loaded(&h, &fx)[0];
    assert!(!now.old);
    let two = now.change_requests.iter().find(|c| c.id == draft).unwrap();
    assert!(two.item_id.is_some(), "the task exists");
}

// TCV-FR-YRVD, TCV-FR-EPRR, TCV-FR-OKRW: after the merge, the run and the archive
// of an OpenSpec change make no result old, and its text can still be quoted. A
// specification that a result names makes it old only when the quote is gone.
#[test]
fn a_merge_keeps_the_result_and_a_lost_quote_does_not() {
    let (h, fx, _) = project();
    h.write("specifications/core/A-a.md", "# Alpha\n\nThe second case is built here.\n");
    let spec = "specifications/core/A-a.md";
    let second = json!({ "id": "S1.2", "state": "covered", "sources": [spec, "t1"], "evidence": "second case is built" });
    let send = || {
        let next = report(&read(&h, &fx).basis, answers(second.clone()));
        record_impl(&h.handle(), &BUFFER, &fx, "f1", "planner", next).unwrap()
    };
    assert_eq!(send().status, CoverageStatus::Enough);
    assert!(rests_on_any(&h.handle(), &[spec.to_string()]));
    let old = |merged: bool| {
        let mut snapshot = Snapshot::take(&h.handle(), &fx).unwrap();
        if merged {
            let t1 = snapshot.view.items.iter_mut().find(|i| i.item_id == "t1").unwrap();
            t1.status = ItemStatus::Merged;
        }
        !old_results(&snapshot).is_empty()
    };
    h.write(spec, "# Alpha\n\nMore.\n\nThe second case is built here.\n");
    assert!(!old(false), "the quote stands");
    h.write(spec, "# Alpha\n");
    assert!(old(false), "the quote is gone");
    h.root().delete_under(h.root().path(), spec, false).unwrap();
    assert!(old(false), "the specification is gone");
    h.write(spec, "The second case is built here.\n");
    // The merge archives the change, and its run edited it.
    h.root().delete_under(h.root().path(), "openspec/changes/c-t1", true).unwrap();
    h.write(
        "openspec/changes/archive/2026-12-24-c-t1/proposal.md",
        "Done. A secret quote of the change.\n",
    );
    assert!(old(false) && !old(true), "only the text of merged work is free");
    assert_eq!(send().status, CoverageStatus::Enough, "a quote from the archive");
}

// TCV-FR-TKSR, TCV-FR-YUSN: a dropped task is no part of the check, and a
// feature that is merged or dropped has no result to renew.
#[test]
fn the_state_of_the_items_decides_what_counts() {
    let (h, fx, _) = project();
    record(&h, &fx);
    h.write("stories/f1.md", "### S1 Ask\n");
    for (item, status, old) in [
        ("f1", ItemStatus::Waiting, vec!["f1"]),
        ("f1", ItemStatus::Merged, vec![]),
        ("f1", ItemStatus::Dropped, vec![]),
    ] {
        let mut snapshot = Snapshot::take(&h.handle(), &fx).unwrap();
        snapshot.view.items.iter_mut().find(|i| i.item_id == item).unwrap().status = status;
        assert_eq!(old_results(&snapshot), old, "{status:?}");
    }
    h.write("stories/f1.md", TICKET);
    let mut snapshot = Snapshot::take(&h.handle(), &fx).unwrap();
    assert!(old_results(&snapshot).is_empty());
    let t2 = snapshot.view.items.iter_mut().find(|i| i.item_id == "t2").unwrap();
    t2.status = ItemStatus::Dropped;
    assert_eq!(old_results(&snapshot), ["f1"], "the set of items changed");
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
    assert!(text.contains("\"gaps\":1") && text.contains("\"feature_id\":\"f1\""), "{text}");
    assert!(!text.contains("secret"), "{text}");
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
