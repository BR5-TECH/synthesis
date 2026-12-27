//! The default agent (AGR-FR-EVUC to AGR-FR-RUPU).

use super::default_agent::*;
use super::tests::{draft, store, with_openrouter};
use super::*;
use crate::skills::{Ecosystem, SkillDescriptor, SkillFilter};

fn worktree() -> (tempfile::TempDir, RootFs) {
    let dir = tempfile::tempdir().unwrap();
    let root = RootFs::for_root(dir.path());
    (dir, root)
}

fn first(store: &GlobalSettingsStore, root: &RootFs) -> ProjectAgent {
    list_project_agents_impl(store, "proj", root).unwrap().remove(0)
}

// AGR-FR-EVUC, AGR-FR-13: the roster always starts with the default agent, and
// no command creates or deletes it.
#[test]
fn the_default_agent_is_always_the_first_of_the_roster() {
    let store = store();
    let (_dir, root) = worktree();
    let gerald = first(&store, &root);
    assert_eq!((gerald.agent.id.as_str(), gerald.agent.nickname.as_str()), ("gerald", "Gerald"));
    assert_eq!(gerald.scope, AgentScope::Builtin);
    assert_eq!(gerald.availability, AgentAvailability::ProviderUnconfigured);
    with_openrouter(&store);
    assert_eq!(first(&store, &root).availability, AgentAvailability::ModelUnavailable);
    create_agent_impl(&store, "proj", None, AgentScope::Personal, &draft("arch")).unwrap();
    assert_eq!(first(&store, &root).agent.nickname, "Gerald");
    let refused = Err(ERR_AGENT_IS_BUILTIN.to_string());
    let builtin = AgentScope::Builtin;
    assert_eq!(create_agent_impl(&store, "proj", None, builtin, &draft("x")), refused);
    assert!(delete_agent_impl(&store, "proj", None, builtin, "gerald").is_err());
}

// AGR-FR-IEGK: with no model of its own, the default agent uses the one of the
// first ready agent, and else the selection of the provider.
#[test]
fn a_default_agent_with_no_model_finds_one() {
    let store = store();
    with_openrouter(&store);
    let (_dir, root) = worktree();
    let (mut records, active) = store.load_ai_api_registry().unwrap();
    records[0].selected_model = Some("m".into());
    store.save_ai_api_registry(records.clone(), active.clone()).unwrap();
    assert_eq!(first(&store, &root).agent.model_id, "m");
    records[0].selected_model = None;
    store.save_ai_api_registry(records, active).unwrap();
    let mut other = draft("arch");
    other.reasoning = Some(ReasoningChoice::Effort { effort: "high".into() });
    create_agent_impl(&store, "proj", None, AgentScope::Personal, &other).unwrap();
    let gerald = first(&store, &root);
    assert_eq!((gerald.agent.model_id, gerald.agent.reasoning), ("m".into(), other.reasoning));
    assert_eq!(gerald.availability, AgentAvailability::Ready);
}

// AGR-FR-EVUC, AGR-FR-GALU: an update keeps the id and the nickname, and no
// other agent takes the nickname in any case.
#[test]
fn the_nickname_belongs_to_the_default_agent() {
    let store = store();
    with_openrouter(&store);
    let (_dir, root) = worktree();
    let update = |nickname: &str| {
        let mut draft = draft(nickname);
        draft.instructions = "Use short sentences.".into();
        update_agent_impl(&store, "proj", None, AgentScope::Builtin, "gerald", &draft)
    };
    assert_eq!(update("Otto").unwrap_err(), ERR_NICKNAME_RESERVED);
    let saved = update("Gerald").unwrap();
    assert_eq!(
        (saved.id.as_str(), saved.instructions.as_str()),
        ("gerald", "Use short sentences.")
    );
    assert_eq!(first(&store, &root).agent.instructions, "Use short sentences.");
    for scope in [AgentScope::Personal, AgentScope::Project] {
        let refused = create_agent_impl(&store, "proj", Some(&root), scope, &draft("gerald"));
        assert_eq!(refused.unwrap_err(), ERR_NICKNAME_RESERVED, "{scope:?}");
    }
    // A file of the project does not replace it either.
    let file = root.path().join(".synthesis/agents/one.toml");
    root.write_text_atomic(&file, "nickname = \"GERALD\"\nmodelId = \"m\"\n").unwrap();
    let roster = list_project_agents_impl(&store, "proj", &root).unwrap();
    assert_eq!(roster[1].availability, AgentAvailability::Shadowed);
    assert_eq!(resolve_project_agent(&store, "proj", &root, "gerald").unwrap().id, "gerald");
}

