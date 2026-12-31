//! EAC-FR-37, EAC-FR-43, EAC-FR-44 — finding the runtime, and the named result contract.

use super::*;

// ---------------------------------------------------------------------------
// Finding the runtime when `PATH` does not hold it (EAC-FR-37)
// ---------------------------------------------------------------------------

/// A directory holding one program of `name` that starts and exits `0`.
fn program_that_starts(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, "#!/bin/sh\nexit 0\n").expect("the stand-in");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("executable");
    }
    path
}

/// EAC-FR-17 (EAC-FR-37): the seam looks past `PATH`, takes the first location
/// that starts, and resolves once.
#[tokio::test]
async fn eac_ts49_the_seam_finds_a_runtime_path_does_not_hold() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let found = program_that_starts(dir.path(), "docker");
    let absent = dir.path().join("nowhere/docker");

    // A program name no `PATH` holds, and a search list whose *second* entry is
    // the one that starts.
    let seam = HostDockerCli::with_program_searching(
        "synthesis-no-such-runtime-xyz",
        vec![absent.to_string_lossy().into_owned(), found.to_string_lossy().into_owned()],
    );
    assert_eq!(seam.resolved_program(), None, "nothing is resolved before an operation");

    // The stand-in exits `0` whatever it is asked, so the liveness query passes.
    seam.ensure_available().await.expect("the second entry answered");
    assert_eq!(
        seam.resolved_program().as_deref(),
        Some(found.to_string_lossy().as_ref()),
        "the first entry was tried and passed over",
    );

    // Resolved once: a later operation runs the same program rather than
    // searching again.
    seam.has_image("some/image:1").await.expect("the same program");
    assert_eq!(seam.resolved_program().as_deref(), Some(found.to_string_lossy().as_ref()),);
}

/// EAC-FR-37 (EAC-FR-37, EAC-FR-17): a machine with no runtime anywhere fails
/// exactly as it did before the search existed.
#[tokio::test]
async fn eac_ts49_a_search_that_finds_nothing_falls_back_to_the_plain_name() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let seam = HostDockerCli::with_program_searching(
        "synthesis-no-such-runtime-xyz",
        vec![
            dir.path().join("a/docker").to_string_lossy().into_owned(),
            dir.path().join("b/docker").to_string_lossy().into_owned(),
        ],
    );
    assert!(matches!(seam.ensure_available().await, Err(RuntimeError::Unavailable),));
    assert_eq!(
        seam.resolved_program().as_deref(),
        Some("synthesis-no-such-runtime-xyz"),
        "the plain name, so the failure is the one it always was",
    );
}

/// EAC-FR-17 (EAC-FR-37): a caller that names its own program searches nowhere.
///
/// The substitution the whole suite rests on: a stand-in that cannot be started
/// must fail as itself rather than quietly become whatever the machine has.
#[tokio::test]
async fn eac_ts49_a_named_program_is_never_traded_for_a_found_one() {
    let dir = tempfile::TempDir::new().expect("a directory");
    let real = program_that_starts(dir.path(), "docker");
    assert!(real.exists());

    let seam = HostDockerCli::with_program("synthesis-no-such-runtime-xyz");
    assert!(matches!(seam.ensure_available().await, Err(RuntimeError::Unavailable),));
    assert_eq!(seam.resolved_program().as_deref(), Some("synthesis-no-such-runtime-xyz"),);
}

/// EAC-FR-37: `$HOME` in a search entry is the home the process was given, and
/// an entry needing one is passed over where there is none.
#[test]
fn eac_ts49_the_search_locations_resolve_the_home_directory() {
    let resolved = descriptor::docker_search_paths();
    assert!(!resolved.is_empty(), "a machine with no HOME still has absolute locations to look in",);
    for path in &resolved {
        assert!(!path.contains("$HOME"), "an unresolved home reached the list: {path}");
        assert!(path.starts_with('/'), "a relative location: {path}");
        assert!(path.ends_with("/docker"), "a location naming no program: {path}");
    }
    // The plain `PATH` case comes first in the seam rather than in this list.
    assert!(!resolved.iter().any(|path| path == "docker"));
}

// ---------------------------------------------------------------------------
// The result contract (EAC-FR-43, EAC-FR-44, CCP-FR-28, CDX-FR-14)
// ---------------------------------------------------------------------------

/// The `--json-schema` argument of a generated vector.
fn schema_argument_of(argv: &[String]) -> String {
    let at = argv.iter().position(|a| a == "--json-schema").expect("--json-schema");
    argv[at + 1].clone()
}

