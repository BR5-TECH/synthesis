//! More tests for `PDC-propose-task-changes-tool.md`.
//!
//! One part of `mod.rs`, which holds the fixtures these all run against.

use super::*;

// ---------------------------------------------------------------------------
// The arguments as a model actually sends them (TLC-FR-06, TLC-FR-08)
// ---------------------------------------------------------------------------
//
// Every other test in this file builds `ProposeTaskChangesArgs` in Rust, which
// exercises the tool and **not** the one thing between the model and the tool:
// the JSON. A schema that says one thing and a struct that reads another is a
// tool that refuses every real call while every test passes.

/// The arguments, deserialised from the JSON a model sends.
fn from_json(payload: serde_json::Value) -> ProposeTaskChangesArgs {
    serde_json::from_value(payload).expect("the schema's own shape deserialises")
}

// TLC-FR-06 / TLC-FR-08: a call composed exactly as the published schema
// describes it reaches the tool with its changes intact.
#[test]
fn the_json_a_model_sends_deserialises_into_the_arguments() {
    let parsed = from_json(serde_json::json!({
        "path": FILE,
        "rationale": RATIONALE,
        "hunks": [
            { "kind": "replace", "before": ORIGINAL, "after": PROPOSED },
            { "kind": "add", "after": "\n\nA new closing line.", "after_text": ORIGINAL },
            { "kind": "del", "before": "gone" },
        ],
    }));

    assert_eq!(parsed.path, FILE);
    assert_eq!(parsed.hunks.len(), 3, "every change survives the JSON");
    assert_eq!(parsed.hunks[0].before.as_deref(), Some(ORIGINAL));
    assert_eq!(parsed.hunks[1].after_text.as_deref(), Some(ORIGINAL));
    assert_eq!(parsed.hunks[2].kind.as_deref(), Some("del"));
    assert!(parsed.updates.is_none());
}

// TLC-FR-06: every property the schema publishes is one the arguments read, and
// under the same name. A property the model is told to send and the struct
// ignores is a change silently dropped on the way in.
#[test]
fn every_published_property_is_read_under_its_own_name() {
    let schema = parameters();
    let top = schema_keys(&schema["properties"]);
    let sent: serde_json::Value = serde_json::json!({
        "path": FILE,
        "rationale": RATIONALE,
        "updates": [{ "action": "withdraw", "id": "h-1" }],
        "hunks": [{ "kind": "replace", "before": ORIGINAL, "after": PROPOSED, "note": "why" }],
    });
    for key in &top {
        assert!(sent.get(key).is_some(), "the schema publishes `{key}` and nothing sends it");
    }
    let parsed = from_json(sent);
    let updates = parsed.updates.expect("updates");
    assert_eq!(updates[0].action.as_deref(), Some("withdraw"));
    assert_eq!(updates[0].id.as_deref(), Some("h-1"));
    assert_eq!(parsed.hunks[0].note.as_deref(), Some("why"));

    // And the same for each change's own properties: a property the schema
    // publishes and the argument ignores is a change silently dropped.
    let item = schema_keys(&schema["properties"]["hunks"]["items"]["properties"]);
    assert_eq!(item, ["after", "after_text", "before", "kind", "lead", "note", "trail"]);
    let sent_item = serde_json::json!({
        "kind": "replace",
        "before": ORIGINAL,
        "after": PROPOSED,
        "after_text": ORIGINAL,
        "lead": "the words before",
        "trail": "the words after",
        "note": "why",
    });
    // PDC-FR-04: `lead` and `trail` are read under their own names.
    let parsed_item: HunkArg = serde_json::from_value(sent_item.clone()).expect("decodes");
    assert_eq!(parsed_item.lead.as_deref(), Some("the words before"));
    assert_eq!(parsed_item.trail.as_deref(), Some("the words after"));
    for key in &item {
        assert!(sent_item.get(key).is_some(), "the schema publishes `{key}` on a change");
    }
}

// PDC-FR-18 / TLC-FR-14: a refused call is followable — the record says which
// correction the model was asked to make, and the shape of what it sent.
//
// Without this the eight invalid-argument refusals this tool can give all
// arrive under one word, and a call that keeps failing cannot be told apart
// from any other.
static PDC_REFUSAL_LOG: LogBuffer = LogBuffer::new();
static PDC_LEAK_LOG: LogBuffer = LogBuffer::new();
// The later refusal test keeps a buffer of its own: two tests that clear one
// shared buffer race each other when the suite runs in parallel.
pub(super) static PDC_SEVERAL_REFUSAL_LOG: LogBuffer = LogBuffer::new();

