//! The tests of the HLD index operations on an open project
//! (`HLI-hld-index.md` HLI-FR-MNWL, HLI-FR-WQSZ, HLI-FR-YBBI, HLI-FR-KMWT,
//! HLI-FR-LDDU, HLI-FR-KCYB, HLI-FR-XVSQ), in a mock application.

use serde_json::json;

use super::assign::assign_impl;
use super::ops::{load_gaps_impl, load_index_impl, load_trace_impl};
use super::watch::touches_index;
use super::*;
use crate::delivery::github::tests::fake::{listen, Harness};
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::factory::error::ERR_NO_PROJECT_OPEN;
use crate::factory::settings::{set_settings_impl, FactorySettings};
use crate::logging::{LogBuffer, LogFilter, LogLevel, BUFFER};

const TITLE: &str = "Secret feature title";

fn hld_text() -> String {
    format!("### Capability\n\n- **A-1 {TITLE}.** Hidden HLD text.\n- **A-2 Other.** y\n")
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
    h.write("plans/delivery.flow", &body.to_string());
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::File { flow_id: "plans/delivery.flow".into() },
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
    assert_eq!(index.feature_count(), 2);

    h.write("core/HLD.md", "- **C-1 Core.** c\n- **A-2 Dup.** d\n");
    set_paths(&h, Some(vec!["core/HLD.md", "gone/HLD.md", "docs/HLD.md"]));
    let index = load_index_impl(&h.handle(), &BUFFER).unwrap();
    let files: Vec<(&str, bool, usize)> =
        index.files.iter().map(|f| (f.path.as_str(), f.missing, f.features.len())).collect();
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
    h.write("plans/delivery.flow", "{ \"version\": 2 }");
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
    h.write("plans/delivery.flow", "{ \"version\": 2 }");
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
/// features, and no record carries a feature title or HLD text.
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
    assert_eq!(loaded.fields.get("features").map(|v| v.to_string()).as_deref(), Some("2"));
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

/// HLI-FR-EFVS, HLI-FR-RIKY, HLI-FR-SHXJ: an assignment writes one marker and
/// no other byte, and takes a number after each one that the plan or a
/// specification cites. A second call returns the same ID and writes nothing,
/// and each refusal leaves the file as it is.
#[test]
fn an_assignment_writes_one_marker_and_reuses_no_id() {
    let h = Harness::new();
    let app = h.handle();
    let hld = "### Capability\r\n\r\n- **A-1 One.** x\r\n- **Fresh.** y\r\nPlain.\r\n";
    h.write("docs/HLD.md", hld);
    let read = || std::fs::read_to_string(h.root().join("docs/HLD.md")).unwrap();
    for (name, path, line, title, code) in [
        ("another file", "docs/other.md", 4, "Fresh", "unknown_hld_file"),
        ("plain text", "docs/HLD.md", 5, "Plain", "not_a_feature_line"),
        ("another title", "docs/HLD.md", 4, "Old", "hld_changed"),
        ("no such line", "docs/HLD.md", 99, "Fresh", "hld_changed"),
    ] {
        let err = assign_impl(&app, &BUFFER, path, line, title).unwrap_err();
        assert_eq!(err.code, code, "{name}");
        assert_eq!(read(), hld, "{name}: nothing is written");
    }

    let body = json!({ "version": 3, "name": "Plan", "items": [
        { "id": "f1", "kind": "feature", "name": "F1", "hld": ["A-6"] }
    ] });
    h.write("plans/delivery.flow", &body.to_string());
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::File { flow_id: "plans/delivery.flow".into() },
        ..DeliverySettings::default()
    });
    let id = assign_impl(&app, &BUFFER, "docs/HLD.md", 4, "Fresh").unwrap().id;
    assert_eq!(id, "A-7", "the plan cites A-6, which the HLD does not hold any more");
    let written = hld.replace("- **Fresh.** y", "- **Fresh.** <!-- id: A-7 --> y");
    assert_eq!(read(), written);
    assert_eq!(assign_impl(&app, &BUFFER, "docs/HLD.md", 4, "Fresh").unwrap().id, "A-7");
    assert_eq!(read(), written);
    assert_eq!(load_index_impl(&app, &BUFFER).unwrap().feature_count(), 2);
}
