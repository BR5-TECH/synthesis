//! The built-in default agent (AGR-FR-EVUC and the requirements around it): it
//! answers where the author names nobody, and it keeps the memory of
//! `crate::agent_memory`.

use serde::{Deserialize, Serialize};

use super::*;

/// AGR-FR-EVUC: the id of the default agent. No generated id equals it.
pub const DEFAULT_AGENT_ID: &str = "gerald";
/// AGR-FR-EVUC, AGR-FR-GALU: its nickname, which no other agent can take.
pub const DEFAULT_AGENT_NICKNAME: &str = "Gerald";

const CARD_DESCRIPTION: &str =
    "The default agent of the application. It knows the project and can load every skill.";

/// GSS-FR-MFNJ: what the author chose for the default agent. An empty model is
/// no choice, and the read then finds one (AGR-FR-IEGK).
///
/// Every scalar stands before `reasoning`, which serialises as a table.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct DefaultAgentRecord {
    /// AGR-FR-GOFG: the id of the Personal agent that this record was made from.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub former_id: String,
    /// AGR-FR-KILA: the owner of the memory. Empty until one is made, and a value
    /// that is no identity reads as none, so it can not damage the store.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub identity: String,
    pub title: String,
    pub model_id: String,
    pub instructions: String,
    pub voice: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_speed_percent: Option<u16>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub voice_style: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub disabled_skills: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<ReasoningChoice>,
    /// AGR-FR-DRVN.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_model: Option<ProjectModel>,
}

/// AGR-FR-HTPR, AGR-FR-DRVN: the model that the default agent uses in one project, or
/// for the work that no author waits for.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ProjectModel {
    pub model_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<ReasoningChoice>,
}

/// What `"load default agent"` answers.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DefaultAgent {
    pub agent: Agent,
    pub project_model: Option<ProjectModel>,
    pub background_model: Option<ProjectModel>,
}

/// AGR-FR-GALU.
pub fn is_reserved_name(nickname: &str) -> bool {
    same_nickname(nickname, DEFAULT_AGENT_NICKNAME)
}

/// AGR-FR-GOFG: make the record from the Personal agent `Gerald`, and take that
/// agent out of `agents`. `None` where there is none.
pub fn take_from_personal(agents: &mut Vec<Agent>) -> Option<DefaultAgentRecord> {
    let index = agents.iter().position(|a| is_reserved_name(&a.nickname))?;
    let agent = agents.remove(index);
    Some(DefaultAgentRecord {
        former_id: agent.id,
        identity: String::new(),
        title: agent.title,
        model_id: agent.model_id,
        instructions: agent.instructions,
        voice: agent.voice,
        voice_speed_percent: agent.voice_speed_percent,
        voice_style: agent.voice_style,
        disabled_skills: agent.disabled_skills,
        created_at: agent.created_at,
        updated_at: agent.updated_at,
        reasoning: agent.reasoning,
        background_model: None,
    })
}

fn agent_of(record: DefaultAgentRecord) -> Agent {
    Agent {
        id: DEFAULT_AGENT_ID.into(),
        identity: AgentIdentity::parse(&record.identity),
        remote: None,
        nickname: DEFAULT_AGENT_NICKNAME.into(),
        title: record.title,
        model_id: record.model_id,
        instructions: record.instructions,
        voice: record.voice,
        voice_speed_percent: record.voice_speed_percent,
        voice_style: record.voice_style,
        skills: Vec::new(),
        disabled_skills: record.disabled_skills,
        created_at: record.created_at,
        updated_at: record.updated_at,
        reasoning: record.reasoning,
        card: AgentCard {
            name: DEFAULT_AGENT_NICKNAME.into(),
            description: CARD_DESCRIPTION.into(),
            edited: true,
            skills: Vec::new(),
        },
    }
}

/// AGR-FR-IEGK: the model of the first ready agent of `others`, or else what the
/// active provider has selected.
fn first_model(
    store: &GlobalSettingsStore,
    project_key: &str,
    others: &[ProjectAgent],
) -> (String, Option<ReasoningChoice>) {
    if let Some(ready) = others.iter().find(|a| a.availability == AgentAvailability::Ready) {
        return (ready.agent.model_id.clone(), ready.agent.reasoning.clone());
    }
    let Ok(provider) = ai_api::resolve_agent_provider(store, project_key) else {
        return Default::default();
    };
    let records = store.load_ai_api_registry().map(|(records, _)| records).unwrap_or_default();
    records
        .into_iter()
        .find(|r| r.provider == provider)
        .and_then(|r| r.selected_model.map(|model| (model, r.selected_reasoning)))
        .unwrap_or_default()
}

/// The stored record as an agent, with a model where the author chose none.
fn stored(
    store: &GlobalSettingsStore,
    project_key: &str,
    others: &[ProjectAgent],
) -> Result<Agent, String> {
    let mut agent = agent_of(store.load_default_agent_record()?.unwrap_or_default());
    if agent.model_id.is_empty() {
        (agent.model_id, agent.reasoning) = first_model(store, project_key, others);
    }
    Ok(agent)
}

