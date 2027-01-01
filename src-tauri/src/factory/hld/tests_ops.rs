//! The tests of the HLD index operations on an open project
//! (`HLI-hld-index.md` HLI-FR-MNWL, HLI-FR-WQSZ, HLI-FR-YBBI, HLI-FR-KMWT,
//! HLI-FR-LDDU, HLI-FR-KCYB, HLI-FR-XVSQ), in a mock application.

use serde_json::json;

use super::ops::{
    confirm_links, decide_part_impl, load_gaps_impl, load_index_impl, load_trace_impl,
    next_requirement_ids, report_check_impl,
};
use super::store::{self, PartDecision};
use super::watch::touches_index;
use super::*;
use crate::delivery::github::tests::fake::{listen, Harness};
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::factory::error::ERR_NO_PROJECT_OPEN;
use crate::factory::settings::{set_settings_impl, FactorySettings};
use crate::logging::{LogBuffer, LogFilter, LogLevel, BUFFER};

const TITLE: &str = "Secret feature title";

fn hld_text() -> String {
    format!("- A-1 {TITLE}. Hidden HLD text shall stay.\n- A-2 Other shall.\n")
}

fn set_paths(h: &Harness, paths: Option<Vec<&str>>) {
    let settings = FactorySettings {
        hld_paths: paths.map(|p| p.into_iter().map(str::to_string).collect()),
        proof_of_delivery: true,
        ..FactorySettings::default()
    };
    set_settings_impl(&h.handle(), &BUFFER, settings).unwrap();
}

fn flow_source(h: &Harness) {
    let body = json!({ "version": 3, "name": "Plan", "items": [
        { "id": "f1", "kind": "feature", "name": "F1", "hld": ["A-1"] },
        { "id": "t1", "kind": "task", "name": "T1", "parentId": "f1" },
        { "id": "t2", "kind": "task", "name": "T2", "hld": ["Q-7"] }
    ] });
    h.write(".synthesis/plan.flow", &body.to_string());
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
}

/// HLI-FR-MNWL, HLI-FR-WQSZ: with the setting unset, the HLD is
/// `docs/HLD.md` where it exists and nothing otherwise. With the setting set,
/// the files come in its order, and a file that does not exist is `missing`.
#[test]
fn the_index_reads_the_hld_files_of_the_settings() {
    let h = Harness::new();
    let empty = load_index_impl(&h.handle(), &BUFFER).unwrap();
    assert!(empty.files.is_empty() && empty.duplicates.is_empty());

    h.write("docs/HLD.md", &hld_text());
    let index = load_index_impl(&h.handle(), &BUFFER).unwrap();
    assert_eq!(index.files.len(), 1);
    assert_eq!(index.files[0].path, DEFAULT_HLD_PATH);
    assert_eq!(index.part_count(), 2);

    h.write("core/HLD.md", "- C-1 Core.\n- A-2 Dup.\n");
    set_paths(&h, Some(vec!["core/HLD.md", "gone/HLD.md", "docs/HLD.md"]));
    let index = load_index_impl(&h.handle(), &BUFFER).unwrap();
    let files: Vec<(&str, bool, usize)> =
        index.files.iter().map(|f| (f.path.as_str(), f.missing, f.parts.len())).collect();
    assert_eq!(
        files,
        [("core/HLD.md", false, 2), ("gone/HLD.md", true, 0), ("docs/HLD.md", false, 1)]
    );
    assert_eq!(index.duplicates[0].id, "A-2");
    assert_eq!(index.duplicates[0].path, "docs/HLD.md");

    set_paths(&h, Some(vec![]));
    assert!(load_index_impl(&h.handle(), &BUFFER).unwrap().files.is_empty(), "none named");
}

