//! The calls of one dream (DRM-FR-BNAN, DRM-FR-EHLG), and its end (DRM-FR-KAYU,
//! DRM-FR-CCSJ).

use super::super::*;
use super::{
    after_failure, in_hours, warn, DreamCall, DreamObserver, Due, DEFAULT_NEXT_HOURS, NEXT_HOURS,
};
use crate::actors::Actor;
use crate::agent_memory::commands::emit_changed;
use crate::agent_memory::core::Writer;
use crate::agent_memory::model::{
    Dream, DreamOutcome, DreamPlan, DreamRecord, Recalled, Scope, Status,
};
use crate::agent_memory::AgentMemory;
use crate::project_scope::events::EmitToProject as _;
use crate::tools::end_dream::{self, EndCell};
use crate::tools::memory_tools::{self, day};

/// DRM-FR-POFR: the prompt, compiled into the binary.
pub const DREAM_PROMPT_TEMPLATE: &str = include_str!("../../../../resources/prompts/dream.md");

/// DRM-FR-BNAN.
const MAX_CALLS: usize = 24;
/// Below this rest, the next call is the last one.
pub(super) const LAST_CALL_TOKENS: u64 = 40_000;
const CALL_LIMIT: Duration = Duration::from_secs(180);
const TOOL_LIMIT: Duration = Duration::from_secs(60);
/// The longest result of one tool in the exchange.
const RESULT_CHARS: usize = 24_000;
/// DRM-FR-NUDI: the longest list of the titles of the entries.
const TITLES_CHARS: usize = 20_000;

const LAST_CALL: &str = "This is your last call. Save what is ready, and call `end_dream` in the same reply. Note in the agenda what is left.";

/// DRM contract surface.
pub(super) const DREAM_ENDED: &str = "agent-dream-ended";

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Ended {
    owner: crate::agent_memory::model::AgentIdentity,
    dream_id: String,
}

/// What the calls of a dream cost, and how they ended.
struct Calls {
    outcome: DreamOutcome,
    calls: usize,
    input_tokens: u64,
    end: Option<end_dream::End>,
}

/// One line for each active entry: its id, its kind, and its title.
fn titles(memory: &AgentMemory) -> String {
    let mut lines = Vec::new();
    let mut left = TITLES_CHARS;
    for scope in [Scope::Author, Scope::Project] {
        let entries = memory.list(scope, Some(Status::Active), None).unwrap_or_default();
        for Recalled { entry, needs_check, check_due, .. } in entries {
            let mark = if entry.pinned { ", pinned" } else { "" };
            let check = if needs_check.is_empty() && !check_due { "" } else { ", needs_check" };
            let line = format!(
                "- [{}] {} {}, confirmed {}{mark}{check} - {}",
                entry.id,
                scope.as_str(),
                entry.kind.as_str(),
                day(&entry.confirmed_at),
                entry.title,
            );
            let size = line.chars().count();
            if size > left {
                lines.push("- and more: `recall` finds them.".to_string());
                return lines.join("\n");
            }
            left -= size;
            lines.push(line);
        }
    }
    lines.join("\n")
}

/// DRM-FR-NUDI.
fn input_of(memory: &AgentMemory, due: &Due) -> Vec<InputSection> {
    let mut input = vec![section("now", Vec::new(), now_rfc3339())];
    let mut add = |tag: &str, body: String| {
        if !body.trim().is_empty() {
            input.push(section(tag, Vec::new(), body));
        }
    };
    add("agenda", due.plan.agenda.clone());
    add("entries", titles(memory));
    let taken = memory.taken_back().unwrap_or_default();
    let line = |t: &crate::agent_memory::model::TakenBack| {
        format!("- {}, {}: {}", day(&t.at), t.title, t.body)
    };
    add("taken_back", taken.iter().map(line).collect::<Vec<_>>().join("\n"));
    for piece in &due.material.pieces {
        let about = vec![("about".to_string(), piece.about.clone())];
        input.push(section("material", about, piece.text.clone()));
    }
    input
}

