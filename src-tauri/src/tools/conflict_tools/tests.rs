use serde_json::json;

use super::*;
use crate::logging;
use crate::synthesis_store::conflicts::desk::{
    decide_synthesis_conflicts, list_synthesis_conflicts, undo_synthesis_conflict, Decision,
    CHANGED,
};
use crate::synthesis_store::mount::tests::{open, wait_until};
use crate::synthesis_store::repo::create_orphan_branch;
use crate::synthesis_store::sync::tests::{colleague_does, write_in};
use crate::synthesis_store::tests::{add_bare_remote, World};
use crate::tools::tests::block_on;
use rig::prelude::PortableTool as _;

const SETTINGS: &str = ".synthesis/project.toml";
const NOTE: &str = ".synthesis/notes/n1.toml";

fn note(body: &str) -> String {
    format!("id = \"n1\"\nbody = \"\"\"\n{body}\n\"\"\"\n")
}

// CFT-FR-EZUA, CFT-FR-ENQX, CFT-FR-NNQK, CFT-FR-IDBM, CFT-FR-FBVT, CFT-FR-VCPN, CFR-FR-NZAS,
// CFR-FR-QECI, CFR-FR-GROJ, DIB-FR-QWEN: from the change of a colleague to the answer of the author, through the
// thread, the tools, and the commands of the open project.
#[test]
fn the_agent_suggests_and_the_author_decides() {
    let world = World::new();
    let repo = world.repo();
    create_orphan_branch(&repo).unwrap();
    let bare = add_bare_remote(&repo, world.dir.path());
    let opened = open(&world);
    let machine = world.base.join("machine");
    std::fs::create_dir_all(&machine).unwrap();
    opened.project().set_store(machine);
    let app = opened.app.handle().clone();
    opened.mount(&world);
    let dir = world.store_dir();
    let status = || {
        crate::synthesis_store::commands::get_synthesis_status(app.clone(), Default::default())
            .unwrap()
    };
    let synced = || {
        wait_until(|| {
            status().sync.state == crate::synthesis_store::status::SyncPhase::Synced
                && status().sync.pending_commits == 0
        });
    };
    let there = |path: &str| {
        let bare = git2::Repository::open_bare(&bare).unwrap();
        let tree = bare.find_reference("refs/heads/synthesis").ok()?.peel_to_tree().unwrap();
        let entry = tree.get_path(std::path::Path::new(path)).ok()?;
        let blob = bare.find_blob(entry.id()).unwrap();
        Some(String::from_utf8(blob.content().to_vec()).unwrap())
    };
    let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
    let sink = heard.clone();
    tauri::Listener::listen_any(&app, CHANGED, move |event| {
        sink.lock().unwrap().push(serde_json::from_str(event.payload()).unwrap());
    });
    write_in(&dir, SETTINGS, "runs = 4\n");
    write_in(&dir, NOTE, &note("ask"));
    crate::synthesis_store::commands::retry_synthesis_sync(app.clone(), Default::default())
        .unwrap();
    wait_until(|| there(NOTE).is_some());
    synced();
    colleague_does(&bare, world.dir.path(), |clone| {
        write_in(clone, SETTINGS, "runs = 2\n");
        write_in(clone, NOTE, &note("ask Ben"));
    });
    write_in(&dir, SETTINGS, "runs = 6\n");
    write_in(&dir, NOTE, &note("ask the bank"));
    crate::synthesis_store::commands::retry_synthesis_sync(app.clone(), Default::default())
        .unwrap();
    wait_until(|| status().sync.conflicts == 2);

    let waiting = crate::factory::inbox::reads::conflicts(&app).unwrap().unwrap();
    assert_eq!((waiting.entry.open, waiting.entry.suggested), (2, 0));
    assert_eq!(waiting.names, ["Colleague"]);

    let read = ReadConflictsTool::new(app.clone());
    let all = block_on(read.call(ReadConflictsArgs::default())).unwrap().conflicts;
    let of = |thing: &str| all.iter().find(|c| c["thing"] == json!(thing)).unwrap();
    let (setting, text) = (of("setting"), of("note"));
    assert_eq!((&setting["in_use"]["value"], &setting["waiting"]["value"]), (&json!(2), &json!(6)));
    assert_eq!(
        (&setting["in_use"]["by"], &setting["waiting"]["by"]),
        (&json!("Colleague"), &json!("the author"))
    );
    let id = |c: &Value| c["id"].as_str().unwrap().to_string();

    let suggest = SuggestConflictAnswersTool::new(app.clone());
    let entry = |id: String, reason: &str, answer, text: Option<&str>| AnswerArg {
        id,
        reason: reason.into(),
        answer,
        text: text.map(str::to_string),
        question: Some("Who is asked?".into()),
    };
    let output = block_on(suggest.call(SuggestArgs {
        answers: vec![
            entry(
                id(text),
                "Both are to be asked.",
                Some(Use::Text),
                Some("ask Ben and the bank\n"),
            ),
            entry(id(setting), "I know no reason.", None, None),
            entry("no".into(), "x", None, None),
            entry(id(setting), " ", None, None),
        ],
    }))
    .unwrap();
    assert_eq!(output.recorded, 2);
    assert_eq!(
        output.refused.iter().map(|r| r.reason).collect::<Vec<_>>(),
        [UNKNOWN, BLANK_REASON]
    );
    // Nothing is decided by it.
    assert_eq!(std::fs::read_to_string(dir.join(SETTINGS)).unwrap(), "runs = 2\n");
    let list = list_synthesis_conflicts(app.clone(), Default::default()).unwrap();
    let conflict = list.conflicts.iter().find(|c| c.id == id(text)).unwrap();
    let suggestion = conflict.suggestion.clone().unwrap();
    assert_eq!(suggestion.question.as_deref(), Some("Who is asked?"));

    let answer = Decision {
        id: conflict.id.clone(),
        answer: Use::Text,
        text: suggestion.text,
        seen: conflict.in_use.value.clone(),
    };
    let outcome =
        decide_synthesis_conflicts(app.clone(), vec![answer], Default::default()).unwrap();
    assert_eq!((outcome.renewed.len(), outcome.refused.len()), (0, 0));
    wait_until(|| status().sync.conflicts == 1);
    let here = || std::fs::read_to_string(dir.join(NOTE)).unwrap();
    assert!(here().contains("ask Ben and the bank"));
    // CFR-FR-NZAS: the window hears each change, with the project that it is about.
    let heard = heard.lock().unwrap().clone();
    assert!(heard.iter().any(|event| event["open"] == 1 && event["projectId"].is_string()), "{heard:?}");
    undo_synthesis_conflict(app.clone(), id(text), Default::default()).unwrap();
    assert!(here().contains("ask Ben\n"));
    // The records have kinds and counts, and no value, name, or path.
    let filter = serde_json::from_value(json!({})).unwrap();
    let records = logging::BUFFER.query(&filter, None, 5000).unwrap().records;
    let of = |message: &str| {
        let found = records.iter().filter(|r| r.message.contains(message)).collect::<Vec<_>>();
        assert!(!found.is_empty(), "{message}");
        serde_json::to_string(&found).unwrap()
    };
    let join = of("a join of the synthesis branch found conflicts");
    let act = of("conflicts of the synthesis branch were answered");
    let tools = of("tool call completed");
    assert!(join.contains("note setting"), "{join}");
    assert!(act.contains("\"kinds\":\"note\""), "{act}");
    assert!(tools.contains(SUGGEST_CONFLICT_ANSWERS) && tools.contains(READ_CONFLICTS), "{tools}");
    for text in [join, act, tools] {
        for word in ["Ben", "bank", "n1", "Colleague", "project.toml", "no reason"] {
            assert!(!text.contains(word), "{word}: {text}");
        }
    }
}

// CFT-FR-EZUA: a long value is cut in the list and whole for one conflict.
#[test]
fn a_long_value_is_cut_in_the_list() {
    let long = Value::from("x".repeat(VALUE_LIMIT + 1));
    assert_eq!(shown(Some(&long), false)["cut"], json!(true));
    assert_eq!(shown(Some(&long), true), long);
    assert_eq!(shown(Some(&json!({ "blob": "a", "size": 7 })), false), json!("a file of 7 bytes"));
    assert_eq!(shown(None, false), json!("not there"));
}
