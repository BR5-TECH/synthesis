//! EAC-FR-43, EAC-FR-FVMZ, EAC-FR-TOMQ: the two result documents of a drift
//! run.

use serde_json::{json, Value};

use super::*;

/// `value` with the field at the JSON pointer `at` replaced.
fn with(value: &Value, at: &str, field: Value) -> Value {
    let mut out = value.clone();
    *out.pointer_mut(at).unwrap_or_else(|| panic!("no field at {at}")) = field;
    out
}

/// `value` with one more field in the object at `at`.
fn plus(value: &Value, at: &str, key: &str) -> Value {
    let mut out = value.clone();
    out.pointer_mut(at).and_then(Value::as_object_mut).unwrap().insert(key.into(), json!("x"));
    out
}

fn without(value: &Value, at: &str, key: &str) -> Value {
    let mut out = value.clone();
    out.pointer_mut(at).and_then(Value::as_object_mut).unwrap().remove(key);
    out
}

/// EAC-FR-FVMZ, EAC-FR-TOMQ: each document admits its answer with a closed
/// field set and the bounds of the specification, and refuses an escalation.
#[test]
fn the_drift_documents_admit_their_answers_alone() {
    let part = json!({"title": "Runs", "feature_ids": ["FA-6"],
        "specifications": ["specifications/a.md"], "code_paths": ["src"]});
    let scope = json!({ "parts": [part] });
    let answer = json!({"label": "Yes", "consequence": "It changes.", "work": "Build it.",
        "edits": [{"path": "docs/HLD.md", "old": "a", "new": "b"}]});
    let side = json!({"level": "code"});
    let difference = json!({"question": "Q?", "statement": "S.", "feature_ids": [],
        "kind": "old_text", "sides": [side, side],
        "answers": {"design": answer, "built": answer}});
    let missing_test = {
        let mut one = difference.clone();
        (one["kind"], one["sides"], one["minor"]) =
            (json!("missing_test"), json!([]), json!(false));
        one["behaviors"] =
            json!([{"text": "It waits.", "path": "docs/HLD.md", "quote": "It waits."}]);
        one
    };
    let findings = json!({ "differences": [difference], "read_paths": [], "more": false, "planned": 2,
        "not_checked": [{"what": "The cloud", "why": "No account"}] });
    let escalation = json!({"escalate_to_user": {"reason": "r", "questions": []}});
    let first = "/differences/0";

    let scopes = [
        ("one part", true, scope.clone()),
        ("200 parts", true, json!({ "parts": vec![part.clone(); 200] })),
        ("no part", false, json!({ "parts": [] })),
        ("201 parts", false, json!({ "parts": vec![part.clone(); 201] })),
        ("a blank title", false, with(&scope, "/parts/0/title", json!(" "))),
        (
            "9 specifications",
            false,
            with(&scope, "/parts/0/specifications", json!(vec!["a.md"; 9])),
        ),
        ("a part with one more field", false, plus(&scope, "/parts/0", "note")),
        ("an escalation", false, escalation.clone()),
    ];
    let answers = [
        ("one difference", true, findings.clone()),
        ("no difference", true, with(&findings, "/differences", json!([]))),
        (
            "101 differences",
            false,
            with(&findings, "/differences", json!(vec![difference.clone(); 101])),
        ),
        ("7 sides", false, with(&findings, "/differences/0/sides", json!(vec![side; 7]))),
        ("an unknown kind", false, with(&findings, "/differences/0/kind", json!("other"))),
        ("a blank question", false, with(&findings, "/differences/0/question", json!("\n"))),
        ("no statement", false, without(&findings, first, "statement")),
        ("one answer", false, without(&findings, "/differences/0/answers", "built")),
        ("one more field", false, plus(&findings, first, "severity")),
        ("a difference with same_as", true, plus(&findings, first, "same_as")),
        ("a tested difference", true, plus(&findings, first, "id")),
        ("a test with no side", true, with(&findings, first, missing_test.clone())),
        ("the application's kind", false, with(&findings, "/differences/0/kind", json!("small"))),
        (
            "a plan item as a side",
            false,
            with(&findings, "/differences/0/sides/0/level", json!("feature")),
        ),
        ("a behavior with no quote", false, {
            let one = with(&findings, first, missing_test);
            without(&one, "/differences/0/behaviors/0", "quote")
        }),
        ("a decision commit", true, plus(&findings, first, "decision_commit")),
        ("no more", false, without(&findings, "", "more")),
        ("an entry with no reason", false, without(&findings, "/not_checked/0", "why")),
        ("an escalation", false, escalation),
    ];
    for (name, contract, cases) in [
        ("drift_scope", ResultContract::DriftScope, scopes.to_vec()),
        ("drift_findings", ResultContract::DriftFindings, answers.to_vec()),
    ] {
        assert_eq!(contract.as_str(), name);
        assert_eq!(serde_json::from_value::<ResultContract>(json!(name)).ok(), Some(contract));
        let validator = jsonschema::options()
            .with_draft(jsonschema::Draft::Draft7)
            .build(contract.schema_value())
            .expect("the document compiles");
        for (case, admitted, value) in cases {
            assert_eq!(validator.is_valid(&value), admitted, "{name}: {case}");
        }
    }
}