/// EAC-FR-43, EAC-FR-07 / CDX-FR-14 — the named document reaches every vendor in the task
/// document, and only Claude Code's vector carries it; Codex's names its file.
#[test]
fn a_named_result_contract_reaches_every_vendors_task_document() {
    let mut schemas = Vec::new();
    let mut documents: Vec<Vec<u8>> = Vec::new();
    for vendor in ["claude_code", "codex"] {
        let harness = harness_for(vendor);
        let stdout = match vendor {
            "codex" => codex_stdout(&envelope_json("success")),
            _ => valid_claude_stdout(),
        };
        let runtime = RecordingRuntime::replying(&stdout);
        let mut reviewing = task("judge the work");
        reviewing.result_contract = Some(ResultContract::ReviewVerdict);
        run(&harness, runtime.clone(), reviewing).expect("runs");
        let recorded = runtime.only_run();
        let (sent, _, schema) = split_whole_task_document(&recorded.stdin);
        assert_eq!(
            sent.result_contract,
            Some(ResultContract::ReviewVerdict),
            "{vendor} was handed the caller's task unaltered",
        );
        let schema = schema.expect("every dispatched document carries the named schema");
        // CDX-FR-14: Codex's vector names the strict schema file and carries no
        // part of the document itself, which reaches the CLI in a launch file.
        if vendor == "codex" {
            for resume in [None, Some("thread")] {
                let plain = cli_agents::CODEX.vendor_args(
                    Some("gpt-6.1-sol"),
                    Some("low"),
                    "IGNORED",
                    resume,
                    None,
                );
                let named = cli_agents::CODEX.vendor_args(
                    Some("gpt-6.1-sol"),
                    Some("low"),
                    "IGNORED",
                    resume,
                    Some(ResultContract::ReviewVerdict),
                );
                let at = plain.iter().position(|a| a == "--skip-git-repo-check").unwrap() + 1;
                let mut expected = plain.clone();
                expected.splice(
                    at..at,
                    ["--output-schema", "/opt/synthesis/vendor/output-schema-review_verdict.json"]
                        .map(String::from),
                );
                assert_eq!(named, expected, "a named contract adds the schema file alone");
            }
            let at = recorded.argv.iter().position(|a| a == "--output-schema").expect("schema");
            assert_eq!(
                recorded.argv[at + 1],
                "/opt/synthesis/vendor/output-schema-review_verdict.json"
            );
            assert!(
                !recorded.argv.iter().any(|a| (a.contains("review_verdict")
                    && !a.starts_with("/opt/synthesis/vendor/"))
                    || a.contains("\"oneOf\"")
                    || a.contains("\"anyOf\"")),
                "no part of the document may reach Codex's vector",
            );
        }
        schemas.push(schema);
        documents.push(recorded.stdin.clone());
    }
    // The bytes rather than the parsed values: `serde_json` sorts a map's keys
    // on the way in, so two documents that differ in what they say could still
    // compare equal once parsed.
    assert_eq!(
        documents[0], documents[1],
        "both vendors are handed the same document, byte for byte",
    );
    assert_eq!(
        schemas[0],
        serde_json::from_str::<serde_json::Value>(protocol::REVIEW_VERDICT_SCHEMA).unwrap(),
    );
    // EAC-FR-43: the document is fixed text, so no part of the task is in it.
    let written = String::from_utf8(documents[0].clone()).expect("utf-8");
    let at = written.find("\"result_schema\"").expect("the schema is in the document");
    assert!(!written[at..].contains("judge the work"), "no part of the task may reach the schema",);

    // A task naming no contract states no shape for its answer, anywhere.
    let harness = harness_for("claude_code");
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    run(&harness, runtime.clone(), task("go")).expect("runs");
    let recorded = runtime.only_run();
    let (_, _, none) = split_whole_task_document(&recorded.stdin);
    assert!(none.is_none(), "no contract named, no schema supplied");
    assert!(
        !schema_argument_of(&recorded.argv).contains("\"oneOf\""),
        "the free-form result position stands where no contract was named",
    );

    // EAC-FR-07: the name is one of a closed set, and the document is the
    // executor's rather than anything a caller may write. Both refusals are at
    // the decode, which is what "before launch" rests on: a task reaches the
    // executor as a typed value, and neither an identifier outside the set nor
    // a caller-supplied document can be built as one at all.
    let unknown = r#"{"protocol_version":1,"instruction":"go","result_contract":"whatever",
            "execution":{"timeout_ms":1000,"cancellation":"caller_controlled"}}"#;
    let error = serde_json::from_str::<AgentTaskRequest>(unknown)
        .expect_err("an identifier outside the set does not decode");
    let refusal = error.to_string();
    assert!(
        refusal.contains("whatever") && refusal.contains("review_verdict"),
        "the refusal names what was asked for and what the set holds: {refusal}",
    );
    let supplied = r#"{"protocol_version":1,"instruction":"go","result_schema":{"type":"object"},
            "execution":{"timeout_ms":1000,"cancellation":"caller_controlled"}}"#;
    let error = serde_json::from_str::<AgentTaskRequest>(supplied)
        .expect_err("a caller-supplied schema is an undefined field");
    assert!(error.to_string().contains("result_schema"), "the refusal names the field: {error}",);
}

