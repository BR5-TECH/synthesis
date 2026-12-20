//! What the proof step writes to the application log, and where a publish can
//! start (`POD-proof-of-delivery.md` POD-FR-JFLC, POD-FR-FQXQ, POD-FR-LWJV).

use super::super::merge_handoff::{conflicted_stream, handed_off};
use super::*;
use crate::streams::StreamMergePublication;

/// A text that only the page of the test holds.
const PAGE_MARK: &str = "jflc-page-text-7c1e";
/// A path that only the work turn of the test changes.
const WORK_PATH: &str = "src/jflc-work-path-5d2a.ts";
/// A path that only the proof turn of the test changes, and that is discarded.
const STRAY_PATH: &str = "src/jflc-stray-path-9b4f.ts";

/// Every record of the diagnostic buffer. nextest runs each test in a process
/// of its own, so the buffer holds the records of this test alone.
fn all_records() -> Vec<crate::logging::LogRecord> {
    let filter: crate::logging::LogFilter = serde_json::from_value(serde_json::json!({})).unwrap();
    crate::logging::BUFFER.query(&filter, None, 100_000).expect("a page").records
}

/// The records of the proof step of `run_id`.
fn step_records(run_id: &str) -> Vec<crate::logging::LogRecord> {
    all_records()
        .into_iter()
        .filter(|r| r.fields.get("run_id").and_then(|v| v.as_str()) == Some(run_id))
        .filter(|r| r.message.starts_with("proof of delivery"))
        .collect()
}

fn text_of(record: &crate::logging::LogRecord) -> String {
    serde_json::to_string(record).unwrap()
}

/// A stream run of `fx` driven with a work turn at `WORK_PATH`, a `ready`
/// review, and `proof`.
fn driven_with(fx: &Fixture, proof: impl FnOnce(&str) -> Turn) -> GraduationRun {
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing(WORK_PATH, "1\n"),
        Turn::ready(),
        proof(&run.id),
    ]);
    fx.drive(&run, dispatch)
}

// POD-FR-JFLC, POD-FR-JZRN: the step logs its start, the count of the
// discarded paths, and the size of a saved page. No record holds the text of
// the page or a path of the change set.
#[test]
fn the_log_of_a_saved_page_holds_no_page_text_and_no_path() {
    let fx = fixture_with_proof(Some(true));
    let page = format!("<!DOCTYPE html>\n<html><body><p>{PAGE_MARK}</p></body></html>\n");
    let page_for_turn = page.clone();
    let done = driven_with(&fx, move |id| {
        proof_writing(id, &page_for_turn).writing(STRAY_PATH, "stray\n")
    });
    assert_eq!(done.proof.state, ProofState::Saved);

    let records = step_records(&done.id);
    let messages: Vec<&str> = records.iter().map(|r| r.message.as_str()).collect();
    assert!(messages.contains(&"proof of delivery step started"), "{messages:?}");
    let discarded = records
        .iter()
        .find(|r| r.message == "proof of delivery discarded changes beside the page")
        .expect("the discard record");
    assert_eq!(discarded.fields.get("paths"), Some(&serde_json::json!(1)));
    let saved = records
        .iter()
        .find(|r| r.message == "proof of delivery page saved")
        .expect("the saved record");
    assert_eq!(saved.fields.get("size"), Some(&serde_json::json!(page.len())));
    for record in &records {
        let text = text_of(record);
        assert!(!text.contains(WORK_PATH), "a change set path: {text}");
        assert!(!text.contains(STRAY_PATH), "a discarded path: {text}");
        assert!(!text.contains(".synthesis/proofs"), "the page path: {text}");
    }
    // No record of any module holds the text of the page or the discarded path.
    for record in all_records() {
        let text = text_of(&record);
        assert!(!text.contains(PAGE_MARK), "the page text: {text}");
        assert!(!text.contains(STRAY_PATH), "a discarded path: {text}");
    }
}