#[test]
fn a_refused_call_records_which_refusal_and_the_shape_of_the_arguments() {
    let f = Fixture::new();
    PDC_REFUSAL_LOG.clear();
    let refused = block_on(f.tool().with_buffer(&PDC_REFUSAL_LOG).call(ProposeTaskChangesArgs {
        path: FILE.into(),
        rationale: RATIONALE.into(),
        updates: None,
        hunks: vec![],
    }))
    .unwrap_err();
    assert_eq!(refused.to_string(), PROPOSAL_NO_HUNKS);

    let record = records(&PDC_REFUSAL_LOG, Domain::Ai)
        .into_iter()
        .rev()
        .find(|r| r.message == "tool call refused")
        .expect("the refusal is recorded");
    assert_eq!(record.fields["reason"], serde_json::json!("invalid_arguments"));
    // Which one, as a code — so a reader filtering a column finds it, and the
    // wording the model reads can change without the filter going quiet.
    assert_eq!(record.fields["refusal"], serde_json::json!("no_changes"));
    // And the shape that produced it.
    assert_eq!(record.fields["hunks"], serde_json::json!(0));
    assert_eq!(record.fields["updates"], serde_json::json!(0));
}

// PDC-FR-18: the record carries the shape and never the text — not the prompt,
// not the proposed replacement, not the rationale.
#[test]
fn a_refused_call_records_no_text_the_model_or_the_author_wrote() {
    let f = Fixture::new();
    // PDC-FR-UOBH: a name is only wrong where a proposal stands to be wrong
    // about, so one is recorded first and the refused call names a change of it
    // that is not there.
    f.call(ProposeTaskChangesArgs {
        path: FILE.into(),
        rationale: RATIONALE.into(),
        updates: None,
        hunks: vec![HunkArg {
            kind: Some("replace".into()),
            before: Some(ORIGINAL.into()),
            after: Some(PROPOSED.into()),
            after_text: None,
            lead: None,
            trail: None,
            note: None,
        }],
    })
    .expect("a proposal stands");
    PDC_LEAK_LOG.clear();
    let secret_before = "The original three paragraphs.";
    let secret_after = "A REPLACEMENT NOBODY SHOULD SEE IN A LOG";
    let _ = block_on(f.tool().with_buffer(&PDC_LEAK_LOG).call(ProposeTaskChangesArgs {
        path: FILE.into(),
        rationale: "A RATIONALE NOBODY SHOULD SEE IN A LOG <spoken>Hidden.</spoken>".into(),
        updates: Some(vec![UpdateArg {
            action: Some("change".into()),
            id: Some("no-such-change".into()),
            kind: Some("replace".into()),
            before: Some(secret_before.into()),
            after: Some(secret_after.into()),
            note: Some("A NOTE NOBODY SHOULD SEE IN A LOG".into()),
            ..UpdateArg::default()
        }]),
        hunks: Vec::new(),
    }));

    let rendered = serde_json::to_string(
        &records(&PDC_LEAK_LOG, Domain::Ai)
            .into_iter()
            .map(|r| (r.message, r.fields))
            .collect::<Vec<_>>(),
    )
    .expect("records render");
    let texts = [
        secret_after,
        "A RATIONALE NOBODY SHOULD SEE IN A LOG",
        "A NOTE NOBODY SHOULD SEE IN A LOG",
    ];
    let found = texts.iter().position(|text| rendered.contains(text));
    assert_eq!(found, None, "a log record carried the text at this place");
    // The shape did reach it, which is the whole point of the pair — and so did
    // the code, which is a term this file chose rather than anything composed.
    assert!(rendered.contains("hunksNamingText"));
    assert!(rendered.contains("no_such_change"));
    // And never the sentence the model was shown, which is what `reason` and
    // `refusal` exist to stand in for.
    assert!(!rendered.contains(UPDATE_NO_SUCH_CHANGE));
}

// ---------------------------------------------------------------------------
// A call the decoder used to refuse before the tool ever saw it (TLC-FR-07)
// ---------------------------------------------------------------------------
//
// A field the model left out, or filled with an explicit `null`, used to fail
// the decode and reach the model as "the arguments were not in the shape it
// expects" — the one sentence that is true of every mistake there is, carrying
// no record of its own because the tool never ran. Each of these now reaches
// the refusal this tool wrote for that exact mistake.
//
// In each, the `expect` is as much of the assertion as the refusal is: a call
// that no longer decodes never reaches the tool at all.