/// Every keyword [`schema_admits`] reads. `$schema` is an annotation rather than
/// an assertion, and is the one entry read by being ignored.
const KNOWN_KEYWORDS: &[&str] = &[
    "$schema",
    "oneOf",
    "type",
    "enum",
    "properties",
    "additionalProperties",
    "maxProperties",
    "required",
    "items",
    "minItems",
    "maxItems",
    "minLength",
    "maxLength",
    "pattern",
    "minimum",
];

/// Assert that a whole schema is written in keywords [`schema_admits`] reads,
/// walking it rather than following a value through it.
///
/// Walking is what makes the claim hold: an evaluator that checked only the
/// nodes a value reached would pass over a subtree no case happens to visit —
/// an `affected_files` nobody fills in, an `options` nobody offers — and a
/// keyword added there would silently stop being enforced.
fn assert_keywords_are_read(schema: &serde_json::Value) {
    let Some(object) = schema.as_object() else { return };
    for (keyword, sub) in object {
        assert!(
            KNOWN_KEYWORDS.contains(&keyword.as_str()),
            "this evaluator does not read the keyword `{keyword}`",
        );
        match keyword.as_str() {
            "oneOf" => sub
                .as_array()
                .expect("a list of branches")
                .iter()
                .for_each(assert_keywords_are_read),
            "properties" => sub
                .as_object()
                .expect("a map of fields")
                .values()
                .for_each(assert_keywords_are_read),
            "items" => assert_keywords_are_read(sub),
            // `additionalProperties` is a leaf here because it is `false`
            // wherever it appears. A schema placed under it would be walked by
            // neither this nor `schema_admits`.
            _ => {}
        }
    }
}

/// A draft-07 evaluator for exactly the keywords the result documents of
/// EAC-FR-44 use, and no others.
///
/// It exists so the check of a document is a check of **answers** rather than
/// of vocabulary: a test that merely asserted the schema mentions
/// `description` would pass over a document that required it in the wrong
/// branch. An unknown keyword is a failed assertion rather than a silent pass,
/// so a document that grows one cannot quietly stop being checked here.
fn schema_admits(schema: &serde_json::Value, value: &serde_json::Value) -> bool {
    assert_keywords_are_read(schema);
    // Draft-07 would AND a sibling keyword with the branch count. No node of
    // either schema carries one beside `oneOf`, and neither would this reading
    // nor `assert_keywords_are_read` catch it if one appeared — a limit worth
    // knowing before a document grows such a node.
    if let Some(branches) = schema.get("oneOf").and_then(|b| b.as_array()) {
        return branches.iter().filter(|b| schema_admits(b, value)).count() == 1;
    }
    if let Some(declared) = schema.get("type") {
        let names: Vec<&str> = match declared {
            serde_json::Value::String(one) => vec![one.as_str()],
            serde_json::Value::Array(many) => many.iter().filter_map(|v| v.as_str()).collect(),
            _ => panic!("a `type` this evaluator does not read"),
        };
        let actual = match value {
            serde_json::Value::Null => "null",
            serde_json::Value::Bool(_) => "boolean",
            // A whole number answers to both names, as draft-07 has it.
            serde_json::Value::Number(n) if n.is_f64() => "number",
            serde_json::Value::Number(_) => "integer",
            serde_json::Value::String(_) => "string",
            serde_json::Value::Array(_) => "array",
            serde_json::Value::Object(_) => "object",
        };
        let matched = names.contains(&actual) || (actual == "integer" && names.contains(&"number"));
        if !matched {
            return false;
        }
    }
    if let Some(allowed) = schema.get("enum").and_then(|e| e.as_array()) {
        if !allowed.contains(value) {
            return false;
        }
    }
    match value {
        serde_json::Value::Number(number) => {
            if let Some(min) = schema.get("minimum").and_then(|m| m.as_i64()) {
                if number.as_i64().is_none_or(|n| n < min) {
                    return false;
                }
            }
        }
        serde_json::Value::String(text) => {
            if let Some(min) = schema.get("minLength").and_then(|m| m.as_u64()) {
                if (text.chars().count() as u64) < min {
                    return false;
                }
            }
            if let Some(max) = schema.get("maxLength").and_then(|m| m.as_u64()) {
                if (text.chars().count() as u64) > max {
                    return false;
                }
            }
            if let Some(pattern) = schema.get("pattern").and_then(|p| p.as_str()) {
                assert_eq!(pattern, "\\S", "this evaluator reads one pattern");
                // Rust's own idea of whitespace rather than the regex engine's,
                // which is the application's idea too — both trim. The two
                // disagree on a few characters ECMA-262 counts and `char` does
                // not, so this comparison is between the document and the
                // application rather than between the document and the CLI.
                if !text.chars().any(|c| !c.is_whitespace()) {
                    return false;
                }
            }
        }
        serde_json::Value::Array(items) => {
            if let Some(min) = schema.get("minItems").and_then(|m| m.as_u64()) {
                if (items.len() as u64) < min {
                    return false;
                }
            }
            if let Some(max) = schema.get("maxItems").and_then(|m| m.as_u64()) {
                if (items.len() as u64) > max {
                    return false;
                }
            }
            if let Some(item) = schema.get("items") {
                if !items.iter().all(|entry| schema_admits(item, entry)) {
                    return false;
                }
            }
        }
        serde_json::Value::Object(map) => {
            if let Some(max) = schema.get("maxProperties").and_then(|m| m.as_u64()) {
                if (map.len() as u64) > max {
                    return false;
                }
            }
            let properties = schema.get("properties").and_then(|p| p.as_object());
            if schema.get("additionalProperties") == Some(&json!(false)) {
                let known = properties.map(|p| p.keys().collect::<Vec<_>>()).unwrap_or_default();
                if map.keys().any(|key| !known.contains(&key)) {
                    return false;
                }
            }
            if let Some(required) = schema.get("required").and_then(|r| r.as_array()) {
                if !required
                    .iter()
                    .filter_map(|name| name.as_str())
                    .all(|name| map.contains_key(name))
                {
                    return false;
                }
            }
            if let Some(properties) = properties {
                for (key, sub) in properties {
                    if let Some(held) = map.get(key) {
                        if !schema_admits(sub, held) {
                            return false;
                        }
                    }
                }
            }
        }
        _ => {}
    }
    true
}

