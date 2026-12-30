//! EAC-FR-FVMZ, EAC-FR-TOMQ: the two result documents of a drift run
//! (`../../../../specifications/ai/GRL-graduation-loop.md` GRL-FR-ZWOV).
//!
//! Each document states the shape alone. The rules that need the files of the
//! checkout stay with the caller: a feature and a path that exist, a quote that
//! its file holds, and an edit that matches (`crate::factory::drift`). Neither
//! document admits an escalation, because a drift run has no answer to one.

use std::sync::LazyLock;

use serde_json::Value;

/// EAC-FR-FVMZ: the `drift_scope` document.
pub const DRIFT_SCOPE_SCHEMA: &str = concat!(
    r#"{"type":"object","additionalProperties":false,"properties":{"#,
    r#""parts":{"type":"array","minItems":1,"maxItems":200,"items":{"#,
    r#""type":"object","additionalProperties":false,"properties":{"#,
    r#""title":{"type":"string","minLength":1,"pattern":"\\S"},"#,
    r#""feature_ids":{"type":"array","items":{"type":"string"}},"#,
    r#""specifications":{"type":"array","maxItems":8,"items":{"type":"string"}},"#,
    r#""code_paths":{"type":"array","items":{"type":"string"}}},"#,
    r#""required":["title","feature_ids","specifications","code_paths"]}}},"#,
    r#""required":["parts"]}"#,
);

/// One of the two answers of a difference, as a schema.
macro_rules! answer_schema {
    () => {
        concat!(
            r#"{"type":"object","additionalProperties":false,"properties":{"#,
            r#""label":{"type":"string","minLength":1,"pattern":"\\S"},"#,
            r#""consequence":{"type":"string","minLength":1,"pattern":"\\S"},"#,
            r#""edits":{"type":"array","items":{"#,
            r#""type":"object","additionalProperties":false,"properties":{"#,
            r#""path":{"type":"string","minLength":1,"pattern":"\\S"},"#,
            r#""heading":{"type":["string","null"]},"#,
            r#""old":{"type":"string"},"new":{"type":"string"}},"#,
            r#""required":["path","old","new"]}},"#,
            r#""work":{"type":["string","null"]}},"#,
            r#""required":["label","consequence","edits"]}"#,
        )
    };
}

/// EAC-FR-FVMZ, EAC-FR-TOMQ: the `drift_findings` document.
pub const DRIFT_FINDINGS_SCHEMA: &str = concat!(
    r#"{"type":"object","additionalProperties":false,"properties":{"#,
    r#""differences":{"type":"array","maxItems":100,"items":{"#,
    r#""type":"object","additionalProperties":false,"properties":{"#,
    // The tested difference, in the answer of a confirm turn alone.
    r#""id":{"type":["string","null"]},"#,
    r#""same_as":{"type":["string","null"]},"#,
    r#""question":{"type":"string","minLength":1,"pattern":"\\S"},"#,
    r#""statement":{"type":"string","minLength":1,"pattern":"\\S"},"#,
    r#""feature_ids":{"type":"array","items":{"type":"string"}},"#,
    r#""kind":{"type":"string","enum":["old_text","missing_work","missing_test","your_call"]},"#,
    // A missing test has no side, so the caller checks the lower bound of the others.
    r#""sides":{"type":"array","maxItems":6,"items":{"#,
    r#""type":"object","additionalProperties":false,"properties":{"#,
    r#""level":{"type":"string","enum":["hld","specification","code","test"]},"#,
    r#""path":{"type":["string","null"]},"#,
    r#""line":{"type":["integer","null"]},"#,
    r#""ref":{"type":["string","null"]},"#,
    r#""quote":{"type":["string","null"]}},"#,
    r#""required":["level"]}},"#,
    r#""answers":{"type":"object","additionalProperties":false,"properties":{"#,
    r#""design":"#,
    answer_schema!(),
    r#","built":"#,
    answer_schema!(),
    r#"},"required":["design","built"]},"#,
    r#""recommended":{"type":["object","null"],"additionalProperties":false,"properties":{"#,
    r#""answer":{"type":"string","enum":["design","built"]},"#,
    r#""reason":{"type":"string","minLength":1,"pattern":"\\S"}},"#,
    r#""required":["answer","reason"]},"#,
    r#""decision_commit":{"type":["string","null"]},"#,
    r#""minor":{"type":["boolean","null"]},"#,
    r#""behaviors":{"type":["array","null"],"maxItems":20,"items":{"#,
    r#""type":"object","additionalProperties":false,"properties":{"#,
    r#""text":{"type":"string","minLength":1,"pattern":"\\S"},"#,
    r#""ref":{"type":["string","null"]},"#,
    r#""path":{"type":"string","minLength":1,"pattern":"\\S"},"#,
    r#""quote":{"type":"string","minLength":1,"pattern":"\\S"}},"#,
    r#""required":["text","path","quote"]}}},"#,
    r#""required":["question","statement","feature_ids","kind","sides","answers"]}},"#,
    r#""read_paths":{"type":"array","items":{"type":"string"}},"#,
    r#""not_checked":{"type":"array","items":{"#,
    r#""type":"object","additionalProperties":false,"properties":{"#,
    r#""what":{"type":"string","minLength":1,"pattern":"\\S"},"#,
    r#""why":{"type":"string","minLength":1,"pattern":"\\S"}},"#,
    r#""required":["what","why"]}},"#,
    r#""more":{"type":"boolean"},"#,
    r#""planned":{"type":["integer","null"],"minimum":0}},"#,
    r#""required":["differences","read_paths","not_checked","more"]}"#,
);

/// Each document parsed once, on the terms of the review document of the
/// parent module.
pub(super) static DRIFT_SCOPE_SCHEMA_VALUE: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(DRIFT_SCOPE_SCHEMA).unwrap_or(Value::Null));
pub(super) static DRIFT_FINDINGS_SCHEMA_VALUE: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(DRIFT_FINDINGS_SCHEMA).unwrap_or(Value::Null));
