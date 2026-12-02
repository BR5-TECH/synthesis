//! The panel of advisors (AGC-FR-RFJX, AGC-FR-HVQD, AGC-FR-NXPQ) and the brief
//! of Meta (AGC-FR-HVQD, CVL-FR-RBQV, CVL-FR-KZMB, CVL-FR-OGXZ).
//!
//! Shares the seam and the helpers of `agent_groups`. The advisors run in
//! parallel, so a request is found by its persona and never by its index.
//! Nothing here waits on time.

use super::agent_groups::*;
use super::speech_turns::{end, speak_to};
use super::*;
use crate::agent_conversations::advisors::{advisor_panel_section, brief_of, meta_brief_section};
use crate::agents::{AgentAvailability, ProjectAgent};

const ADVICE: &str = "Important points:\n- a point\nKey questions:\n- a question";

fn member(nickname: &str, title: &str, instructions: &str) -> ProjectAgent {
    ProjectAgent {
        agent: Agent {
            nickname: nickname.into(),
            title: title.into(),
            instructions: instructions.into(),
            model_id: "m".into(),
            ..Default::default()
        },
        scope: agents::AgentScope::Personal,
        availability: AgentAvailability::Ready,
    }
}

/// Three agents with titles, so a panel has a role to name.
fn titled_harness(seam: Arc<RoutedSeam>) -> (Harness, Discussion) {
    let h = Harness::with_patient_seam(Box::new(seam));
    h.mount();
    h.create_titled_agent("arch", "ARCH-PERSONA", "Architect");
    h.create_titled_agent("sec", "SEC-PERSONA", "Security reviewer");
    h.create_titled_agent("ops", "OPS-PERSONA", "Operator");
    let thread = h.seed_artifact_thread("spec.md", "Some artifact source here.");
    (h, thread)
}

fn panel_of(request: &AgentRequest) -> Option<String> {
    request.input.iter().find(|s| s.tag == "advisor_panel").map(|s| s.body.clone())
}

fn advising(request: &AgentRequest) -> bool {
    request.instructions.contains(ADVISOR_MARK)
}

fn asks_then_answers() -> Arc<RoutedSeam> {
    RoutedSeam::replying(|r, exchange| {
        if advising(r) {
            Ok(text_reply(said(ADVICE)))
        } else {
            Ok(meta_asks_advisors(
                r,
                exchange,
                "What does your role see?",
                text_reply(said("Done.")),
            ))
        }
    })
}

// AGC-FR-RFJX: every request of a Meta turn holds the panel of the other ready
// agents, with nickname, title, and instructions. Meta is not
// on its own panel.
#[test]
fn a_meta_turn_reads_the_roles_of_the_other_agents() {
    let seam = asks_then_answers();
    let (h, thread) = titled_harness(seam.clone());
    switch(&h, true, 60);
    dispatch_group(&h, &["arch"], &thread).expect("dispatch");
    h.settle();
    let metas: Vec<AgentRequest> =
        seam.requests().into_iter().filter(|r| !advising(r) && persona_of(r) == "ARCH").collect();
    assert!(!metas.is_empty());
    for request in &metas {
        let panel = panel_of(request).expect("panel");
        assert!(
            panel.contains("nickname: sec\ntitle: Security reviewer\ninstructions:\nSEC-PERSONA")
        );
        assert!(panel.contains("nickname: ops\ntitle: Operator\ninstructions:\nOPS-PERSONA"));
        assert_eq!(panel.matches("nickname: ").count(), 2, "{panel}");
        assert!(!panel.contains("nickname: arch"), "{panel}");
    }
}

// AGC-FR-HVQD, AGC-FR-GNMP: each advisor reads the brief and a panel of the
// other advisors, with nickname and title alone. Neither Meta nor the advisor
// itself is on it.
#[test]
fn an_advisor_reads_the_other_advisors_without_their_instructions() {
    let seam = asks_then_answers();
    let (h, thread) = titled_harness(seam.clone());
    switch(&h, true, 60);
    dispatch_group(&h, &["arch"], &thread).expect("dispatch");
    h.settle();
    let advisors: Vec<AgentRequest> = seam.requests().into_iter().filter(advising).collect();
    assert_eq!(advisors.len(), 2);
    for request in &advisors {
        let (own, other, title) = match persona_of(request) {
            "SEC" => ("sec", "ops", "Operator"),
            "OPS" => ("ops", "sec", "Security reviewer"),
            persona => panic!("unexpected advisor {persona}"),
        };
        let panel = panel_of(request).expect("panel");
        assert_eq!(panel, format!("nickname: {other}\ntitle: {title}"));
        assert!(!panel.contains(&format!("nickname: {own}")));
        let brief = request.input.iter().find(|s| s.tag == "meta_brief").expect("brief");
        assert_eq!(brief.body, "What does your role see?");
    }
}