// POD-FR-JFLC, POD-FR-VSOX: a missing page is logged with its error code. No
// record holds the text that the turn wrote or a path of the change set.
#[test]
fn the_log_of_a_missing_page_holds_the_code_and_no_page_text() {
    let fx = fixture_with_proof(Some(true));
    let done = driven_with(&fx, |id| {
        proof_writing(id, &format!("Not a page: {PAGE_MARK}")).writing(STRAY_PATH, "stray\n")
    });
    assert_eq!(done.proof.state, ProofState::Missing);

    let records = step_records(&done.id);
    let missing = records
        .iter()
        .find(|r| r.message == "proof of delivery page missing")
        .expect("the missing record");
    assert_eq!(missing.fields.get("code"), Some(&serde_json::json!("not_html")));
    for record in &records {
        let text = text_of(record);
        assert!(!text.contains(WORK_PATH), "a change set path: {text}");
        assert!(!text.contains(STRAY_PATH), "a discarded path: {text}");
    }
    for record in all_records() {
        let text = text_of(&record);
        assert!(!text.contains(PAGE_MARK), "the text of the turn: {text}");
    }
}

/// Whether the log holds a publish record of `run_id`.
fn published(run_id: &str) -> bool {
    step_records(run_id).iter().any(|r| r.message.starts_with("proof of delivery publish"))
}

// POD-FR-FQXQ: a run that completes with a saved page publishes nothing.
#[test]
fn a_completed_run_publishes_nothing() {
    let fx = fixture_with_proof(Some(true));
    let done = driven_with(&fx, |id| proof_writing(id, PAGE));
    assert_eq!(done.state, GraduationRunState::Completed);
    assert_eq!(done.proof.state, ProofState::Saved);
    assert!(!published(&done.id));
}

// POD-FR-LWJV, POD-FR-FQXQ: a merge run that completes makes no proof step,
// with the step on, and publishes nothing.
#[test]
fn a_merge_run_makes_no_proof_step_and_publishes_nothing() {
    let fx = fixture_with_proof(Some(true));
    fx.allow_execution();
    let stream = conflicted_stream(&fx);
    let (run_id, _) = handed_off(&fx, &stream, StreamMergePublication::Uncommitted);
    let run = fx.reload(&run_id);
    let settling = Turn::work()
        .writing("README.md", "settled readme\n")
        .writing("both-new.txt", "settled new\n")
        .writing("gone.txt", "kept\n");
    let dispatch = ScriptedDispatch::new(vec![settling, Turn::ready()]);

    let done = fx.drive(&run, dispatch.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    assert_eq!(done.proof.state, ProofState::Off);
    assert!(dispatch.of_part("proof").is_empty());
    assert!(step_records(&done.id).is_empty());
}

/// The Rust source files under `src/`, with the test files left out.
fn production_sources() -> Vec<(String, String)> {
    fn is_test(relative: &str) -> bool {
        let name = relative.rsplit('/').next().unwrap_or(relative);
        relative.contains("/tests/")
            || name == "tests.rs"
            || name.starts_with("tests_")
            || name.ends_with("_tests.rs")
            || name.ends_with("_test.rs")
    }
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let relative =
                    path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                if !is_test(&relative) {
                    out.push((relative, std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    out
}

/// The production files that hold `needle`.
fn files_with(sources: &[(String, String)], needle: &str) -> Vec<String> {
    let mut files: Vec<String> = sources
        .iter()
        .filter(|(_, text)| text.contains(needle))
        .map(|(path, _)| path.clone())
        .collect();
    files.sort();
    files
}

// POD-FR-FQXQ: only the author's `publish_proof` command reaches the publish.
// No run, no merge, and no agent tool calls it. A completion or a merge
// cannot reach a GitHub Pages write without the publish entry point, so the
// callers of that entry point are the proof.
#[test]
fn only_the_publish_command_reaches_the_pages_write() {
    let sources = production_sources();
    assert!(sources.len() > 100, "the walk found the sources");
    assert_eq!(
        files_with(&sources, "publish::publish("),
        vec!["graduation/proof/commands.rs".to_string()],
        "the publish of the page is called from the command alone"
    );
    assert_eq!(
        files_with(&sources, "publish_proof_impl("),
        vec!["graduation/proof/commands.rs".to_string()],
    );
    assert_eq!(
        files_with(&sources, ".put_file("),
        vec!["graduation/proof/publish.rs".to_string()],
        "the Pages write is made by the publish alone"
    );
    assert_eq!(files_with(&sources, "HttpPages"), vec!["graduation/proof/publish.rs".to_string()],);
    // The command is registered for the frontend, and no agent tool names it.
    assert_eq!(
        files_with(&sources, "\"publish_proof\""),
        vec!["command_names.rs".to_string(), "graduation/proof/publish.rs".to_string()],
    );
    assert_eq!(files_with(&sources, "proof::publish_proof"), vec!["lib.rs".to_string()],);
}