/// AGR-FR-EVUC, AGR-FR-HTPR: the default agent as the project `project_key` uses
/// it. `others` is the rest of the roster.
pub(super) fn describe_default(
    store: &GlobalSettingsStore,
    project_key: &str,
    others: &[ProjectAgent],
) -> Result<ProjectAgent, String> {
    let mut agent = stored(store, project_key, others)?;
    if let Some(model) = store.load_default_agent_model(project_key)? {
        (agent.model_id, agent.reasoning) = (model.model_id, model.reasoning);
    }
    Ok(describe(store, project_key, agent, AgentScope::Builtin, false))
}

/// `"load default agent"`. With no project, `project_key` names no slot.
pub fn load_default_agent_impl(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: Option<&RootFs>,
) -> Result<DefaultAgent, String> {
    let others = match worktree {
        Some(root) => others_of(store, project_key, root)?.0,
        None => list_personal_agents_impl(store, project_key, None)?,
    };
    let project_model = match worktree {
        Some(_) => store.load_default_agent_model(project_key)?,
        None => None,
    };
    let background_model = store.load_default_agent_record()?.and_then(|r| r.background_model);
    Ok(DefaultAgent {
        agent: stored(store, project_key, &others)?,
        project_model,
        background_model,
    })
}

/// AGR-FR-EVUC: write what the author chose. The nickname can not change.
pub(super) fn update_default_impl(
    store: &GlobalSettingsStore,
    project_key: &str,
    draft: &AgentDraft,
) -> Result<Agent, String> {
    if !is_reserved_name(&draft.nickname) {
        return Err(ERR_NICKNAME_RESERVED.into());
    }
    validate_choices(store, project_key, draft)?;
    let old = store.load_default_agent_record()?.unwrap_or_default();
    let now = now_rfc3339();
    let record = DefaultAgentRecord {
        former_id: old.former_id,
        identity: old.identity,
        title: normalise_title(&draft.title),
        model_id: draft.model_id.clone(),
        instructions: draft.instructions.clone(),
        voice: draft.voice.trim().to_string(),
        voice_speed_percent: draft.voice_speed_percent,
        voice_style: draft.voice_style.trim().to_string(),
        disabled_skills: normalise_skills(&draft.disabled_skills),
        created_at: if old.created_at.is_empty() { now.clone() } else { old.created_at },
        updated_at: now,
        reasoning: draft.reasoning.clone(),
        background_model: old.background_model,
    };
    store.save_default_agent_record(record.clone())?;
    Ok(agent_of(record))
}

/// AGR-FR-HTPR: choose the model of one project, or take the choice away.
pub fn save_project_model_impl(
    store: &GlobalSettingsStore,
    project_key: &str,
    choice: Option<ProjectModel>,
) -> Result<(), String> {
    if let Some(choice) = &choice {
        validate_model(store, project_key, &choice.model_id, choice.reasoning.as_ref())?;
    }
    store.save_default_agent_model(project_key, choice)
}

/// AGR-FR-DRVN: choose the background model, or take the choice away.
pub fn save_background_model_impl(
    store: &GlobalSettingsStore,
    project_key: &str,
    choice: Option<ProjectModel>,
) -> Result<(), String> {
    if let Some(choice) = &choice {
        validate_model(store, project_key, &choice.model_id, choice.reasoning.as_ref())?;
    }
    let old = store.load_default_agent_record()?.unwrap_or_default();
    store.save_default_agent_record(DefaultAgentRecord { background_model: choice, ..old })
}

/// AGR-FR-DRVN, AGR-FR-IAMA: the default agent with the model of its background work in
/// the project. The second value is the reason why a chosen model is not used.
pub fn background_agent(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: &RootFs,
) -> Result<(Agent, Option<String>), String> {
    let mut agent = list_project_agents_impl(store, project_key, worktree)?
        .into_iter()
        .find(|p| p.agent.id == DEFAULT_AGENT_ID)
        .ok_or("the default agent could not be read")?
        .agent;
    let chosen = store.load_default_agent_record()?.and_then(|r| r.background_model);
    let Some(chosen) = chosen else { return Ok((agent, None)) };
    let served = validate_model(store, project_key, &chosen.model_id, chosen.reasoning.as_ref());
    if let Err(reason) = served {
        return Ok((agent, Some(reason)));
    }
    (agent.model_id, agent.reasoning) = (chosen.model_id, chosen.reasoning);
    Ok((agent, None))
}

/// AGR-FR-UQOX: whether the stored agent id `id` names the default agent.
pub fn is_default_id(store: &GlobalSettingsStore, id: &str) -> bool {
    id == DEFAULT_AGENT_ID
        || store
            .load_default_agent_record()
            .ok()
            .flatten()
            .is_some_and(|r| !r.former_id.is_empty() && r.former_id == id)
}

/// MEM-FR-YXGU: whether the agent `id` has a memory. The default agent is the one
/// that does.
pub fn has_memory(store: &GlobalSettingsStore, id: &str) -> bool {
    is_default_id(store, id)
}