/// DRM-FR-EHLG: the tools of the application that only read, and the ones of the
/// memory. No tool of an MCP server is here, because nobody watches the call.
fn tools_of<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: &OwnedRoots,
    memory: &AgentMemory,
    agent: &Agent,
    dream_id: &str,
    stop: &Arc<AtomicBool>,
    end: &EndCell,
) -> Vec<rig::tool::DynamicTool> {
    let unread = Arc::new(AtomicBool::new(false));
    let author = Participant::Agent {
        agent_id: agent.id.clone(),
        handle: agent.nickname.clone(),
        model: Some(agent.model_id.clone()),
        title: Some(agent.title.clone()),
    };
    let origin = ConversationOrigin {
        discussion_id: floor_of(roots).unwrap_or_default(),
        target: DiscussionTarget::floor(),
        fragment_target: None,
    };
    let mut tools = conversation_tools(
        app,
        dream_id,
        roots.borrowed(),
        &origin,
        &author,
        ContributionFlags {
            asked: &unread,
            asked_questions: &unread,
            proposed: &unread,
            plan_card: &Arc::default(),
            cause: None,
            // A dream reads no pictures.
            images: None,
            by_person: false,
        },
        DocumentBudget::default_window(),
        &crate::skills::SkillFilter::of(agent),
    );
    tools.retain(|tool| is_read_only_tool(tool.name().as_str()));
    let binding = memory_tools::Binding {
        app: app.clone(),
        roots: roots.clone(),
        owner: memory.owner().clone(),
        writer: Writer::dream(dream_id, Arc::clone(stop)).by(Some(Actor::agent(
            memory.owner(),
            &agent.nickname,
            Some(&agent.model_id),
        ))),
        may_write: Box::new(|| true),
        heard: Box::new(Vec::new),
        speaker: None,
        evidence: None,
        dream: Some(memory.clone()),
    };
    tools.extend(memory_tools::tools(binding, &memory_tools::WRITING));
    tools.push(end_dream::tool(Arc::clone(end)));
    tools
}

/// The id of the Dashboard conversation, which the tokens count for (DRM-FR-AMOT).
fn floor_of(roots: &OwnedRoots) -> Option<String> {
    let floor = comments::FactorySurface::Floor;
    comments::find_open_factory_discussion(&roots.store, floor, None).map(|d| d.id)
}

/// Run one tool. Each refusal is a result that the model reads. Answers also
/// whether the tool did its work.
fn call_tool(
    tools: &[rig::tool::DynamicTool],
    call: &rig::completion::message::ToolCall,
    stop: &Arc<AtomicBool>,
) -> (String, bool) {
    let name = call.function.name.to_string();
    let Some(tool) = tools.iter().find(|tool| tool.name().as_str() == name).cloned() else {
        let unknown =
            "No tool by that name is available to you. Use one of the tools you were given.";
        return (unknown.to_string(), false);
    };
    if call.function.invalid_arguments.is_some() {
        return (undecodable_arguments().to_string(), false);
    }
    let arguments = call.function.arguments_value();
    let outcome = block_on_cancellable(
        async move { Ok(tool.execute(arguments).await) },
        TOOL_LIMIT,
        Some(Arc::clone(stop)),
    );
    let worked = matches!(outcome, Ok(Ok(_)));
    let text = match outcome {
        Ok(Ok(output)) => output.render(),
        Ok(Err(refusal)) => refusal.to_string(),
        Err(_) => "The tool did not answer in time. Go on without it.".to_string(),
    };
    (result_cap::cap_result(&name, text, RESULT_CHARS, false).0, worked)
}

