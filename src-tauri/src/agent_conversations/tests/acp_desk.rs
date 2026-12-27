//! The desk of the ACP server on the application, with a scripted model
//! (`APS-acp-server.md`). The protocol is tested in `crate::agent_servers::acp::tests`.

use super::*;
use crate::agent_groups::AgentGroupSettings;
use crate::agent_servers::acp::start;
use crate::agent_servers::acp::tests::{prompt, Client};
use crate::agent_servers::AppDesk;
use crate::external_agents::connections::{ConnectionRecord, SavedConnections};

fn with_project(replies: Vec<Result<ScriptedReply, &'static str>>) -> Harness {
    let h = Harness::scripted(replies).with_default_agent();
    h.create_agent("arch", "");
    h.mount();
    let root = h.root().path().to_path_buf();
    let access = h.app.state::<crate::fs::FsAccessState>().get().expect("access");
    let project = h.app.state::<ProjectState>();
    project.set_root_with_access(root.clone(), Some(access));
    project.set_anchor(root.to_string_lossy().into_owned());
    project.set_store(root);
    h
}

fn desk(h: &Harness) -> Arc<AppDesk<tauri::test::MockRuntime>> {
    // A test holds one project with no scope, so its id is empty.
    let open = Box::new(|_: &str| Ok(String::new()));
    Arc::new(AppDesk::new(h.app.handle().clone(), Some(open)))
}

// APS-FR-LKLX, APS-FR-YYHD, APS-FR-GZQB, APS-FR-QVWX, CMS-FR-TIQB, CMS-FR-JPJR,
// AGC-FR-GLOR, CVL-FR-ZPWB: a prompt is a comment in a discussion about the
// project, with the id of the session. The default agent answers it with the
// tools and the material of that target.
#[test]
fn a_prompt_is_answered_by_the_default_agent() {
    let h = with_project(vec![
        Ok(ScriptedReply::calls(crate::tools::skill_list::NAME, serde_json::json!({}))),
        Ok(ScriptedReply::answer(said("Nothing waits."))),
        Ok(ScriptedReply::answer(said("I am here."))),
    ]);
    let running = start("127.0.0.1:0".parse().unwrap(), desk(&h), None).expect("server");
    let cwd = h.root().path().to_string_lossy().into_owned();
    let session = tauri::async_runtime::block_on(async {
        let mut client = Client::connect(&running, 1).await;
        let made = client.call("session/new", serde_json::json!({ "cwd": cwd })).await.unwrap();
        let session = made["sessionId"].as_str().unwrap().to_string();
        let asked = client.send("session/prompt", prompt(&session, "What waits?")).await;
        let (result, updates) = client.answer(asked).await;
        assert_eq!(result.unwrap()["stopReason"], "end_turn");
        let of = |kind: &str| updates.iter().find(|u| u["sessionUpdate"] == kind).cloned();
        assert_eq!(of("tool_call").expect("call")["name"], crate::tools::skill_list::NAME);
        let text = &of("agent_message_chunk").expect("answer")["content"]["text"];
        assert!(text.as_str().unwrap().starts_with("Nothing waits."), "{text}");
        assert!(!text.as_str().unwrap().contains("<spoken>"));
        // The Dashboard conversation has a thread of its own, and one turn answers there.
        let floor = serde_json::json!({
            "sessionId": session, "configId": "surface", "value": "floor",
        });
        client.call("session/set_config_option", floor).await.unwrap();
        client.call("session/prompt", prompt(&session, "And there?")).await.unwrap();
        session
    });
    let held = comments::fold_project_discussions(&h.root());
    assert_eq!(held.len(), 1);
    assert_eq!((held[0].id.as_str(), held[0].comments.len()), (session.as_str(), 2));
    assert!(
        matches!(&held[0].comments[1].author, Participant::Agent { handle, .. } if handle == "Gerald")
    );
    let requests = h.seam.requests();
    let holds = |at: usize, tag: &str| requests[at].0.input.iter().any(|s| s.tag == tag);
    assert!(holds(0, "project_context") && holds(1, "project_context"));
    assert!(holds(2, "factory_context"));
    let has = |name: &str| requests[0].0.tools.iter().any(|t| t.name == name);
    assert!(has(crate::tools::spec_search::NAME) && !has("message_run"));
    let listed = comments::list_all_discussions_in(&h.root(), &h.root());
    assert!(listed.iter().any(|item| item.discussion.id == session));
}

// APS-FR-YYHD, CTA-FR-QNBS: a prompt with no mention reaches the agent that the
// author named last, and `@Gerald` hands the thread back. CTA-FR-KSSR: one that
// names an external agent starts no turn, and ends at once.
#[test]
fn a_prompt_with_no_mention_continues_with_the_agent_named_last() {
    let prompts = ["@arch look", "And now?", "@Gerald go on", "@codex and you?", "More?"];
    let reply = |n: usize| Ok(ScriptedReply::answer(said(format!("Answer {n}."))));
    let h = with_project((0..prompts.len()).map(reply).collect());
    // A mention of one agent starts no group here.
    let key = h.app.state::<ProjectState>().slot_key();
    let alone = AgentGroupSettings { enabled: false, ..Default::default() };
    h.store().save_agent_group_settings(&key, &alone).expect("settings");
    let codex = ConnectionRecord { name: "codex".into(), project_id: key, ..Default::default() };
    let connect = |saved: &mut SavedConnections| -> Result<(), ()> {
        saved.connections.push(codex);
        Ok(())
    };
    h.store().update_external_connections(connect).expect("settings").expect("a connection");
    let running = start("127.0.0.1:0".parse().unwrap(), desk(&h), None).expect("server");
    let cwd = h.root().path().to_string_lossy().into_owned();
    tauri::async_runtime::block_on(async {
        let mut client = Client::connect(&running, 1).await;
        let made = client.call("session/new", serde_json::json!({ "cwd": cwd })).await.unwrap();
        let session = made["sessionId"].as_str().unwrap();
        for text in prompts {
            client.call("session/prompt", prompt(session, text)).await.unwrap();
        }
    });
    let held = comments::fold_project_discussions(&h.root());
    let answered: Vec<_> = held[0]
        .comments
        .iter()
        .filter_map(|c| match &c.author {
            Participant::Agent { handle, .. } => Some(handle.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(answered, ["arch", "arch", "Gerald", "Gerald"]);
}