/// HLI-FR-YBBI, HLI-FR-KMWT, HLI-FR-RIGY: the trace and the gaps read the
/// plan of the delivery source. A project with no source has an empty plan.
#[test]
fn the_trace_and_the_gaps_read_the_delivery_plan() {
    let h = Harness::new();
    h.write("docs/HLD.md", &hld_text());
    let gaps = load_gaps_impl(&h.handle(), &BUFFER, &PlanFacts).unwrap();
    assert_eq!(gaps.unplanned, ["A-1", "A-2"], "no delivery source");

    flow_source(&h);
    let trace = load_trace_impl(&h.handle(), &BUFFER, &PlanFacts, "A-1").unwrap();
    let items: Vec<&str> = trace.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(items, ["f1", "t1"]);
    let gaps = load_gaps_impl(&h.handle(), &BUFFER, &PlanFacts).unwrap();
    assert_eq!(gaps.unplanned, ["A-2"]);
    assert!(gaps.off_hld.is_empty());
    assert_eq!(gaps.unknown_citations[0].feature_id, "Q-7");

    let refused = load_trace_impl(&h.handle(), &BUFFER, &PlanFacts, "Q-7").unwrap_err();
    assert_eq!(refused.code, crate::factory::error::ERR_UNKNOWN_FEATURE);

    // A Flow that fails validation refuses with the error of the plan read.
    h.write(".synthesis/plan.flow", "{ \"version\": 2 }");
    let refused = load_gaps_impl(&h.handle(), &BUFFER, &PlanFacts).unwrap_err();
    assert_eq!(refused.code, "flow_invalid");
}

/// HLI-FR-TICP: `load_hld_trace` and `load_hld_gaps` refuse with the error of
/// the plan read, `flow_invalid` with its report, and use no empty plan.
#[test]
fn the_trace_and_the_gaps_refuse_with_the_plan_read_error() {
    let h = Harness::new();
    h.write("docs/HLD.md", &hld_text());
    flow_source(&h);
    h.write(".synthesis/plan.flow", "{ \"version\": 2 }");
    let trace = load_trace_impl(&h.handle(), &BUFFER, &PlanFacts, "A-1").unwrap_err();
    assert_eq!(trace.code, "flow_invalid");
    assert!(trace.report.is_some(), "the refusal carries the report");
    let gaps = load_gaps_impl(&h.handle(), &BUFFER, &PlanFacts).unwrap_err();
    assert_eq!(gaps.code, "flow_invalid");
    assert!(gaps.report.is_some(), "the refusal carries the report");
}

/// HLI-FR-XVSQ: each operation refuses with `no_project_open` when no project
/// is open, and logs the refusal.
#[test]
fn each_operation_refuses_without_a_project() {
    static LOG: LogBuffer = LogBuffer::new();
    let h = Harness::with_buffer(&LOG);
    h.close();
    let app = h.handle();
    assert_eq!(load_index_impl(&app, &LOG).unwrap_err().code, ERR_NO_PROJECT_OPEN);
    assert_eq!(
        load_trace_impl(&app, &LOG, &PlanFacts, "A-1").unwrap_err().code,
        ERR_NO_PROJECT_OPEN
    );
    assert_eq!(load_gaps_impl(&app, &LOG, &PlanFacts).unwrap_err().code, ERR_NO_PROJECT_OPEN);
    let page = LOG
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 100)
        .unwrap();
    let refusals =
        page.records.iter().filter(|r| r.message == "hld index operation refused").count();
    assert_eq!(refusals, 3);
}

