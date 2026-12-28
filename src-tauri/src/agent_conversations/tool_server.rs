//! The tools of a turn, behind the MCP server of the application
//! (`CVL-conversation-loop.md` CVL-FR-IULT, CVL-FR-RWWP, CVL-FR-CHSF,
//! CVL-FR-KQJD, CVL-FR-IDBZ).

use super::*;
use crate::agent_mcp::turn::{TurnServer, CONNECT_LIMIT};

/// A test sets this state on its mock application to run a turn while the
/// endpoint is not running. The application never sets it.
#[cfg(test)]
pub(super) struct ToolServerDown;

/// What tells the loop that a call ended the turn (CVL-FR-15), and the turn
/// grant that the calls go through.
pub(super) struct TurnToolServer {
    /// `None` where the endpoint is not running. The turn then fails before its
    /// first model call.
    server: Option<Arc<TurnServer>>,
    /// Set by a contribution that the group holds (AGC-FR-DIZM), which is not
    /// an MCP call (CVL-FR-CHSF).
    held: Arc<AtomicBool>,
}

impl TurnToolServer {
    /// Whether a call of this turn posted or recorded its contribution.
    pub(super) fn ended(&self) -> bool {
        self.held.load(Ordering::SeqCst) || self.server.as_ref().is_some_and(|s| s.ended())
    }

    /// CVL-FR-IDBZ: connect to the server, on the runtime of the application,
    /// which outlives each call of the turn.
    pub(super) fn connect<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        turns: &TurnRegistry,
        turn_id: &str,
    ) -> Result<(), TurnEnd> {
        let server = self.server.as_ref();
        #[cfg(test)]
        let server = server.filter(|_| tauri::Manager::try_state::<ToolServerDown>(app).is_none());
        let outcome = match server {
            None => Err("not_running"),
            Some(server) => {
                let (sender, receiver) = std::sync::mpsc::channel();
                let connect = Arc::clone(server).connect();
                tauri::async_runtime::spawn(async move {
                    let _ = sender.send(connect.await);
                });
                receiver.recv_timeout(CONNECT_LIMIT).unwrap_or(Err("timed_out"))
            }
        };
        outcome.map_err(|reason| {
            logging::log_error(
                app,
                turns.buffer(),
                &[Domain::Ai, Domain::Backend],
                "the tools of the application are not available to the turn",
                log_fields! { "turnId" => turn_id, "reason" => reason },
            );
            TurnEnd::Failed(FAIL_TOOLS_UNAVAILABLE)
        })
    }
}

/// CVL-FR-RWWP, CVL-FR-CHSF: whether a tool of the turn goes through the MCP
/// server of the application. A tool of a project's server is an MCP call
/// already. A tool in `local` controls the loop.
fn is_served(name: &str, local: &[&str]) -> bool {
    !name.starts_with(crate::mcp::tool::NAME_PREFIX) && !local.contains(&name)
}

/// CVL-FR-IULT, CVL-FR-KQJD: open the grant of the turn and put a proxy in the
/// place of each tool that it serves. The order and the definitions stay.
pub(super) fn serve_turn_tools(
    tools: Vec<rig::tool::DynamicTool>,
    local: &[&str],
    ends: Vec<Arc<AtomicBool>>,
    held: Arc<AtomicBool>,
) -> (Vec<rig::tool::DynamicTool>, TurnToolServer) {
    // AME-FR-GPRQ: the calls run in the project that the turn runs in now.
    let project = crate::project_scope::context::current().unwrap_or_default();
    let served: Vec<_> =
        tools.iter().filter(|t| is_served(t.name().as_str(), local)).cloned().collect();
    let Ok(server) = TurnServer::open(&project, served, ends) else {
        return (tools, TurnToolServer { server: None, held });
    };
    let mut proxies = server.proxies().into_iter();
    let tools = tools
        .into_iter()
        .map(|tool| match is_served(tool.name().as_str(), local) {
            true => proxies.next().unwrap_or(tool),
            false => tool,
        })
        .collect();
    (tools, TurnToolServer { server: Some(server), held })
}

/// CVL-FR-15: how a turn ends on a call of this name, and the log message of
/// that end. The result of the call says whether the turn ends.
pub(super) fn end_of(name: &str, result: &str) -> (TurnEnd, &'static str) {
    use crate::tools as t;
    if name == t::show_surface::NAME && t::show_surface::asks_nothing(result) {
        (TurnEnd::Shown, "agent showed the author a document")
    } else if name == t::ask_discussion_questions::NAME {
        // Told apart from the others in the record as well as in the state:
        // this turn left a durable set and no comment.
        (TurnEnd::AskedQuestions, "agent recorded a question set")
    } else if [
        t::ask_user_comment::NAME,
        t::request_document_export::NAME,
        t::show_surface::NAME,
        t::request_change_action::NAME,
    ]
    .contains(&name)
    {
        (TurnEnd::Asked, "agent asked the author a question")
    } else {
        (TurnEnd::Proposed, "agent proposed a change")
    }
}