// AGC-FR-RFJX, AGC-FR-HVQD: with one other agent, Meta's panel names that
// agent, and the one advisor has no other advisor to read.
#[test]
fn a_group_of_two_gives_the_advisor_no_panel() {
    let seam = asks_then_answers();
    let h = Harness::with_patient_seam(Box::new(seam.clone()));
    h.mount();
    h.create_titled_agent("arch", "ARCH-PERSONA", "Architect");
    h.create_titled_agent("sec", "SEC-PERSONA", "Security reviewer");
    let thread = h.seed_artifact_thread("spec.md", "Some artifact source here.");
    switch(&h, true, 60);
    dispatch_group(&h, &["arch"], &thread).expect("dispatch");
    h.settle();
    let requests = seam.requests();
    let meta = requests.iter().find(|r| !advising(r)).expect("meta");
    let panel = panel_of(meta).expect("panel");
    assert!(panel.starts_with("nickname: sec\ntitle: Security reviewer"), "{panel}");
    let advisor = requests.iter().find(|r| advising(r)).expect("advisor");
    assert!(panel_of(advisor).is_none());
}

// AGC-FR-RFJX: only a Meta turn has the panel. A regular turn and the turns of
// a synthesis group have none.
#[test]
fn only_a_meta_turn_reads_the_panel_with_instructions() {
    for (enabled, tagged) in [(false, vec!["arch"]), (true, vec!["arch", "sec"])] {
        let seam = RoutedSeam::new(|r| {
            if r.instructions.contains(CLASSIFIER_MARK) {
                Ok("arch".into())
            } else {
                Ok(said(format!("reply of {}", persona_of(r))))
            }
        });
        let (h, thread) = titled_harness(seam.clone());
        switch(&h, enabled, 60);
        dispatch_group(&h, &tagged, &thread).expect("dispatch");
        h.settle();
        let requests = seam.requests();
        let personas: Vec<&str> = requests.iter().map(persona_of).collect();
        assert!(personas.contains(&"ARCH"), "{personas:?}");
        if enabled {
            assert!(personas.contains(&"SEC"), "{personas:?}");
        }
        assert!(requests.iter().all(|r| panel_of(r).is_none()));
    }
}

// AGC-FR-RFJX, AGC-FR-DLXE: the Meta turn of a speech reads the panel too.
#[test]
fn the_meta_turn_of_a_speech_reads_the_panel() {
    let seam = RoutedSeam::replying(|_, _| Ok(text_reply(said("Reply."))));
    let (h, thread) = titled_harness(seam.clone());
    switch(&h, true, 60);
    let origin = ConversationOrigin::of(&thread);
    speak_to(&h, "arch", &origin, "sp-1", "What do you think?").expect("turn");
    end(&h, "sp-1", Some(&thread.comments[0].id));
    h.settle();
    let panel = panel_of(&seam.requests()[0]).expect("panel");
    assert!(panel.contains("nickname: sec\ntitle: Security reviewer\ninstructions:"));
}

// AGC-FR-RFJX: the instructions on the panel are cut at 600 characters,
// counted as characters and not as bytes.
#[test]
fn the_panel_cuts_instructions_at_600_characters() {
    for (instructions, kept) in [
        ("a".repeat(600), "a".repeat(600)),
        ("b".repeat(601), "b".repeat(600)),
        ("é".repeat(700), "é".repeat(600)),
    ] {
        let roster = [member("sec", "Security reviewer", &instructions)];
        let panel = advisor_panel_section(&roster, &[], true).expect("panel");
        assert_eq!(
            panel.body,
            format!("nickname: sec\ntitle: Security reviewer\ninstructions:\n{kept}")
        );
    }
}

