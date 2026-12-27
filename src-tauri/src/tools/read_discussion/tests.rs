//! `read_discussion` on an open project with a Flow plan (MRT-FR-JCTE to
//! MRT-FR-NJWT).

use serde_json::{json, Value};

use super::*;
use crate::comments::Stamp;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};

fn agent() -> Participant {
    Participant::Agent {
        agent_id: "gerald".into(),
        handle: "Gerald".into(),
        model: None,
        title: None,
    }
}

struct World {
    h: Harness,
    thread: comments::Discussion,
}

impl World {
    fn new() -> World {
        let h = flow_harness();
        let stamp = Stamp { by: &agent(), at: "2026-01-01T00:00:00Z" };
        let (thread, _) = comments::open_factory_discussion_in(
            &h.machine_store(),
            &DiscussionTarget::floor(),
            "I look at the queue.",
            stamp,
        )
        .unwrap();
        World { h, thread }
    }

    fn roots(&self) -> OwnedRoots {
        OwnedRoots::new(self.h.root(), self.h.machine_store()).with_synthesis(self.h.root())
    }

    fn call(&self, tool: rig::tool::DynamicTool, arguments: Value) -> Result<Value, String> {
        let done = tauri::async_runtime::block_on(tool.execute(arguments));
        done.map(|output| output.as_json().unwrap().clone()).map_err(|e| e.to_string())
    }

    fn read(&self, after: Option<&str>) -> Result<Value, String> {
        let arguments = json!({ "discussion_id": self.thread.id, "after_comment_id": after });
        self.call(read_tool(&self.h.handle(), &self.roots()), arguments)
    }

    /// The last proposal of the discussion: its kind and its state.
    fn last(&self) -> (String, String) {
        let read = self.read(None).unwrap();
        let proposal = read["comments"].as_array().unwrap().last().unwrap()["proposals"][0].clone();
        let text = |key: &str| proposal[key].as_str().unwrap().to_string();
        (text("kind"), text("state"))
    }
}

macro_rules! propose {
    ($world:expr, $tool:ident, $arguments:expr) => {{
        let tool = crate::tools::factory_tools::$tool::new(
            $world.h.handle(),
            $world.roots(),
            crate::agent_conversations::ConversationOrigin::of(&$world.thread),
            agent(),
            std::sync::Arc::default(),
        );
        let tool = crate::agent_conversations::tool_wiring::erase_tool(tool);
        $world.call(tool, $arguments).expect("a proposal")
    }};
}

// MRT-FR-JCTE, MRT-FR-IECV, MRT-FR-PYXP, MRT-FR-YMRU, MRT-FR-DIOB, FOR-FR-QLXC: an agent
// reads the comments, that its queue proposal waits, and what the author decided.
#[test]
fn an_agent_reads_what_the_author_decided() {
    use crate::factory::orchestrator::{model::ProposalDecision, ops_control};
    let w = World::new();
    let read = w.read(None).unwrap();
    assert_eq!(read["target"], json!({ "kind": "factory", "surface": "floor" }));
    let first = read["comments"][0].clone();
    assert_eq!((&first["author"], &first["author_kind"]), (&json!("Gerald"), &json!("agent")));
    let app = w.h.handle();
    let log = &crate::logging::BUFFER;
    let steps = json!([{ "kind": "set_priority", "item_id": "t2", "priority": "high" }]);
    for (decision, state) in
        [(ProposalDecision::Reject, "rejected"), (ProposalDecision::Accept, "accepted")]
    {
        propose!(w, ProposeQueueChangeTool, json!({ "reason": "Urgent.", "steps": steps }));
        assert_eq!(w.last(), ("queue_change".to_string(), "waiting".to_string()));
        let factory = ops_control::get_state_impl(&app, log, &LiveEffects).unwrap();
        let recorded = &factory.queue_proposals[0];
        ops_control::decide_impl(
            &app,
            log,
            &LiveEffects,
            &recorded.id,
            decision,
            &recorded.plan_revision,
        )
        .expect("the author decides");
        assert_eq!(w.last().1, state);
    }
    let new = w.read(first["id"].as_str()).unwrap();
    assert_eq!(new["comments"].as_array().unwrap().len(), 2);
    assert!(w.read(Some("none")).unwrap_err().contains("no comment with this"));
    let unknown = json!({ "discussion_id": "none" });
    let refused = w.call(read_tool(&app, &w.roots()), unknown).unwrap_err();
    assert!(refused.contains("No discussion has this id"), "{refused}");
}

// MRT-FR-YMRU, FTL-FR-ESQL: a start proposal waits while its items are ready, and
// is closed after that.
#[test]
fn a_start_proposal_waits_while_its_items_are_ready() {
    use crate::factory::orchestrator::ops_control::get_state_impl;
    use crate::factory::orchestrator::ops_items::{
        approve_impl, link_change_request_impl, revoke_impl,
    };
    let w = World::new();
    let (app, log, fx) = (w.h.handle(), &crate::logging::BUFFER, FakeEffects::default());
    let change = crate::factory::hld::ChangeRequestRef::Openspec { change: "c-d1".into() };
    link_change_request_impl(&app, log, &fx, "d1", change).unwrap();
    let revision = get_state_impl(&app, log, &fx).unwrap().plan_revision;
    approve_impl(&app, log, &fx, "d1", &revision).unwrap();
    propose!(w, ProposeRunStartTool, json!({ "reason": "It is ready.", "item_ids": ["d1"] }));
    assert_eq!(w.last(), ("run_start".to_string(), "waiting".to_string()));
    revoke_impl(&app, log, &fx, "d1").unwrap();
    assert_eq!(w.last().1, "closed");
}
