//! `DRT-drift-tools.md`: the definitions of the drift tools, what `read_drift`
//! answers, and the refusals. `check_drift` starts a real run in
//! `crate::graduation::tests::drift_run`.

use serde_json::json;

use super::*;
use crate::comments::{self, Attachment, DiscussionTarget, Participant};
use crate::factory::drift::tests_deciding::World;
use crate::factory::maintainer::model::ActionCause;
use crate::logging::BUFFER;

fn gerald() -> Participant {
    Participant::Agent {
        agent_id: crate::agents::DEFAULT_AGENT_ID.into(),
        handle: "gerald".into(),
        model: None,
        title: None,
    }
}

// DRT-FR-OTWM: each description is the fixed text of the specification, and each
// schema has its arguments.
#[test]
fn each_drift_tool_has_the_text_and_the_arguments_of_its_specification() {
    let spec = include_str!("../../../../specifications/tools/DRT-drift-tools.md");
    let w = World::usual();
    let (app, author) = (w.app(), Some(ActionCause::Author));
    let definitions = [
        rig::tool::tool_definition(&CheckDriftTool::new(app.clone(), "d", gerald(), author)),
        rig::tool::tool_definition(&ReadDriftTool::new(app.clone())),
        rig::tool::tool_definition(&ReviseDriftTool::new(app, author)),
    ];
    let arguments: [(&str, &[&str], &[&str]); 3] = [
        ("check_drift", &["continues", "request"], &[]),
        ("read_drift", &["changed", "check_id", "difference_id"], &[]),
        (
            "revise_drift",
            &["answer", "check_id", "difference_id", "recommended", "statement"],
            &["check_id", "difference_id"],
        ),
    ];
    for (definition, (name, properties, required)) in definitions.iter().zip(arguments) {
        assert_eq!(definition.name, name);
        assert!(spec.contains(&format!("> `{name}`: {}\n", definition.description)), "{name}");
        let schema = &definition.parameters;
        let mut keys: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
        keys.sort_unstable();
        assert_eq!(keys, properties, "{name}");
        let listed = schema.get("required").cloned().unwrap_or_else(|| json!([]));
        assert_eq!(listed, json!(required), "{name}");
    }
}

// DRT-FR-DOZK, DRT-FR-GQMH: with no id, the checks and what was never
// checked. With a check, its differences without their edits. With a difference, all
// of it.
#[test]
fn read_drift_answers_the_list_a_check_and_a_difference() {
    let w = World::usual();
    let read = |args: serde_json::Value| {
        ReadDriftTool::new(w.app()).run(serde_json::from_value(args).unwrap())
    };
    let specs = |root: &str| {
        w.h.write(&format!("{root}/a.md"), "# A\n\n**HLD:** A-1\n");
        w.h.write(&format!("{root}/b.md"), "# B\n\n**HLD:** A-2\n");
    };
    specs("specifications");
    let list = read(json!({})).unwrap();
    assert_eq!(list["checks"][0]["id"], "dc1");
    assert_eq!(list["checks"][0]["parts"], json!({ "total": 2, "checked": 1, "left": 1 }));
    assert_eq!((&list["never"], &list["changed"]), (&json!(2), &json!(0)));
    assert!(list.get("paths").is_none());
    let list = read(json!({ "changed": true })).unwrap();
    assert_eq!(list["paths"], json!(["specifications/a.md", "specifications/b.md"]));

    let check = read(json!({ "check_id": " dc1 " })).unwrap();
    assert_eq!(check["parts"].as_array().unwrap().len(), 2);
    let found = &check["differences"][0];
    assert_eq!((&found["id"], &found["state"]), (&json!("d1"), &json!("open")));
    let built = &found["answers"]["built"];
    assert!(built.get("edits").is_none() && built["label"] == "L", "{built}");
    let whole = read(json!({ "check_id": "dc1", "difference_id": "d1" })).unwrap();
    assert_eq!(whole["answers"]["built"]["edits"][0]["old"], "merges its branch");

    for (args, code) in [
        (json!({ "check_id": "dc9" }), "unknown_check"),
        (json!({ "difference_id": "dc9-1" }), "unknown_check"),
        (json!({ "check_id": "dc1", "difference_id": "d9" }), "unknown_difference"),
    ] {
        let refusal = read(args).unwrap_err();
        assert_eq!((refusal.code, refusal.retryable), (code, true));
    }
}

// DRT-FR-VPGK, DRT-FR-NVXD, DRT-FR-LEVA: only a message of the author asks for another text, and a
// refusal says what is wrong with the edit.
#[test]
fn revise_drift_works_for_the_author_alone() {
    let w = World::usual();
    let revise = |cause, old: &str| {
        let args = json!({ "check_id": "dc1", "difference_id": "d1", "answer": {
            "key": "built", "label": "No", "consequence": "It ends.",
            "edits": [{ "path": "docs/HLD.md", "old": old, "new": "ends" }] } });
        ReviseDriftTool::new(w.app(), cause).run(serde_json::from_value(args).unwrap())
    };
    let author = Some(ActionCause::Author);
    for (cause, old, code, retryable) in [
        (Some(ActionCause::Event), "merges its branch", "not_allowed", false),
        (None, "merges its branch", "not_allowed", false),
        (author, "No such text", "bad_edit", true),
    ] {
        let refusal = revise(cause, old).unwrap_err();
        assert_eq!((refusal.code, refusal.retryable), (code, retryable));
        assert!(code != "bad_edit" || refusal.message.starts_with("Edit 1"), "{refusal}");
    }
    assert!(revise(author, "merges its branch").unwrap().revised);
    let filter = crate::logging::LogFilter::default();
    let (records, _) = BUFFER.export_text(&filter).expect("the records");
    assert!(records.contains("revise_drift") && records.contains("not_allowed"));
    for text in ["Secret", "It ends.", "merges its branch"] {
        assert!(!records.contains(text), "a record holds {text:?}");
    }
}

// DRT-FR-FHKP, CMS-FR-DRQX: the card goes to the next comment of the agent, one time.
// No comment of another author carries it.
#[test]
fn the_card_of_a_check_goes_to_the_next_comment_of_the_agent() {
    let w = World::usual();
    let floor = DiscussionTarget::floor();
    let thread = crate::factory::discussions::open_impl(&w.app(), &BUFFER, &floor).unwrap();
    let card = || Attachment::DriftCheck { check_id: "dc1".into(), request: "Is it true?".into() };
    comments::add_turn_card(&thread.id, &gerald(), card());
    let say = |id: &str, by: &Participant| {
        let stamp = comments::Stamp { by, at: "2026-12-29T10:00:00Z" };
        let store = w.h.machine_store();
        let log = thread.log_ref();
        let body = "I check it.".to_string();
        let said = comments::append_agent_comment_with(
            &store,
            log,
            &thread.id,
            id.into(),
            body,
            vec![],
            stamp,
        );
        let mine = said.unwrap().comments.into_iter().find(|c| c.id == id);
        mine.expect("the comment").attachments
    };
    assert_eq!(say("c1", &Participant::synthesis()), []);
    assert_eq!(say("c2", &gerald()), [card()]);
    assert_eq!(say("c3", &gerald()), []);
}