/// EAC-FR-44: each result document admits exactly the answers its contract
/// names, and refuses each answer the contract does not name.
///
/// `review_verdict` admits a `ready` verdict with no finding, a `revise`
/// verdict with at least one, and an `escalate_to_user` request.
/// `graduation_verdict` admits the same two verdicts and no request.
#[test]
fn each_result_document_admits_exactly_the_answers_of_its_contract() {
    let review = ResultContract::ReviewVerdict.schema_value();
    let graduation = ResultContract::GraduationVerdict.schema_value();
    assert!(review.is_object() && graduation.is_object(), "both documents parse");

    // A finding with the fields of `extra` replaced. A null in `extra` removes
    // that field, so a null value is written out in full where a case needs it.
    let finding = |extra: serde_json::Value| {
        let mut finding = json!({
            "severity": "major",
            "description": "the change drops a test",
            "affected_files": ["src/a.rs"],
            "correction": "keep the test",
        });
        for (key, value) in extra.as_object().expect("an object") {
            if value.is_null() {
                finding.as_object_mut().unwrap().remove(key);
            } else {
                finding[key] = value.clone();
            }
        }
        finding
    };
    let verdict = |name: &str, rationale: &str, findings: Vec<serde_json::Value>| json!({ "verdict": name, "rationale": rationale, "findings": findings });

    let admitted = [
        ("a ready verdict with no finding", verdict("ready", "done", vec![])),
        (
            "a revise verdict with one finding",
            verdict("revise", "not yet", vec![finding(json!({}))]),
        ),
        (
            "a finding with a null list of affected files",
            json!({ "verdict": "revise", "rationale": "r", "findings": [
                { "severity": "minor", "description": "d", "affected_files": null, "correction": "c" }
            ]}),
        ),
        (
            "a finding with no list of affected files",
            verdict("revise", "r", vec![finding(json!({ "affected_files": null }))]),
        ),
    ];
    let refused = [
        ("a ready verdict with a finding", verdict("ready", "r", vec![finding(json!({}))])),
        ("a verdict outside the set", verdict("maybe", "r", vec![])),
        ("an empty rationale", verdict("ready", "", vec![])),
        ("a blank rationale", verdict("ready", " \n\t", vec![])),
        ("no list of findings", json!({ "verdict": "ready", "rationale": "r" })),
        (
            "a key the verdict does not define",
            json!({ "verdict": "ready", "rationale": "r", "findings": [], "summary": "s" }),
        ),
        (
            "a key the finding does not define",
            verdict("revise", "r", vec![finding(json!({ "summary": "s" }))]),
        ),
        (
            "a severity outside the set",
            verdict("revise", "r", vec![finding(json!({ "severity": "blocker" }))]),
        ),
        (
            "a blank description",
            verdict("revise", "r", vec![finding(json!({ "description": "  " }))]),
        ),
        (
            "a finding with no correction",
            verdict("revise", "r", vec![finding(json!({ "correction": null }))]),
        ),
        (
            "an affected file that is not a string",
            verdict("revise", "r", vec![finding(json!({ "affected_files": ["src/a.rs", 1] }))]),
        ),
        (
            "affected files that are not a list",
            verdict("revise", "r", vec![finding(json!({ "affected_files": "src/a.rs" }))]),
        ),
    ];
    for (name, schema) in [("review_verdict", review), ("graduation_verdict", graduation)] {
        for (case, answer) in &admitted {
            assert!(schema_admits(schema, answer), "{name} admits {case}: {answer}");
        }
        for (case, answer) in &refused {
            assert!(!schema_admits(schema, answer), "{name} refuses {case}: {answer}");
        }
    }

    // EAC-FR-ZVUW: the review document admits a re-check on both verdicts, and
    // leaves what it must cover, and what may stand beside it, to the caller.
    let prior = |name: &str, checks: serde_json::Value| json!({ "verdict": name, "rationale": "r", "findings": [], "prior_findings": checks });
    let resolved = json!({ "id": "R1.1", "status": "resolved" });
    let unresolved = json!({ "id": "R1.2", "status": "unresolved", "note": "n" });
    for name in ["ready", "revise"] {
        for checks in [json!(null), json!([]), json!([resolved, unresolved])] {
            assert!(schema_admits(review, &prior(name, checks.clone())), "{name}: {checks}");
        }
        for entry in [
            json!({ "id": "R1.1" }),
            json!({ "status": "resolved" }),
            json!({ "id": "R1.1", "status": "fixed" }),
            json!({ "id": "R1.1", "status": "resolved", "comment": "x" }),
        ] {
            assert!(!schema_admits(review, &prior(name, json!([entry]))), "{name}: {entry}");
        }
    }
    let nothing = verdict("revise", "r", vec![]);
    assert!(schema_admits(review, &nothing), "an unresolved finding can be enough");
    assert!(!schema_admits(graduation, &nothing), "graduation_verdict has no re-check");

    // ESU-FR-19 (GRL-FR-VBCL): only the review document admits a request in
    // place of a verdict.
    let question = |options: usize| {
        let option = json!({ "answer": "a", "summary": "s", "description": "d" });
        json!({ "question": "which one?", "options": vec![option; options] })
    };
    let request = |reason: &str, questions: Vec<serde_json::Value>| json!({ "escalate_to_user": { "reason": reason, "questions": questions } });
    let asked = request("the spec is silent", vec![question(3)]);
    assert!(schema_admits(review, &asked), "review_verdict admits a request");
    assert!(!schema_admits(graduation, &asked), "graduation_verdict refuses a request");
    assert!(schema_admits(review, &request("r", vec![question(0); 8])), "eight questions");
    let no_options = json!({ "question": "which one?", "options": null });
    assert!(schema_admits(review, &request("r", vec![no_options])), "a null list of options");

    // GRL-FR-VBCL: the application reads a request from a result whatever else
    // the result carries, so the request branch stays open. A verdict that
    // carries a request, and a request with keys of its own, are admitted.
    let mut both = verdict("ready", "r", vec![]);
    both["escalate_to_user"] = asked["escalate_to_user"].clone();
    assert!(schema_admits(review, &both), "review_verdict admits a verdict with a request");
    assert!(!schema_admits(graduation, &both), "graduation_verdict refuses it");
    let mut open = request("r", vec![question(1)]);
    open["escalate_to_user"]["urgency"] = json!("high");
    open["escalate_to_user"]["questions"][0]["context"] = json!("c");
    assert!(schema_admits(review, &open), "the request and its questions stay open");

    let mut no_description = request("r", vec![question(1)]);
    no_description["escalate_to_user"]["questions"][0]["options"][0]
        .as_object_mut()
        .unwrap()
        .remove("description");
    for (case, answer) in [
        ("a blank reason", request(" ", vec![question(1)])),
        ("no question", request("r", vec![])),
        ("nine questions", request("r", vec![question(0); 9])),
        ("four proposed responses", request("r", vec![question(4)])),
        ("a proposed response with no description", no_description),
    ] {
        assert!(!schema_admits(review, &answer), "review_verdict refuses {case}: {answer}");
    }
}