/// HLI-FR-KCYB: each operation logs its outcome with the counts of files and
/// parts, and no record carries a title or HLD text.
#[test]
fn the_operations_log_counts_and_no_hld_text() {
    static LOG: LogBuffer = LogBuffer::new();
    let h = Harness::with_buffer(&LOG);
    h.write("docs/HLD.md", &hld_text());
    flow_source(&h);
    load_index_impl(&h.handle(), &LOG).unwrap();
    load_trace_impl(&h.handle(), &LOG, &PlanFacts, "A-1").unwrap();
    load_gaps_impl(&h.handle(), &LOG, &PlanFacts).unwrap();
    let page = LOG
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 1000)
        .unwrap();
    let text = serde_json::to_string(&page.records).unwrap();
    assert!(!text.contains(TITLE) && !text.contains("Hidden HLD text"), "{text}");
    let loaded = page.records.iter().find(|r| r.message == "hld index loaded").unwrap();
    assert_eq!(loaded.fields.get("parts").map(|v| v.to_string()).as_deref(), Some("2"));
    for message in ["hld trace loaded", "hld gaps loaded"] {
        assert!(page.records.iter().any(|r| r.message == message), "{message}");
    }
}

/// HLI-FR-LDDU: a change of an HLD file of the settings, or of the settings
/// file, touches the index; another file does not. With the setting unset,
/// the default file counts also when it does not exist.
#[test]
fn a_change_of_an_hld_file_touches_the_index() {
    let h = Harness::new();
    let root = h.root();
    let paths = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(touches_index(&root, &paths(&["docs/HLD.md"])), "a created default file");
    assert!(!touches_index(&root, &paths(&["src/main.rs"])));
    assert!(!touches_index(&root, &[]));
    assert!(touches_index(&root, &paths(&[".synthesis/project.toml"])));
    set_paths(&h, Some(vec!["app/HLD.md"]));
    assert!(touches_index(&root, &paths(&["src/x.rs", "app/HLD.md"])));
    assert!(!touches_index(&root, &paths(&["docs/HLD.md"])), "no longer an HLD file");
}

/// HLI-FR-LDDU: a change of the HLD files of the settings emits
/// `"hld index changed"`; a save that keeps them emits nothing.
#[test]
fn a_change_of_the_hld_files_emits_the_event() {
    let h = Harness::new();
    let seen = listen(&h.handle(), HLD_INDEX_CHANGED);
    set_paths(&h, Some(vec!["docs/HLD.md"]));
    assert_eq!(seen.lock().unwrap().len(), 1);
    set_paths(&h, Some(vec!["docs/HLD.md"]));
    assert_eq!(seen.lock().unwrap().len(), 1, "the same files emit nothing");
    set_paths(&h, None);
    assert_eq!(seen.lock().unwrap().len(), 2);

    // A watcher batch with an HLD file emits too.
    let app = h.handle();
    super::watch::note_changed_paths(&app, &h.root(), &["docs/HLD.md".to_string()], false);
    assert_eq!(seen.lock().unwrap().len(), 3);
    super::watch::note_changed_paths(&app, &h.root(), &["README.md".to_string()], false);
    assert_eq!(seen.lock().unwrap().len(), 3);
    super::watch::note_changed_paths(&app, &h.root(), &[], true);
    assert_eq!(seen.lock().unwrap().len(), 4, "the types of the files changed");
}

