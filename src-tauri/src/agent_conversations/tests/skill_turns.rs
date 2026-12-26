//! Skills in a conversational turn: the agent's filter (CVL-FR-VZZR) and the
//! index of the skills (CVL-FR-USRS).

use super::*;

// CVL-FR-VZZR: a Personal agent's turn reaches the built-in skills and no
// project skill, and its tool definitions are byte-identical to those of a
// Project agent that selects the project skill (CVL-FR-08).
#[test]
fn a_turn_answers_skills_through_its_agents_filter_and_keeps_its_definitions() {
    let script = || {
        vec![
            Ok(ScriptedReply::calls("list_skills", serde_json::json!({}))
                .and_calls("load_skill", serde_json::json!({ "name": "analyst" }))),
            Ok(ScriptedReply::answer("Done.")),
        ]
    };
    let seed = |h: &Harness| {
        crate::tools::tests::write_skill(
            h.root().path(),
            ".claude/skills",
            "analyst",
            "name: analyst\ndescription: Author specifications for this project.",
            "Follow the analyst procedure.",
        );
    };

    let personal = Harness::scripted(script());
    seed(&personal);
    personal.mount();
    personal.create_agent("arch", "");
    let (terminal, _) = run_one(&personal, "arch");
    assert_eq!(terminal.state, AgentTurnState::Delivered);
    let results = tool_results(&personal.seam.exchanges()[1]);
    assert!(results[0].contains("\"builtin\"") && results[0].contains("mermaid"), "{}", results[0]);
    assert!(!results[0].contains("analyst"), "a Personal agent lists no project skill");
    let index = |h: &Harness| {
        let input = h.seam.requests()[0].0.input.clone();
        // CVL-FR-USRS: after the material, before the history.
        let tags = tags_of(&input);
        assert_eq!(tags[..3], [TAG_ARTIFACT, "available_skills", TAG_DISCUSSION_HISTORY]);
        input[1].body.clone()
    };
    assert!(index(&personal).contains("\n- mermaid ("), "{}", index(&personal));
    assert!(!index(&personal).contains("analyst"));
    assert!(results[1].contains("No skill by that name"), "and loads none: {}", results[1]);

    let project = Harness::scripted(script());
    seed(&project);
    project.mount();
    project.create_project_agent_with_skills("arch", "", &[".claude/skills/analyst/SKILL.md"]);
    let (terminal, _) = run_one(&project, "arch");
    assert_eq!(terminal.state, AgentTurnState::Delivered);
    let results = tool_results(&project.seam.exchanges()[1]);
    assert!(results[0].contains("analyst") && results[0].contains("mermaid"));
    assert!(results[1].contains("Follow the analyst procedure."));
    let line =
        "- analyst (.claude/skills/analyst/SKILL.md): Author specifications for this project.";
    assert!(index(&project).contains(line), "{}", index(&project));

    let definitions = |h: &Harness| -> Vec<String> {
        h.seam.requests()[0].0.tools.iter().map(|t| serde_json::to_string(t).unwrap()).collect()
    };
    assert_eq!(definitions(&personal), definitions(&project), "CVL-FR-08: the same definitions");
}

// CVL-FR-VZZR, AGR-FR-HMVQ: a turn reaches every synthesis skill its agent
// does not turn off. A Personal agent reaches them too, and an opt-out removes
// that one skill from the list and from `load_skill`.
#[test]
fn a_turn_reaches_the_synthesis_skills_its_agent_does_not_turn_off() {
    let script = || {
        vec![
            Ok(ScriptedReply::calls("list_skills", serde_json::json!({}))
                .and_calls("load_skill", serde_json::json!({ "name": "glossary" }))),
            Ok(ScriptedReply::answer("Done.")),
        ]
    };
    let seed = |h: &Harness| {
        for (name, body) in [("glossary", "Use the glossary."), ("style", "Use the style.")] {
            crate::tools::tests::write_skill(
                h.root().path(),
                ".synthesis/skills",
                name,
                &format!("name: {name}\ndescription: The house {name} of this project."),
                body,
            );
        }
    };

    let open = Harness::scripted(script());
    seed(&open);
    open.mount();
    open.create_agent("arch", "");
    let (terminal, _) = run_one(&open, "arch");
    assert_eq!(terminal.state, AgentTurnState::Delivered);
    let results = tool_results(&open.seam.exchanges()[1]);
    assert!(results[0].contains("\"synthesis\"") && results[0].contains("glossary"));
    assert!(results[1].contains("Use the glossary."), "{}", results[1]);

    let off = Harness::scripted(script());
    seed(&off);
    off.mount();
    agents::create_agent_impl(
        &off.store(),
        "",
        None,
        agents::AgentScope::Personal,
        &AgentDraft {
            nickname: "arch".into(),
            model_id: "m".into(),
            disabled_skills: vec![".synthesis/skills/glossary/SKILL.md".into()],
            reasoning: Some(ReasoningChoice::Effort { effort: "high".into() }),
            ..AgentDraft::default()
        },
    )
    .expect("agent");
    let (terminal, _) = run_one(&off, "arch");
    assert_eq!(terminal.state, AgentTurnState::Delivered);
    let results = tool_results(&off.seam.exchanges()[1]);
    assert!(!results[0].contains("glossary"), "the opt-out removes it: {}", results[0]);
    assert!(results[0].contains("style"), "and only it");
    assert!(results[1].contains("No skill by that name"), "{}", results[1]);
}