/// EAC-FR-FNFV, EAC-FR-40 (EAC-FR-41): a masking that **cannot be established** refuses the
/// launch rather than establishing part of it.
///
/// The walk that finds every repository-metadata path inside the execution
/// directory is bounded, so a pathological tree cannot hold a launch open. What
/// it must not do at that bound is stop walking and let the container start:
/// a tree walked halfway is a tree whose deeper `.git` entries are unmasked,
/// and EAC-FR-41 has no launch-anyway path. The bound is named here rather than
/// fixed so the refusal is reachable without two hundred thousand directories.
#[test]
fn eac_ts55_a_masking_walk_that_cannot_finish_refuses_the_launch() {
    let workspace = tempfile::tempdir().expect("workspace");
    let root = workspace.path();
    // Three nested directories, the deepest holding the repository metadata a
    // truncated walk would never reach.
    let deep = root.join("one").join("two").join("three");
    std::fs::create_dir_all(deep.join(".git")).expect("a nested checkout");
    let fs = FsAccess::builder().allow_root(root).build().expect("fs");

    // Walked whole, the nested `.git` is found and can be masked.
    let found = super::super::repository_metadata_paths_within(&fs, root, 1_000)
        .expect("a walk that finishes");
    assert!(
        found.iter().any(|(rel, _)| rel.ends_with(".git")),
        "the nested repository is what the mask exists for: {found:?}",
    );

    // Bounded below what the tree needs, it **refuses** rather than returning
    // the part it managed to see.
    let refused = super::super::repository_metadata_paths_within(&fs, root, 1);
    assert!(
        matches!(refused, Err(AgentExecutionError::RepositoryMaskingUnavailable(_))),
        "a walk that could not finish established no masking: {refused:?}",
    );
    assert_eq!(refused.unwrap_err().kind(), "repository_masking_unavailable",);
}