// AGR-FR-GOFG, AGR-FR-UQOX, GSS-FR-MFNJ: the Personal agent `Gerald` of an
// earlier build becomes the default agent one time, when the store loads.
#[test]
fn a_personal_gerald_becomes_the_default_agent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("synthesis.toml");
    let text = r#"
[[agents]]
id = "a1"
nickname = "Gerald"
title = "Software Architect"
modelId = "m"
instructions = "Find the gaps."
[agents.reasoning]
kind = "effort"
effort = "high"

[[agents]]
id = "a2"
nickname = "Helga"
modelId = "m"
"#;
    crate::fs::RootFs::for_root(dir.path()).write_text_atomic(&path, text).unwrap();
    for _ in 0..2 {
        let store = GlobalSettingsStore::with_path(path.clone());
        let left: Vec<String> =
            load_personal(&store).unwrap().into_iter().map(|a| a.nickname).collect();
        assert_eq!(left, ["Helga"]);
        let gerald = load_default_agent_impl(&store, "", None).unwrap().agent;
        assert_eq!(gerald.id, "gerald");
        assert_eq!((gerald.title.as_str(), gerald.model_id.as_str()), ("Software Architect", "m"));
        assert_eq!(gerald.instructions, "Find the gaps.");
        assert_eq!(gerald.reasoning, Some(ReasoningChoice::Effort { effort: "high".into() }));
        for (id, expected) in [("a1", true), ("gerald", true), ("a2", false), ("", false)] {
            assert_eq!(is_default_id(&store, id), expected, "{id}");
        }
    }
}

// AGR-FR-HTPR, GSS-FR-VQCW: a project can choose another model, and the choice
// is checked, is of that project alone, and goes with a null choice.
#[test]
fn a_project_chooses_its_own_model() {
    let store = store();
    with_openrouter(&store);
    let (_dir, root) = worktree();
    update_agent_impl(&store, "proj", None, AgentScope::Builtin, "gerald", &draft("Gerald"))
        .unwrap();
    let choice = |model: &str| {
        let reasoning = Some(ReasoningChoice::Effort { effort: "low".into() });
        Some(ProjectModel { model_id: model.into(), reasoning })
    };
    let refused = save_project_model_impl(&store, "proj", choice("gone"));
    assert_eq!(refused.unwrap_err(), ai_api::ERR_UNKNOWN_MODEL);
    save_project_model_impl(&store, "proj", choice("m")).unwrap();
    assert_eq!(first(&store, &root).agent.reasoning, choice("m").unwrap().reasoning);
    let elsewhere = list_project_agents_impl(&store, "other", &root).unwrap();
    assert_eq!(elsewhere[0].agent.reasoning, None);
    let loaded = load_default_agent_impl(&store, "proj", Some(&root)).unwrap();
    assert_eq!((loaded.agent.reasoning, loaded.project_model), (None, choice("m")));
    save_project_model_impl(&store, "proj", None).unwrap();
    assert_eq!(first(&store, &root).agent.reasoning, None);
}

