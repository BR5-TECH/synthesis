//! The tests of the ad-hoc items in the Factory tools
//! (`FTL-factory-tools.md` FTL-FR-PPEF, FTL-FR-ZVSR, FTL-FR-JOWD).

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use super::queue::ProposeQueueChangeArgs;
use super::reads::ReadFactoryStateArgs;
use super::*;
use crate::agent_conversations::{ConversationOrigin, OwnedRoots};
use crate::comments::{DiscussionTarget, FactorySurface, Participant};
use crate::factory::orchestrator::model::FactoryItemKind;
use crate::factory::orchestrator::ops_adhoc::add_adhoc_impl;
use crate::factory::orchestrator::store::{home, load};
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
use crate::logging::BUFFER;

// FTL-FR-ZVSR, FTL-FR-JOWD: `read_factory_state` returns an ad-hoc item as
// an item of the kind `adhoc`, also where a milestone limits the answer.
#[test]
fn read_factory_state_keeps_the_adhoc_items_of_a_milestone_answer() {
    let h = flow_harness();
    let draft = crate::drafts::create_draft_impl(&h.root(), Some("Work"), None).unwrap().draft.id;
    add_adhoc_impl(&h.handle(), &BUFFER, &FakeEffects::default(), &draft, "Fix", None).unwrap();
    let tool = ReadFactoryStateTool::new(h.handle());
    let m1 = tool.run(ReadFactoryStateArgs { milestone: Some("m1".into()) }).unwrap();
    let ids: Vec<&str> = m1.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(ids, ["f1", "t1", "t2", "AH-1"]);
    assert_eq!(m1.items[3].kind, FactoryItemKind::Adhoc);
    assert!(m1.order.contains(&"AH-1".to_string()) && !m1.order.contains(&"d1".to_string()));
}

// FTL-FR-PPEF, FOR-FR-SJGA, FOR-FR-XWNB: a step that names an ad-hoc item is
// the invalid change refusal, and nothing is recorded.
#[test]
fn a_queue_change_that_names_an_adhoc_item_is_refused() {
    let h = flow_harness();
    let draft = crate::drafts::create_draft_impl(&h.root(), Some("Work"), None).unwrap().draft.id;
    add_adhoc_impl(&h.handle(), &BUFFER, &FakeEffects::default(), &draft, "Fix", None).unwrap();
    let target = DiscussionTarget::Factory { surface: FactorySurface::Floor, subject: None };
    let thread = crate::factory::discussions::open_impl(&h.handle(), &BUFFER, &target).unwrap();
    let agent = Participant::Agent {
        agent_id: "a1".into(),
        handle: "foreman".into(),
        model: None,
        title: None,
    };
    let roots = OwnedRoots::new(h.root(), h.machine_store());
    let proposed = Arc::new(AtomicBool::new(false));
    let tool = ProposeQueueChangeTool::new(
        h.handle(),
        roots,
        ConversationOrigin::of(&thread),
        agent,
        proposed,
    );
    for json in [
        serde_json::json!([{ "kind": "set_priority", "item_id": "AH-1", "priority": "high" }]),
        serde_json::json!([{ "kind": "add_edge", "from": "AH-1", "to": "t1" }]),
        serde_json::json!([{ "kind": "add_edge", "from": "t1", "to": "AH-1" }]),
    ] {
        let steps: Vec<StepArg> = serde_json::from_value(json).unwrap();
        let err = tool.run(ProposeQueueChangeArgs { reason: "r".into(), steps }).unwrap_err();
        assert_eq!(err.code, "invalid_change");
    }
    assert!(load(&home(&h.handle()).unwrap()).unwrap().queue_proposals.is_empty());
}
