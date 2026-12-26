//! The tools of an external agent (`EXA-external-agent-connections.md`
//! EXA-FR-TXIH, EXA-FR-HCVY), taken from the tool sets of the conversation
//! turns, so an external agent and an agent of the application call one tool.

use super::*;

/// The tools that a turn of `author` on `origin` is attached now.
///
/// No turn runs, so nothing reads the flags that a tool sets when it ends its
/// turn, and each call has a plan card of its own.
pub(crate) fn external_tools<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    session: &str,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    author: &Participant,
) -> Vec<rig::tool::DynamicTool> {
    let unread = Arc::new(AtomicBool::new(false));
    conversation_tools(
        app,
        session,
        roots,
        origin,
        author,
        ContributionFlags {
            asked: &unread,
            asked_questions: &unread,
            proposed: &unread,
            plan_card: &Arc::default(),
            // MNT-FR-CKVS: nobody in the application asked for an action.
            cause: Some(crate::factory::maintainer::model::ActionCause::External),
        },
        DocumentBudget::default_window(),
        &crate::agent_mcp::skills::external_filter(),
    )
}

/// The tools that the state of the project can keep from a turn: the plan tools
/// (CVL-FR-RWQB), the OpenSpec read tools (CVL-FR-DPWP), and `recall` while
/// memory is off (MRT-FR-YTMG). For the definitions
/// alone: a call goes through [`external_tools`].
pub(crate) fn external_tools_ungated<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    author: &Participant,
) -> Vec<rig::tool::DynamicTool> {
    let mut tools = tool_wiring::plan_tools(app, roots, origin, author, &Arc::default());
    tools.extend(tool_wiring::openspec_read_tools(app, ""));
    tools.push(turn_memory::recall_tool(app, roots));
    tools
}