/// DRM-FR-BNAN, DRM-FR-HJKT: the loop.
fn make_calls<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: &OwnedRoots,
    memory: &AgentMemory,
    due: &Due,
    dream_id: &str,
    stop: &Arc<AtomicBool>,
    observer: Option<&DreamObserver>,
) -> Calls {
    let turns = app.project_store::<TurnRegistry>();
    let mut done = Calls { outcome: DreamOutcome::Failed, calls: 0, input_tokens: 0, end: None };
    let failed = |class: &str, status: Option<u16>| {
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "a call of a dream failed",
            log_fields! { "dreamId" => dream_id, "failure" => class, "status" => status },
        );
    };
    let BackgroundModel { agent, endpoint } = match background_model(app) {
        Ok(model) => model,
        Err(reason) => {
            failed(&reason, None);
            return done;
        }
    };
    let end = EndCell::default();
    let tools = tools_of(app, roots, memory, &agent, dream_id, stop, &end);
    let request = AgentRequest {
        instructions: compile_from_template(DREAM_PROMPT_TEMPLATE, &agent, ""),
        input: input_of(memory, due),
        tools: tools.iter().map(|tool| tool.definition()).collect(),
        cache_key: Some(conversation_cache_key(&agent.id, dream_id)),
        ..Default::default()
    };
    let spent_on = floor_of(roots);
    let mut exchange = opening_exchange(&request, false);
    while done.calls < MAX_CALLS {
        let left = due.tokens.saturating_sub(done.input_tokens);
        let last = done.calls + 1 == MAX_CALLS || left < LAST_CALL_TOKENS;
        if last {
            exchange.push(rig::completion::Message::user(LAST_CALL));
        }
        // A failure is logged, and gives whether the call can be made again.
        let call = || {
            let made = turns.seam.complete(&request, &exchange, &endpoint, CALL_LIMIT);
            made.map_err(|failure| {
                failed(failure.class, failure.status);
                is_recoverable(failure.failure)
            })
        };
        // One lost connection must not end the work.
        let reply = call().or_else(|again| match again && !stop.load(Ordering::SeqCst) {
            true => call(),
            false => Err(again),
        });
        let Ok(reply) = reply else {
            let stopped = stop.load(Ordering::SeqCst);
            done.outcome = if stopped { DreamOutcome::Stopped } else { DreamOutcome::Failed };
            return done;
        };
        done.calls += 1;
        // DRM-FR-BNAN: a provider that says nothing of its cache served nothing from it.
        let fresh = reply.input_tokens.map(|tokens| tokens.uncached);
        done.input_tokens += fresh.or(reply.prompt_tokens).unwrap_or(0);
        if let Some(discussion_id) = &spent_on {
            record_factory_usage(app, discussion_id, &reply);
        }
        if stop.load(Ordering::SeqCst) {
            done.outcome = DreamOutcome::Stopped;
            return done;
        }
        if reply.tool_calls.is_empty() {
            break;
        }
        exchange.push(assistant_message(&reply));
        for (at, call) in reply.tool_calls.iter().enumerate() {
            let name = call.function.name.clone();
            // DRM-FR-LRRR.
            let tell = |state| {
                let Some(observer) = observer else { return };
                observer(DreamCall {
                    // Two replies of one dream can use one id.
                    id: format!("{dream_id}-{}-{at}", done.calls),
                    tool: name.to_string(),
                    key_input: key_input::key_input_of(
                        name.as_str(),
                        &call.function.arguments_value(),
                    ),
                    state,
                });
            };
            tell(ToolCallState::Running);
            let (result, worked) = call_tool(&tools, call, stop);
            tell(if worked { ToolCallState::Done } else { ToolCallState::Failed });
            exchange.push(rig::completion::Message::tool_result(call.id.clone(), name, result));
        }
        if stop.load(Ordering::SeqCst) {
            done.outcome = DreamOutcome::Stopped;
            return done;
        }
        done.end = end.lock().unwrap_or_else(|p| p.into_inner()).take();
        if last || done.end.is_some() {
            break;
        }
    }
    done.outcome = DreamOutcome::Done;
    done
}

/// DRM-FR-WKEQ, DRM-FR-UEQG: what the dream leaves for the next one.
fn plan_after(due: &Due, calls: &Calls) -> DreamPlan {
    match calls.outcome {
        DreamOutcome::Failed => after_failure(&due.plan),
        // DRM-FR-HJKT: it is due again when the project is quiet.
        DreamOutcome::Stopped => DreamPlan { next_at: None, ..due.plan.clone() },
        DreamOutcome::Done => {
            let end = calls.end.clone().unwrap_or_default();
            let hours = end.next_in_hours.unwrap_or(DEFAULT_NEXT_HOURS);
            let hours = match due.material.more {
                true => 1,
                false => hours.clamp(*NEXT_HOURS.start(), *NEXT_HOURS.end()),
            };
            DreamPlan { next_at: Some(in_hours(hours)), agenda: end.agenda, failures: 0 }
        }
    }
}

/// DRM-FR-UEQG: a dream that panicked is one that failed, so the next one waits.
pub(super) fn keep_panicked<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    memory: &AgentMemory,
    plan: &DreamPlan,
    started_at: String,
) {
    let record = DreamRecord {
        id: format!("dream-{:x}", crate::stamp::unique_nanos()),
        started_at,
        ended_at: now_rfc3339(),
        outcome: DreamOutcome::Failed,
        calls: 0,
        input_tokens: 0,
    };
    if let Err(error) = memory.end_dream(&record, &[], &after_failure(plan), &AtomicBool::new(true))
    {
        app.project_store::<TurnRegistry>().dreams.end_was_lost();
        warn(app, "the end of a dream could not be kept", &error);
    }
}