// TLC-FR-07 / PDC-FR-05 / PDC-FR-07: a call that left out a field, or sent
// `null` for it, reads the refusal of that field: the blank rationale, the one
// file a task holds, or no changes.
#[test]
fn a_call_with_a_missing_or_null_field_reads_the_refusal_of_that_field() {
    let f = Fixture::new();
    let cases = [
        ("rationale", PROPOSAL_RATIONALE_BLANK.to_string()),
        ("path", ToolRefusal::ProposalPathMissing.to_string()),
        ("hunks", PROPOSAL_NO_HUNKS.to_string()),
    ];
    for (field, message) in cases {
        for null in [false, true] {
            let mut payload = serde_json::json!({
                "path": FILE,
                "rationale": RATIONALE,
                "hunks": [{ "kind": "replace", "before": ORIGINAL, "after": PROPOSED }],
            });
            if null {
                payload[field] = serde_json::Value::Null;
            } else {
                payload.as_object_mut().expect("an object").remove(field);
            }
            let args: ProposeTaskChangesArgs = serde_json::from_value(payload)
                .unwrap_or_else(|error| panic!("{field}, null {null}: {error}"));
            let blank = match field {
                "rationale" => args.rationale.is_empty(),
                "path" => args.path.is_empty(),
                _ => args.hunks.is_empty(),
            };
            assert!(blank, "{field}, null {null}");
            let refused = f.call(args).unwrap_err();
            assert_eq!(refused.to_string(), message, "{field}, null {null}");
        }
    }
}

// TLC-FR-07 / PDC-FR-07: an argument set carrying nothing at all is the
// no-changes refusal, which is the **first** of the three the tool checks.
//
// Pinned because all three of its fields now default, so an empty object is a
// call the tool answers rather than one the decoder refuses — and which of the
// three corrections the model is asked to make is then a choice this file makes
// rather than an accident of the order the checks happen to stand in.
#[test]
fn a_call_carrying_nothing_at_all_is_asked_for_changes_first() {
    let f = Fixture::new();
    let args: ProposeTaskChangesArgs =
        serde_json::from_value(serde_json::json!({})).expect("an empty argument set decodes");
    let refused = block_on(f.tool().call(args)).unwrap_err();
    assert_eq!(refused.to_string(), PROPOSAL_NO_HUNKS);
}

// TLC-FR-07: forgiveness reaches the list and stops there. A change that is
// itself `null` is not an empty change the tool can describe — there is no
// field of it to name in a refusal — so the argument set does not decode, and
// the model reads the boundary's own sentence.
#[test]
fn a_change_that_is_itself_null_does_not_decode() {
    let outcome: Result<ProposeTaskChangesArgs, _> = serde_json::from_value(serde_json::json!({
        "path": FILE,
        "rationale": RATIONALE,
        "hunks": [serde_json::Value::Null],
    }));
    assert!(outcome.is_err(), "a null change decoded as something");
}

// PDC-FR-04 / TLC-FR-07: the call a model composes from the schema records a
// proposal, the whole way through, from JSON to the record on disk. A change
// names the text it changes and nothing about where in the file it stands, so a
// line number beside the text is ignored. A field that this tool does not know
// is ignored too, and the model keeps the call.
#[test]
fn a_call_sent_as_json_records_the_change_that_its_text_names() {
    for (name, payload) in [
        (
            "as the schema describes it",
            serde_json::json!({
                "path": FILE,
                "rationale": RATIONALE,
                "hunks": [{ "kind": "replace", "before": ORIGINAL, "after": PROPOSED }],
            }),
        ),
        (
            // A line the prompt does not have, beside text it does.
            "with a line number",
            serde_json::json!({
                "path": FILE,
                "rationale": RATIONALE,
                "hunks": [{ "before": ORIGINAL, "after": PROPOSED, "line": 900 }],
            }),
        ),
        (
            "with unknown fields",
            serde_json::json!({
                "path": FILE,
                "rationale": RATIONALE,
                "confidence": 0.9,
                "hunks": [{ "before": ORIGINAL, "after": PROPOSED, "reason": "tighter" }],
            }),
        ),
    ] {
        let f = Fixture::new();
        let out = f.call(from_json(payload)).expect(name);
        assert!(out.proposed, "{name}");
        let hunks = f.hunks_of_the_one_proposal();
        assert_eq!(hunks.len(), 1, "{name}");
        assert_eq!(hunks[0].before_text(), ORIGINAL, "{name}");
        assert_eq!(hunks[0].after_text(), PROPOSED, "{name}");
    }
}