/// FSA-FR-KVWD, GSU-FR-RJRF, EAC-FR-08 (EAC-FR-40): the containment check is against **every** user-scoped
/// root the application owns, read the way a launch reads them rather than the
/// way a harness overrides them.
///
/// The bundle a graduation run supplies stands under the **short** root, which
/// is where `FSA-filesystem-access.md` FSA-FR-KVWD puts it and where
/// `GSU-graduation-start.md` GSU-FR-RJRF puts the run store that holds it. A
/// check that knew only `app_data_dir()` refused every semantic-rebase turn
/// before its container was created, and every test of it passed because every
/// test supplied a root of its own.
#[test]
fn eac_ts53_the_containment_check_knows_every_application_root() {
    let executor = AgentCliExecutor::new(RecordingRuntime::replying(""));
    let roots = executor.data_roots().expect("the application resolves its own roots");

    let short = crate::fs::short_data_dir().expect("the short root");
    let app = crate::fs::app_data_dir().expect("the application data root");
    assert!(roots.contains(&short), "the short root is one the bundle may stand under: {roots:?}",);
    assert!(
        roots.contains(&app),
        "the application data root is one the bundle may stand under: {roots:?}",
    );

    // A harness root replaces both, so what a test exercises is the root it
    // named rather than the machine's.
    let harness = tempfile::tempdir().expect("harness");
    let overridden = AgentCliExecutor::new(RecordingRuntime::replying(""))
        .with_session_state_root(harness.path());
    assert_eq!(overridden.data_roots().expect("roots"), vec![harness.path().to_path_buf()],);
}

/// FSA-FR-KVWD, GSU-FR-RJRF, EAC-FR-08 (EAC-FR-40): a bundle inside **either** root is accepted, one
/// outside both is refused, and a link that leaves one root without entering the
/// other is refused with it.
#[test]
fn eac_ts53_a_bundle_under_either_root_is_accepted_and_one_outside_both_is_not() {
    let outside = tempfile::tempdir().expect("outside");
    // The roots the **application** resolves, never a set this test built. A
    // check bound to a harness-supplied root is what hid the defect this
    // scenario exists for, and building one here would hide it again.
    let executor = AgentCliExecutor::new(RecordingRuntime::replying(""));
    let roots = executor.data_roots().expect("the application's own roots");
    let mut builder = crate::fs::FsAccess::builder().allow_root(outside.path());
    for root in &roots {
        builder = builder.allow_root(root.clone());
    }
    let fs = builder.build().expect("an accessor over every root under test");

    let check = |host: &std::path::Path| {
        validate_supplementary_mount(
            &fs,
            &roots,
            host,
            &outside.path().join("execution").to_string_lossy(),
            None,
            None,
            &[],
        )
    };

    // One bundle under each real root, the graduation one in the layout
    // `GSU-graduation-start.md` GSU-FR-RJRF actually gives a run's store.
    let short = crate::fs::short_data_dir().expect("the short root");
    let under_short = short.join("g").join("g-eac-ts53").join("r");
    std::fs::create_dir_all(&under_short).expect("the run store");
    let app_root = crate::fs::app_data_dir().expect("the application data root");
    let under_app = app_root.join("eac-ts53");
    std::fs::create_dir_all(&under_app).expect("the application store");
    for (root, which) in
        [(under_short.clone(), "the short root"), (under_app.clone(), "the application data root")]
    {
        let bundle = rebase_bundle(&root, "report");
        assert!(check(&bundle).is_ok(), "a bundle under {which} is mounted: {:?}", check(&bundle),);
        std::fs::remove_dir_all(&bundle).ok();
    }
    std::fs::remove_dir_all(&under_short).ok();
    std::fs::remove_dir_all(&under_app).ok();

    let elsewhere = rebase_bundle(outside.path(), "elsewhere");
    assert!(
        matches!(check(&elsewhere), Err(AgentExecutionError::SupplementaryMountInvalid(_)),),
        "a bundle outside every root is refused",
    );

    // A link inside one root that resolves out of both is refused on the
    // canonical form, which is what closes the escape.
    #[cfg(unix)]
    {
        let inside = roots.first().expect("a root").join("eac-ts53-link");
        std::fs::create_dir_all(&inside).expect("a directory inside a root");
        let linked = inside.join("linked-out");
        std::os::unix::fs::symlink(&elsewhere, &linked).expect("link");
        assert!(
            matches!(check(&linked), Err(AgentExecutionError::SupplementaryMountInvalid(_)),),
            "a link out of every root is refused",
        );
        std::fs::remove_dir_all(&inside).ok();
    }
}