// LSK-FR-14, LSK-FR-WJFE, CVL-FR-UOKM, CVL-FR-XMGI, CVL-FR-ZJLK: in a window
// where the result bound bites, the instructions of a skill reach the model
// whole, and a large file of the skill is cut at the bound with the cut line.
#[test]
fn a_small_window_keeps_skill_instructions_whole_and_cuts_a_skill_file() {
    const WINDOW: u64 = 200_000;
    let h = Harness::scripted(vec![
        Ok(ScriptedReply::calls("load_skill", serde_json::json!({ "name": "analyst" })).and_calls(
            "load_skill",
            serde_json::json!({ "name": "analyst", "file": "references/x.md" }),
        )),
        // The instructions take the next call over the compaction mark, so the
        // discussion history of the thread is compacted first (CVL-FR-LCXM).
        Ok(ScriptedReply::unspoken("SUMMARY-OF-OLDER-HISTORY")),
        Ok(ScriptedReply::answer("Done.")),
    ]);
    // About 175,000 tokens: above the room of the result, below the window.
    let instructions = format!("STEPS-HEAD{}STEPS-TAIL", "i".repeat(700_000));
    crate::tools::tests::write_skill(
        h.root().path(),
        ".claude/skills",
        "analyst",
        "name: analyst\ndescription: Author specifications for this project.",
        &instructions,
    );
    let reference = format!("FILE-HEAD{}FILE-TAIL", "f".repeat(40_000));
    let references = h.root().path().join(".claude/skills/analyst/references");
    std::fs::create_dir_all(&references).expect("the references folder");
    std::fs::write(references.join("x.md"), &reference).expect("the reference file");
    h.mount();
    h.seed_second_provider("custom");
    let mut records = h.store().load_ai_api_registry().unwrap().0;
    let custom = records.iter_mut().find(|r| r.provider == "custom").unwrap();
    custom.models =
        vec![ModelOption { detected_context_size: Some(WINDOW), ..ModelOption::new("m", "m") }];
    h.store().save_ai_api_registry(records, Some("custom".into())).unwrap();
    agents::create_agent_impl(
        &h.store(),
        "",
        Some(&crate::fs::RootFs::for_root(h.root().path())),
        agents::AgentScope::Project,
        &AgentDraft {
            nickname: "arch".into(),
            model_id: "m".into(),
            skills: vec![".claude/skills/analyst/SKILL.md".into()],
            reasoning: None,
            ..AgentDraft::default()
        },
    )
    .expect("project agent");

    let (terminal, _) = run_one(&h, "arch");
    assert_eq!(terminal.state, AgentTurnState::Delivered, "{:?}", terminal.failure);
    assert_eq!(h.seam.call_count(), 3, "the first call, the compaction call, the next call");
    let exchange = h.seam.exchanges()[2].clone();
    let request = h.seam.requests()[2].0.clone();
    let results = tool_results(&exchange);
    assert_eq!(results.len(), 2);

    // The instructions met a room smaller than themselves, and stand whole.
    // The request of the next call is the compacted one, which is smaller than
    // the one the results met, so the room found here is not below theirs.
    let before = &exchange[..exchange.len() - 2];
    let estimate = crate::agent_conversations::compaction::estimate_input_tokens(&request, before);
    let room = crate::agent_conversations::result_cap::result_bound(WINDOW, estimate);
    assert!(instructions.len() > room, "the bound bites: room {room}");
    assert!(results[0].contains(&instructions), "the instructions are whole");

    // The file is cut, and ends with the line that names its whole size.
    let line = format!(" of {} characters.]", reference.chars().count());
    assert!(results[1].starts_with("FILE-HEAD"));
    assert!(!results[1].contains("FILE-TAIL"), "the file is cut");
    assert!(results[1].contains("\n\n[The result was cut at "));
    assert!(results[1].ends_with(&line), "the file ends with the cut line");
    let cuts: Vec<LogRecord> = all_records()
        .into_iter()
        .filter(|r| {
            r.message == "agent tool result cut to the result bound"
                && field(r, "turnId") == terminal.id
        })
        .collect();
    assert_eq!(cuts.len(), 1, "one cut, of the file");
    assert_eq!(require(&cuts[0], "tool"), "load_skill");
}