/// One dream, on the calling thread.
pub(super) fn dream<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: &OwnedRoots,
    memory: &AgentMemory,
    due: Due,
    stop: &Arc<AtomicBool>,
    observer: Option<&DreamObserver>,
) -> Dream {
    let turns = app.project_store::<TurnRegistry>();
    let dream_id = format!("dream-{:x}", crate::stamp::unique_nanos());
    let started_at = now_rfc3339();
    logging::log_info(
        app,
        turns.buffer(),
        &[Domain::Ai],
        "dream started",
        log_fields! { "dreamId" => &dream_id, "material" => due.material.pieces.len() },
    );
    // CVL-FR-24: the reading tools work in an agent session.
    let fs_state = crate::fs::project_fs_state(app);
    if let Some(Err(error)) = fs_state.as_ref().map(|fs| fs.open_agent_session(&dream_id)) {
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "agent session could not be opened",
            log_fields! { "dreamId" => &dream_id, "reason" => error.to_string() },
        );
    }
    let calls = make_calls(app, roots, memory, &due, &dream_id, stop, observer);
    if let Some(fs) = &fs_state {
        fs.close_agent_session(&dream_id);
    }
    let record = DreamRecord {
        id: dream_id.clone(),
        started_at,
        ended_at: now_rfc3339(),
        outcome: calls.outcome,
        calls: calls.calls,
        input_tokens: calls.input_tokens,
    };
    // DRM-FR-KAYU.
    let read = match calls.outcome {
        DreamOutcome::Done => due.material.marks(),
        DreamOutcome::Stopped | DreamOutcome::Failed => Vec::new(),
    };
    let plan = plan_after(&due, &calls);
    if let Err(error) = memory.end_dream(&record, &read, &plan, stop) {
        turns.dreams.end_was_lost();
        warn(app, "the end of a dream could not be kept", &error);
    }
    let changes = memory.changes_of_dream(&dream_id).unwrap_or_default();
    logging::log_info(
        app,
        turns.buffer(),
        &[Domain::Ai],
        "dream ended",
        log_fields! {
            "dreamId" => &dream_id, "outcome" => calls.outcome.as_str(),
            "calls" => calls.calls, "inputTokens" => calls.input_tokens,
            "changes" => changes.len(),
        },
    );
    if !changes.is_empty() {
        for scope in [Scope::Author, Scope::Project] {
            emit_changed(app, memory.owner(), scope, None);
        }
        let _ = app.emit_project(DREAM_ENDED, Ended { owner: memory.owner().clone(), dream_id });
    }
    Dream { record, changes }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_conversations::dreaming::material::Material;

    // DRM-FR-WKEQ, DRM-FR-UEQG, DRM-FR-HJKT.
    #[test]
    fn the_plan_of_the_next_dream_follows_the_end_of_this_one() {
        let hours = |plan: &DreamPlan| {
            let ms = |at: &str| crate::statistics::time::parse_instant_ms(at).unwrap();
            plan.next_at.as_deref().map(|at| (ms(at) - ms(&now_rfc3339()) + 60_000) / 3_600_000)
        };
        let end = |next_in_hours, agenda: &str| {
            Some(end_dream::End { next_in_hours, agenda: agenda.into() })
        };
        use DreamOutcome as O;
        for (name, outcome, end, more, next, agenda) in [
            ("its own time", O::Done, end(Some(3), "new"), false, Some(3), "new"),
            ("no time", O::Done, end(None, ""), false, Some(12), ""),
            ("no `end_dream`", O::Done, None, false, Some(12), ""),
            ("too late", O::Done, end(Some(9000), ""), false, Some(168), ""),
            ("material is left", O::Done, end(Some(48), "new"), true, Some(1), "new"),
            ("stopped", O::Stopped, None, false, None, "old"),
            ("failed", O::Failed, None, false, Some(1), "old"),
        ] {
            let plan = DreamPlan { agenda: "old".into(), ..DreamPlan::default() };
            let due = Due { plan, material: Material { more, ..Material::default() }, tokens: 1 };
            let plan = plan_after(&due, &Calls { outcome, calls: 1, input_tokens: 1, end });
            assert_eq!((hours(&plan), plan.agenda.as_str()), (next, agenda), "{name}");
            assert_eq!(plan.failures, u32::from(outcome == O::Failed), "{name}");
        }
    }
}