/// EAC-FR-ZWYE: the `review_verdict` document admits the optional run summary
/// on both verdicts, with a closed field set of a non-blank title and a
/// non-blank description.
#[test]
fn the_review_document_admits_a_run_summary_on_both_verdicts() {
    let review = ResultContract::ReviewVerdict.schema_value();
    let ready = |summary: serde_json::Value| json!({ "verdict": "ready", "rationale": "done", "findings": [], "summary": summary });
    let summary = json!({ "title": "Add the panel", "description": "## What\n\nThe panel." });
    assert!(schema_admits(review, &ready(summary.clone())), "a ready verdict with a summary");
    assert!(
        schema_admits(review, &json!({ "verdict": "ready", "rationale": "r", "findings": [] })),
        "the summary is optional",
    );
    let revise = |summary: serde_json::Value| {
        json!({ "verdict": "revise", "rationale": "r", "summary": summary,
        "findings": [{ "severity": "minor", "description": "d", "correction": "c" }] })
    };
    assert!(schema_admits(review, &revise(summary.clone())), "a revise verdict with a summary");
    for (case, value) in [
        ("a blank title", json!({ "title": " ", "description": "d" })),
        ("a blank description", json!({ "title": "t", "description": "\n" })),
        ("no title", json!({ "description": "d" })),
        ("no description", json!({ "title": "t" })),
        (
            "a key the summary does not define",
            json!({ "title": "t", "description": "d", "body": "b" }),
        ),
        ("a summary that is text", json!("t")),
    ] {
        for answer in [ready(value.clone()), revise(value)] {
            assert!(!schema_admits(review, &answer), "review_verdict refuses {case}: {answer}");
        }
    }
    // EAC-FR-ABIM: the optional behaviors, on both verdicts.
    let with = |verdict: &str, behaviors: serde_json::Value| {
        let findings = match verdict {
            "ready" => json!([]),
            _ => json!([{ "severity": "major", "description": "d", "correction": "c" }]),
        };
        json!({ "verdict": verdict, "rationale": "r", "findings": findings, "behaviors": behaviors })
    };
    let list = json!([{ "behavior": "It says so", "state": "not_clear", "note": null }]);
    for (admitted, verdict, behaviors) in [
        (true, "ready", list.clone()),
        (true, "ready", json!(null)),
        (true, "revise", list),
        (false, "revise", json!([{ "behavior": " ", "state": "confirmed" }])),
        (false, "ready", json!([{ "behavior": "b", "state": "missing" }])),
        (false, "ready", json!([{ "behavior": "b", "state": "confirmed", "id": "S1" }])),
    ] {
        let answer = with(verdict, behaviors);
        assert_eq!(schema_admits(review, &answer), admitted, "{answer}");
    }
    // The validation turn's document is unchanged: it defines no summary.
    let graduation = ResultContract::GraduationVerdict.schema_value();
    assert!(!schema_admits(graduation, &ready(summary)), "graduation_verdict defines no summary");
}

/// EAC-FR-43, EAC-FR-ESXZ: `pull_request_summary` is a member of the closed
/// set, and its document admits exactly one object of a non-blank title and a
/// non-blank description, with a closed field set and no escalation.
#[test]
fn the_pull_request_summary_document_admits_one_title_and_one_description() {
    let named: ResultContract = serde_json::from_str("\"pull_request_summary\"").expect("decodes");
    assert_eq!(named, ResultContract::PullRequestSummary);
    assert_eq!(named.as_str(), "pull_request_summary");
    let schema = named.schema_value();
    assert!(schema.is_object(), "the document parses");
    assert_eq!(
        schema,
        &serde_json::from_str::<serde_json::Value>(protocol::PULL_REQUEST_SUMMARY_SCHEMA).unwrap(),
    );
    assert!(schema_admits(schema, &json!({ "title": "Add the panel", "description": "Adds it." })));
    let request =
        json!({ "escalate_to_user": { "reason": "r", "questions": [{ "question": "q" }] } });
    for (case, value) in [
        ("a blank title", json!({ "title": "", "description": "d" })),
        ("a blank description", json!({ "title": "t", "description": "  " })),
        ("no description", json!({ "title": "t" })),
        ("a key it does not define", json!({ "title": "t", "description": "d", "summary": "s" })),
        ("an escalation", request),
        ("a list", json!([{ "title": "t", "description": "d" }])),
    ] {
        assert!(!schema_admits(schema, &value), "pull_request_summary refuses {case}: {value}");
    }
}