/// HLI-FR-LWSD, HLI-FR-PFNE, HLI-FR-AOLT, HLI-FR-UNKB: the decisions, the
/// check, and the baselines stand in the store of the storage root, and each
/// write of it emits the event.
#[test]
fn the_store_keeps_decisions_checks_and_baselines() {
    let h = Harness::new();
    let app = h.handle();
    h.write("docs/HLD.md", &hld_text());
    flow_source(&h);
    let seen = listen(&app, HLD_INDEX_CHANGED);
    let held = || store::load(&h.root().synthesis_root()).unwrap();

    decide_part_impl(&app, &BUFFER, "a-2", Some(PartDecision::NoTicket)).unwrap();
    assert_eq!(held().decision("A-2"), Some(PartDecision::NoTicket));
    let refused = decide_part_impl(&app, &BUFFER, "Z-9", Some(PartDecision::Gap)).unwrap_err();
    assert_eq!(refused.code, crate::factory::error::ERR_UNKNOWN_FEATURE);
    let gaps = load_gaps_impl(&app, &BUFFER, &PlanFacts).unwrap();
    assert!(gaps.unplanned.is_empty());
    assert!(held().links.contains_key("f1|A-1"), "the first sight records the baseline");
    decide_part_impl(&app, &BUFFER, "A-2", None).unwrap();
    assert!(held().decisions.is_empty());

    assert_eq!(report_check_impl(&app, &BUFFER, None, Vec::new()).unwrap(), 0);
    assert!(held().check.unwrap().whole);

    // A changed text shows, and a confirmed link takes the text of now.
    h.write("docs/HLD.md", &hld_text().replace("shall stay", "shall go"));
    let changed = |app| load_gaps_impl(app, &BUFFER, &PlanFacts).unwrap().changed_since_planned;
    assert_eq!(changed(&app)[0].feature_id, "A-1");
    confirm_links(&app, &BUFFER, "f1", &["A-1".to_string()]);
    confirm_links(&app, &BUFFER, "t1", &["A-1".to_string()]);
    assert!(changed(&app).is_empty());
    assert!(seen.lock().unwrap().len() >= 4);
}

/// HLI-FR-LWSD: a decision made while two parts had one title holds the name
/// with the section. A removal takes it away also when the title is unique.
#[test]
fn a_decision_under_an_earlier_name_of_a_part_is_removed_with_it() {
    let h = Harness::new();
    let app = h.handle();
    let files = "## Files\n\n- **Export.** Two.\n";
    h.write("docs/HLD.md", &format!("## Views\n\n- **Export.** One.\n\n{files}"));
    let held = || store::load(&h.root().synthesis_root()).unwrap();
    decide_part_impl(&app, &BUFFER, "Files > Export", Some(PartDecision::NoTicket)).unwrap();
    assert_eq!(held().decision("Files > Export"), Some(PartDecision::NoTicket));

    h.write("docs/HLD.md", files);
    decide_part_impl(&app, &BUFFER, "Files > Export", None).unwrap();
    assert!(held().decisions.is_empty());
}

/// HLI-FR-CEQV: a new requirement ID is higher than each one that the store
/// gave and that a file or a link holds.
#[test]
fn a_new_requirement_id_is_never_used_again() {
    let h = Harness::new();
    let app = h.handle();
    h.write("docs/HLD.md", "- RQ-3 It shall.\n");
    h.write("specifications/core/ABC-x.md", "# X\n\nStates RQ-9.\n");
    assert_eq!(next_requirement_ids(&app, &BUFFER, 2).unwrap(), ["RQ-10", "RQ-11"]);
    h.write("specifications/core/ABC-x.md", "# X\n");
    assert_eq!(next_requirement_ids(&app, &BUFFER, 1).unwrap(), ["RQ-12"]);
}

/// HLI-FR-CEQV: an ID that stands in the text of a ticket or of a task alone is
/// not given again.
#[test]
fn a_requirement_id_of_a_ticket_or_a_task_text_is_taken() {
    let h = Harness::new();
    let app = h.handle();
    let body = json!({ "version": 3, "name": "Plan", "items": [{ "id": "f1", "kind": "feature",
        "name": "F1", "description": "## Requirements\n\n- RQ-9 It shall.\n" }] });
    h.write(".synthesis/plan.flow", &body.to_string());
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
    assert_eq!(next_requirement_ids(&app, &BUFFER, 1).unwrap(), ["RQ-10"]);
    h.write(".synthesis/drafts/18f0a1b2c3d-0001-00c0ffee/files/t.md", "States RQ-20.\n");
    h.write(
        ".synthesis/drafts/18f0a1b2c3d-0001-00c0ffee/draft.toml",
        "id = \"18f0a1b2c3d-0001-00c0ffee\"\nname = \"t\"\n",
    );
    assert_eq!(next_requirement_ids(&app, &BUFFER, 1).unwrap(), ["RQ-21"]);
}