// AGR-FR-KILA, GSS-FR-MFNJ: an edit of the default agent keeps its identity, and no
// other agent has one.
#[test]
fn an_edit_keeps_the_identity_of_the_default_agent() {
    let store = store();
    with_openrouter(&store);
    let identity = AgentIdentity::random();
    store.save_default_agent_identity(&identity).unwrap();
    let builtin = AgentScope::Builtin;
    let saved =
        update_agent_impl(&store, "proj", None, builtin, "gerald", &draft("Gerald")).unwrap();
    assert_eq!(saved.identity.as_ref(), Some(&identity));
    let personal = AgentScope::Personal;
    let other = create_agent_impl(&store, "proj", None, personal, &draft("Helga")).unwrap();
    assert_eq!(other.identity, None);
    assert_eq!(store.load_default_agent_identity().unwrap(), Some(identity));
}

// AGR-FR-RUPU, DSL-FR-VJZD: the default agent has each skill that it does not
// turn off, a project skill included.
#[test]
fn the_default_agent_has_every_skill_it_does_not_turn_off() {
    let skill = |ecosystem, path: &str| SkillDescriptor {
        path: path.into(),
        ecosystem,
        folder_name: "x".into(),
        name: "x".into(),
        description: "x".into(),
        shadowed_paths: Vec::new(),
        surface: None,
    };
    let gerald = Agent {
        id: DEFAULT_AGENT_ID.into(),
        disabled_skills: vec![".claude/skills/off/SKILL.md".into()],
        ..Agent::default()
    };
    let filter = SkillFilter::of(&gerald);
    let other = SkillFilter::of(&Agent { id: "a1".into(), ..gerald });
    for (ecosystem, path, default, another) in [
        (Ecosystem::Builtin, "builtin:mermaid/SKILL.md", true, true),
        (Ecosystem::Synthesis, ".synthesis/skills/on/SKILL.md", true, true),
        (Ecosystem::Claude, ".claude/skills/on/SKILL.md", true, false),
        (Ecosystem::Claude, ".claude/skills/off/SKILL.md", false, false),
    ] {
        let skill = skill(ecosystem, path);
        assert_eq!((filter.admits(&skill), other.admits(&skill)), (default, another), "{path}");
    }
}

// AGR-FR-DRVN, AGR-FR-IAMA, GSS-FR-MFNJ: the background model is one choice for each
// project, an edit of the agent keeps it, and a provider that does not serve it leaves
// the model of the agent with a reason.
#[test]
fn the_background_model_is_used_where_the_provider_serves_it() {
    let store = store();
    let (_dir, root) = worktree();
    with_openrouter(&store);
    let effort = |effort: &str| Some(ReasoningChoice::Effort { effort: effort.into() });
    let builtin = AgentScope::Builtin;
    let mut own = draft("Gerald");
    own.reasoning = effort("high");
    update_agent_impl(&store, "proj", None, builtin, "gerald", &own).unwrap();
    let used = |key: &str| {
        let (agent, reason) = background_agent(&store, key, &root).unwrap();
        (agent.reasoning, reason)
    };
    assert_eq!(used("proj"), (effort("high"), None), "no choice");
    let choice =
        |model: &str| Some(ProjectModel { model_id: model.into(), reasoning: effort("low") });
    let refused = save_background_model_impl(&store, "proj", choice("gone"));
    assert_eq!(refused.unwrap_err(), ai_api::ERR_UNKNOWN_MODEL);
    save_background_model_impl(&store, "proj", choice("m")).unwrap();
    update_agent_impl(&store, "proj", None, builtin, "gerald", &own).unwrap();
    assert_eq!(used("proj"), (effort("low"), None));
    assert_eq!(used("other"), (effort("low"), None));
    let loaded = load_default_agent_impl(&store, "proj", Some(&root)).unwrap();
    assert_eq!((loaded.agent.reasoning, loaded.background_model), (effort("high"), choice("m")));
    let gone = DefaultAgentRecord {
        background_model: choice("gone"),
        ..store.load_default_agent_record().unwrap().unwrap()
    };
    store.save_default_agent_record(gone).unwrap();
    assert_eq!(used("proj"), (effort("high"), Some(ai_api::ERR_UNKNOWN_MODEL.to_string())));
    save_background_model_impl(&store, "proj", None).unwrap();
    assert_eq!(used("proj").0, effort("high"));
}
