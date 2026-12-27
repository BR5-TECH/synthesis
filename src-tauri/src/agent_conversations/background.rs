//! One call of the default agent's background model (AGR-FR-DRVN, AGR-FR-IAMA), for the
//! work that no author waits for. It has no tool, no conversation, and no turn.

use super::*;
use crate::project::OpenProject;
use crate::project_scope::ProjectStores;

/// What one call asks.
pub(crate) struct BackgroundCall<'a> {
    /// The text of the prompt, compiled into the binary.
    pub prompt: &'a str,
    pub input: Vec<InputSection>,
    pub limit: Duration,
    /// SPL-FR-QAOP: the Factory discussion that the call counts for.
    pub spent_on: Option<&'a str>,
}

/// The default agent with its background model here, and how to reach the model.
pub(super) struct BackgroundModel {
    pub agent: Agent,
    pub endpoint: AiApiCall,
}

pub(super) fn background_model<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<BackgroundModel, String> {
    use tauri::Manager;
    let store = app.state::<GlobalSettingsStore>();
    let ai = app.state::<AiApiIntegrations>();
    let project = app.open_project_state().ok_or("no project is open")?;
    let key = project.anchor().ok_or("no project is open")?;
    let worktree = project.require_root()?;
    let (agent, not_used) = agents::default_agent::background_agent(&store, &key, &worktree)?;
    if let Some(reason) = not_used {
        logging::log_info(
            app,
            app.project_store::<TurnRegistry>().buffer(),
            &[Domain::Ai],
            "the background model is not served here, so the model of the agent is used",
            log_fields! { "reason" => reason },
        );
    }
    let provider = ai_api::resolve_agent_provider(&store, &key)?;
    let endpoint = ai_api::resolve_ai_api_endpoint(
        &store,
        &ai,
        Some(&worktree),
        &provider,
        &agent.model_id,
        agent.reasoning.clone(),
    )?;
    Ok(BackgroundModel { agent, endpoint })
}

/// Make the call and give its text. The error is a class of failure and no text of the
/// provider.
pub(crate) fn ask_background<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    call: BackgroundCall<'_>,
) -> Result<String, String>
where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    let turns = app.project_store::<TurnRegistry>();
    let BackgroundModel { endpoint, .. } = background_model(app)?;
    let request = AgentRequest {
        instructions: crate::prompts::instruction_text(call.prompt),
        input: call.input,
        one_off: true,
        ..Default::default()
    };
    let reply = turns
        .seam
        .complete(&request, &[], &endpoint, call.limit)
        .map_err(|failure| failure.class.to_string())?;
    if let Some(discussion_id) = call.spent_on {
        record_factory_usage(app, discussion_id, &reply);
    }
    Ok(reply.text)
}
