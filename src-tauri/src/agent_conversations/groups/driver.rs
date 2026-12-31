//! The writer of a synthesis group, and the classifier call that picks it.

use super::*;

/// AGC-FR-WPCZ: the request of the classifier.
pub(in crate::agent_conversations) fn classifier_request(
    material: Vec<InputSection>,
    candidates: &[Agent],
) -> AgentRequest {
    let body = candidates
        .iter()
        .map(|agent| {
            let instructions: String =
                agent.instructions.chars().take(CLASSIFIER_INSTRUCTIONS_CHARS).collect();
            format!(
                "nickname: {}\ntitle: {}\ninstructions:\n{}",
                agent.nickname, agent.title, instructions
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut input = vec![group_section("candidates", body)];
    input.extend(material);
    AgentRequest {
        instructions: crate::prompts::instruction_text(CLASSIFIER_PROMPT),
        input,
        ..Default::default()
    }
}

/// AGC-FR-WPCZ, AGC-FR-RMUQ: one call without tools; the nickname it names, or
/// the typed reason it names none.
pub(super) fn classify_with(
    seam: &dyn CompletionSeam,
    request: &AgentRequest,
    endpoint: &AiApiCall,
    candidates: &[Agent],
) -> Result<String, &'static str> {
    let nicknames: Vec<String> = candidates.iter().map(|a| a.nickname.clone()).collect();
    match seam.complete(request, &[], endpoint, CLASSIFIER_LIMIT) {
        Ok(reply) if !reply.refused && !reply.text.trim().is_empty() => {
            parse_driver(&reply.text, &nicknames).ok_or("no_candidate_named")
        }
        Ok(_) => Err("empty_reply"),
        Err(failure) => Err(failure.class),
    }
}

/// AGC-FR-WPCZ: the driver of a synthesis group. The call uses the model and the
/// reasoning stored for the AI API (AAP-FR-EDBQ).
fn classify_driver<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    project_key: &str,
    origin: &ConversationOrigin,
    trigger_comment_id: &str,
    candidates: &[Agent],
) -> Result<String, &'static str> {
    use tauri::Manager;
    let store = app.state::<GlobalSettingsStore>();
    let ai = app.state::<AiApiIntegrations>();
    let turns = app.project_store::<TurnRegistry>();
    let endpoint = ai_api::resolve_ai_api_call(&store, &ai, project_key)
        .map_err(|_| "provider_unconfigured")?;
    let budget = DocumentBudget::resolve(
        &store,
        &endpoint.provider,
        endpoint.model_id.as_deref().unwrap_or_default(),
    );
    let material = build_input_within(roots, origin, trigger_comment_id, &budget).sections;
    let request = classifier_request(material, candidates);
    let started = std::time::Instant::now();
    let outcome = classify_with(turns.seam.as_ref(), &request, &endpoint, candidates);
    // Counts, the provider, and the duration: never the document or a persona.
    logging::log_info(
        app,
        turns.buffer(),
        &[Domain::Ai, Domain::Remote],
        "driver classifier called",
        log_fields! {
            "provider" => &endpoint.provider,
            "model" => endpoint.model_id.as_deref().unwrap_or("<provider default>"),
            "candidates" => candidates.len(),
            "picked" => outcome.is_ok(),
            "durationMs" => started.elapsed().as_millis() as u64,
        },
    );
    outcome
}

/// RAC-FR-GIAO: a local agent writes the Synthesis. A group of remote agents
/// alone has the default agent as its writer.
pub(super) fn choose_writer<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    project_key: &str,
    origin: &ConversationOrigin,
    trigger_comment_id: &str,
    candidates: &[Agent],
) -> Result<String, &'static str> {
    let writers: Vec<Agent> = candidates.iter().filter(|a| a.remote.is_none()).cloned().collect();
    let mixed = writers.len() < candidates.len();
    match &writers[..] {
        [] => Ok(agents::DEFAULT_AGENT_NICKNAME.to_string()),
        [only] if mixed => Ok(only.nickname.clone()),
        _ => classify_driver(app, roots, project_key, origin, trigger_comment_id, &writers),
    }
}