/// EAC-FR-43, EAC-FR-OFIV, EAC-FR-UEFX: `work_result` is a member of the closed
/// set. Its document admits one `WorkResult` with closed field sets and the
/// bounds of GRL-FR-IJTT, and states the shape alone: every integer exit
/// status, an unfinished check and an empty record pass it, and no escalation
/// does.
#[test]
fn the_work_result_document_states_the_shape_alone() {
    let named: ResultContract = serde_json::from_str("\"work_result\"").expect("decodes");
    assert_eq!(named, ResultContract::WorkResult);
    assert_eq!(named.as_str(), "work_result");
    let schema = named.schema_value();
    assert_eq!(
        schema,
        &serde_json::from_str::<serde_json::Value>(protocol::WORK_RESULT_SCHEMA).unwrap(),
    );
    let check = |exit: serde_json::Value| json!({ "name": "tests", "command": "run the tests", "finished": true, "exit_status": exit });
    // EAC-FR-UEFX: the gate's rules are not the schema's.
    for (case, value) in [
        ("a green record", json!({ "checks": [check(json!(0))] })),
        ("a red exit status", json!({ "checks": [check(json!(101))] })),
        ("a negative exit status", json!({ "checks": [check(json!(-9))] })),
        (
            "an unfinished check",
            json!({ "checks": [{ "name": "t", "command": "c", "finished": false, "exit_status": null }] }),
        ),
        ("an empty record without a reason", json!({ "checks": [] })),
        ("an empty record with a reason", json!({ "checks": [], "no_checks_reason": "No code." })),
        (
            "a waiver",
            json!({ "checks": [{ "name": "t", "command": "c", "finished": true, "exit_status": 1, "waived_by": 1 }] }),
        ),
        (
            "a carried check",
            json!({ "checks": [{ "name": "t", "command": "c", "finished": true, "exit_status": 0, "carried": true }] }),
        ),
        (
            "a name at its limit",
            json!({ "checks": [{ "name": "n".repeat(128), "command": "c", "finished": true, "exit_status": 0 }] }),
        ),
        ("64 checks", json!({ "checks": vec![check(json!(0)); 64] })),
        (
            "a command at its limit",
            json!({ "checks": [{ "name": "t", "command": "c".repeat(1024), "finished": true, "exit_status": 0 }] }),
        ),
    ] {
        assert!(schema_admits(schema, &value), "work_result admits {case}: {value}");
    }
    let request =
        json!({ "escalate_to_user": { "reason": "r", "questions": [{ "question": "q" }] } });
    for (case, value) in [
        ("no checks", json!({ "no_checks_reason": "No code." })),
        ("a key it does not define", json!({ "checks": [], "changed_paths": [] })),
        (
            "a check key it does not define",
            json!({ "checks": [{ "name": "t", "command": "c", "finished": true, "exit_status": 0, "log": "l" }] }),
        ),
        (
            "no exit status",
            json!({ "checks": [{ "name": "t", "command": "c", "finished": true }] }),
        ),
        ("a fractional exit status", json!({ "checks": [check(json!(1.5))] })),
        ("a string exit status", json!({ "checks": [check(json!("0"))] })),
        (
            "a blank name",
            json!({ "checks": [{ "name": " ", "command": "c", "finished": true, "exit_status": 0 }] }),
        ),
        (
            "a name over its limit",
            json!({ "checks": [{ "name": "n".repeat(129), "command": "c", "finished": true, "exit_status": 0 }] }),
        ),
        (
            "a blank command",
            json!({ "checks": [{ "name": "t", "command": "  ", "finished": true, "exit_status": 0 }] }),
        ),
        (
            "a command over its limit",
            json!({ "checks": [{ "name": "t", "command": "c".repeat(1025), "finished": true, "exit_status": 0 }] }),
        ),
        ("65 checks", json!({ "checks": vec![check(json!(0)); 65] })),
        (
            "a waiver of zero",
            json!({ "checks": [{ "name": "t", "command": "c", "finished": true, "exit_status": 1, "waived_by": 0 }] }),
        ),
        (
            "a carried mark that is no boolean",
            json!({ "checks": [{ "name": "t", "command": "c", "finished": true, "exit_status": 0, "carried": "yes" }] }),
        ),
        ("a blank reason", json!({ "checks": [], "no_checks_reason": "  " })),
        ("a reason over its limit", json!({ "checks": [], "no_checks_reason": "r".repeat(1025) })),
        ("an escalation", request),
    ] {
        assert!(!schema_admits(schema, &value), "work_result refuses {case}: {value}");
    }
}

/// AIC-FR-09, CCP-FR-05, CDX-FR-SDOV — the efforts the catalog offers for a
/// vendor are the efforts that vendor's descriptor accepts, in the same order.
/// The catalog is a layer below the executor, so the two lists are kept
/// apart and held together here.
#[test]
fn the_catalog_efforts_are_the_efforts_each_descriptor_accepts() {
    for (vendor, accepted) in [
        ("claude_code", cli_agents::claude_code::EFFORT_LEVELS),
        ("codex", cli_agents::codex::EFFORT_LEVELS),
    ] {
        let offered: Vec<&str> = crate::agentic::vendor_descriptor(vendor)
            .expect("a catalog entry")
            .reasoning_efforts
            .iter()
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(offered, accepted, "{vendor}'s efforts differ between the two lists");
    }
}