// AGC-FR-RFJX, AGC-FR-HVQD: an agent that is not ready is not on the panel, the
// excluded nicknames match with any case, and with no one left there is no
// section.
#[test]
fn the_panel_lists_ready_agents_that_are_not_excluded() {
    let mut ghost = member("ghost", "Ghost", "GHOST");
    ghost.availability = AgentAvailability::ModelUnavailable;
    let mut no_model = member("blank", "Blank", "BLANK");
    no_model.agent.model_id = String::new();
    let roster =
        [member("arch", "Architect", "ARCH"), member("sec", "Security", "SEC"), ghost, no_model];
    let panel = advisor_panel_section(&roster, &["ARCH"], false).expect("panel");
    assert_eq!(panel.body, "nickname: sec\ntitle: Security");
    let both = advisor_panel_section(&roster, &[], false).expect("panel");
    assert_eq!(both.body, "nickname: arch\ntitle: Architect\n\nnickname: sec\ntitle: Security");
    assert!(advisor_panel_section(&roster, &["arch", "Sec"], false).is_none());
    assert!(advisor_panel_section(&[], &[], true).is_none());
}

// AGC-FR-NXPQ, AGC-FR-11: the panel is bound like every other section.
#[test]
fn the_panel_section_is_bound() {
    let roster: Vec<ProjectAgent> = (0..100)
        .map(|n| member(&format!("agent{n}"), &"t".repeat(400), &"i".repeat(600)))
        .collect();
    let panel = advisor_panel_section(&roster, &[], true).expect("panel");
    assert!(panel.truncated);
    assert!(panel.body.ends_with("[This material is partial: it was truncated here.]"));
}

// AGC-FR-HVQD: the brief is trimmed, holds up to 1000 characters, and an empty
// or absent brief is refused. The old argument name is no brief.
#[test]
fn the_brief_is_bound_to_1000_characters() {
    assert_eq!(
        brief_of(&serde_json::json!({ "brief": "  The task.  " })).expect("brief"),
        "The task."
    );
    assert!(brief_of(&serde_json::json!({ "brief": "é".repeat(1000) })).is_ok());
    let long = brief_of(&serde_json::json!({ "brief": "é".repeat(1001) })).expect_err("too long");
    assert!(long.to_string().contains("The brief is too long"), "{long}");
    let old = brief_of(&serde_json::json!({ "question": "Old shape?" })).expect_err("empty");
    assert!(old.to_string().contains("The brief is empty"), "{old}");
    assert_eq!(meta_brief_section("The task.").tag, "meta_brief");
}

// AGC-FR-HVQD: the tool asks for `brief` and for nothing else.
#[test]
fn the_tool_requires_a_brief() {
    let seam = RoutedSeam::replying(|_, _| Ok(text_reply(said("Alone."))));
    let (h, thread) = titled_harness(seam.clone());
    switch(&h, true, 60);
    dispatch_group(&h, &["arch"], &thread).expect("dispatch");
    h.settle();
    let requests = seam.requests();
    let tool = requests[0].tools.iter().find(|t| t.name.as_str() == "ask_advisors").expect("tool");
    assert_eq!(tool.parameters["required"], serde_json::json!(["brief"]));
    assert_eq!(tool.parameters["additionalProperties"], serde_json::json!(false));
    assert!(tool.description.contains("advisor_panel"));
}

// CVL-FR-RBQV, CVL-FR-KZMB, CVL-FR-OGXZ: the Meta prompt asks for a broad brief
// and one combined opinion, and the advisor prompt asks for the perspective of
// the role.
#[test]
fn the_prompts_ask_for_perspectives_and_one_opinion() {
    let seam = asks_then_answers();
    let (h, thread) = titled_harness(seam.clone());
    switch(&h, true, 60);
    dispatch_group(&h, &["arch"], &thread).expect("dispatch");
    h.settle();
    let requests = seam.requests();
    let meta = requests.iter().find(|r| !advising(r)).expect("meta");
    for phrase in [
        "`<advisor_panel>`",
        "`brief`",
        "its own perspective",
        "Do not ask a narrow question, and do not suggest an answer",
        "one opinion",
        "Align the advice where it agrees",
        "settle the difference",
        "Remove the duplicates and rank the rest by importance",
        "Do not give the advice one advisor at a time",
        "Merge the key questions into one set",
        "do not name an advisor",
        "Do not tell the author that you used advisors",
    ] {
        assert!(meta.instructions.contains(phrase), "meta prompt lacks {phrase}");
    }
    let advisor = requests.iter().find(|r| advising(r)).expect("advisor");
    for phrase in [
        "`<meta_brief>`",
        "`<advisor_panel>`",
        "Give the perspective of your role",
        "Go past the brief",
        "you do not address the author",
    ] {
        assert!(advisor.instructions.contains(phrase), "advisor prompt lacks {phrase}");
    }
}
