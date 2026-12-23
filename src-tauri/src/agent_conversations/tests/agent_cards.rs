//! The generation of an agent card (AGR-FR-WDMA, AGR-FR-CMVS, AGR-FR-ZHKP,
//! AGR-FR-NBRZ): the call, what it stores, and what it leaves as it was.

use super::agent_groups::*;
use super::*;
use crate::agent_conversations::agent_cards::{
    generate_and_store_card, regenerate_card, ERR_CARD_GENERATION_FAILED,
};
use crate::agents::{Agent, AgentCard, AgentScope};

const REPLY: &str = r#"{"description": "Reviews structure.", "skills": [{"name": "Review", "description": "Finds weak seams."}]}"#;

fn harness(reply: Result<&'static str, &'static str>) -> (Harness, Arc<RoutedSeam>, Agent) {
    let seam = RoutedSeam::new(move |_| reply.map(str::to_string));
    let h = Harness::with_patient_seam(Box::new(seam.clone()));
    let agent = h.create_agent("arch", "ARCH-PERSONA");
    (h, seam, agent)
}

fn generate(h: &Harness, agent: &Agent) {
    let app = h.app.handle().clone();
    generate_and_store_card(&app, PROJECT_KEY, None, AgentScope::Personal, agent);
}

fn stored(h: &Harness, agent: &Agent) -> AgentCard {
    agents::find_in_scope(&h.store(), None, AgentScope::Personal, &agent.id).expect("agent").card
}

/// Store `card` as the card of `agent`, as the author's own edit or not.
fn put(h: &Harness, agent: &Agent, card: AgentCard) {
    agents::apply_generated_card(&h.store(), None, AgentScope::Personal, &agent.id, card, None)
        .expect("stored");
}

fn edited() -> AgentCard {
    AgentCard { name: "Mine".into(), description: "By hand.".into(), edited: true, skills: vec![] }
}

// AGR-FR-CMVS, AGR-FR-WDMA: one call with no tool reads the persona, and its
// answer replaces the fallback card.
#[test]
fn a_generated_card_replaces_the_fallback() {
    let (h, seam, agent) = harness(Ok(REPLY));
    generate(&h, &agent);
    let card = stored(&h, &agent);
    assert_eq!((card.name.as_str(), card.edited), ("arch", false));
    assert_eq!(card.description, "Reviews structure.");
    let request = &seam.requests()[0];
    assert!(request.tools.is_empty() && request.native_tools.is_empty());
    assert!(request.input[0].body.contains("ARCH-PERSONA"));
}

// AGR-FR-ZHKP, AGR-FR-TQGE: a failed call keeps the fallback, and no generation
// replaces an edited card or a persona that changed during the call.
#[test]
fn a_generation_leaves_what_it_must_not_replace() {
    let (h, _, agent) = harness(Err("server_error"));
    generate(&h, &agent);
    assert_eq!(stored(&h, &agent), agent.card);

    let (h, _, agent) = harness(Ok(REPLY));
    put(&h, &agent, edited());
    generate(&h, &agent);
    assert_eq!(stored(&h, &agent), edited());

    let (h, _, agent) = harness(Ok(REPLY));
    let mut earlier = agent.clone();
    earlier.instructions = "What the persona said before.".into();
    generate(&h, &earlier);
    assert_eq!(stored(&h, &agent), agent.card);
}

// AGR-FR-NBRZ: a regeneration replaces an edited card, and a failed one is
// refused and changes nothing.
#[test]
fn a_regeneration_replaces_an_edited_card_or_refuses() {
    for (reply, succeeds) in [(Ok(REPLY), true), (Ok("no card here"), false)] {
        let (h, _, agent) = harness(reply);
        put(&h, &agent, edited());
        let app = h.app.handle().clone();
        let result = regenerate_card(&app, PROJECT_KEY, None, AgentScope::Personal, &agent.id);
        if succeeds {
            assert!(!result.expect("regenerated").card.edited);
            assert_eq!(stored(&h, &agent).description, "Reviews structure.");
        } else {
            assert_eq!(result.unwrap_err(), ERR_CARD_GENERATION_FAILED);
            assert_eq!(stored(&h, &agent), edited());
        }
    }
}
