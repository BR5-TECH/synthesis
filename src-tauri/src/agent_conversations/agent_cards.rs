//! The generation of an agent card (AGR-FR-CMVS): one model call with no tools
//! from the nickname, the title, and the instructions of a persona.

use super::*;
use crate::agents::{card, Agent, AgentCard, AgentScope};
use crate::project_scope::events::EmitToProject;
use crate::project_scope::ProjectStores;

/// AGR-FR-CMVS: the prompt of the card call, compiled into the binary.
pub const AGENT_CARD_PROMPT_TEMPLATE: &str =
    include_str!("../../../resources/prompts/agent-card.md");

/// AGR-FR-CMVS: the limit of the card call.
const CARD_LIMIT: Duration = Duration::from_secs(60);

/// AGR-FR-NBRZ: a generation that the author asked for and that gave no card.
pub const ERR_CARD_GENERATION_FAILED: &str = "card_generation_failed";

/// AGR-FR-CMVS: the card of `agent`, written by its model. Every failure is one
/// typed refusal, and no card text or instructions reach a log (AGR-FR-EOQM).
fn generate_card<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
    worktree: Option<&crate::fs::RootFs>,
    agent: &Agent,
) -> Result<AgentCard, &'static str> {
    use tauri::Manager;
    let store = app.state::<GlobalSettingsStore>();
    let ai = app.state::<AiApiIntegrations>();
    let turns = app.project_store::<TurnRegistry>();
    let fail = |reason: &'static str| {
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "agent card generation failed",
            log_fields! { "agentId" => &agent.id, "reason" => reason },
        );
        reason
    };
    let provider = ai_api::resolve_agent_provider(&store, project_key)
        .map_err(|_| fail("provider_unconfigured"))?;
    let endpoint = ai_api::resolve_ai_api_endpoint(
        &store,
        &ai,
        worktree,
        &provider,
        &agent.model_id,
        agent.reasoning.clone(),
    )
    .map_err(|_| fail("provider_unconfigured"))?;
    let persona = format!(
        "nickname: {}\ntitle: {}\ninstructions:\n{}",
        agent.nickname, agent.title, agent.instructions
    );
    let request = AgentRequest {
        instructions: crate::prompts::instruction_text(AGENT_CARD_PROMPT_TEMPLATE),
        input: vec![section("persona", Vec::new(), persona)],
        one_off: true,
        ..Default::default()
    };
    let started = std::time::Instant::now();
    let reply = turns
        .seam
        .complete(&request, &[], &endpoint, CARD_LIMIT)
        .map_err(|failure| fail(failure.class))?;
    if reply.refused {
        return Err(fail("refused"));
    }
    let generated =
        card::from_reply(&agent.nickname, &reply.text).ok_or_else(|| fail("unreadable_reply"))?;
    logging::log_info(
        app,
        turns.buffer(),
        &[Domain::Ai, Domain::Remote],
        "agent card generated",
        log_fields! {
            "agentId" => &agent.id,
            "provider" => &provider,
            "model" => &agent.model_id,
            "skills" => generated.skills.len(),
            "durationMs" => started.elapsed().as_millis() as u64,
        },
    );
    Ok(generated)
}

/// AGR-FR-WDMA, AGR-FR-ZHKP: generate the card of `agent` and store it where the
/// persona is still the one analysed. Runs on the calling thread.
pub(crate) fn generate_and_store_card<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
    worktree: Option<&crate::fs::RootFs>,
    scope: AgentScope,
    agent: &Agent,
) {
    use tauri::Manager;
    let analysed = agents::card_inputs(agent);
    let Ok(generated) = generate_card(app, project_key, worktree, agent) else { return };
    let store = app.state::<GlobalSettingsStore>();
    match agents::apply_generated_card(
        &store,
        worktree,
        scope,
        &agent.id,
        generated,
        Some(&analysed),
    ) {
        Ok(Some(_)) => {
            let _ = app.emit_project(agents::AGENTS_CHANGED, ());
        }
        Ok(None) => {}
        Err(_) => {
            let turns = app.project_store::<TurnRegistry>();
            logging::log_warn(
                app,
                turns.buffer(),
                &[Domain::Ai, Domain::Backend],
                "agent card could not be stored",
                log_fields! { "agentId" => &agent.id },
            );
        }
    }
}

/// AGR-FR-TQGE: [`generate_and_store_card`] on a thread of its own, so the save
/// does not wait.
pub(crate) fn generate_card_in_background<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    project_key: String,
    worktree: Option<crate::fs::RootFs>,
    scope: AgentScope,
    agent: Agent,
) {
    crate::project_scope::context::thread_spawn(move || {
        generate_and_store_card(&app, &project_key, worktree.as_ref(), scope, &agent);
    });
}

/// AGR-FR-NBRZ: generate a card now and store it over any card.
pub(crate) fn regenerate_card<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
    worktree: Option<&crate::fs::RootFs>,
    scope: AgentScope,
    id: &str,
) -> Result<Agent, String> {
    use tauri::Manager;
    let store = app.state::<GlobalSettingsStore>();
    let agent = agents::find_in_scope(&store, worktree, scope, id)?;
    let generated = generate_card(app, project_key, worktree, &agent)
        .map_err(|_| ERR_CARD_GENERATION_FAILED.to_string())?;
    agents::apply_generated_card(&store, worktree, scope, id, generated, None)?
        .ok_or_else(|| ERR_CARD_GENERATION_FAILED.to_string())
}
