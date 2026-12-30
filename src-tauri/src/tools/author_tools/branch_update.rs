//! `request_branch_update` (`RBT-request-branch-update-tool.md`).

use std::sync::Arc;

use serde_json::{json, Value};

use super::AuthorDesk;
use crate::agent_mcp::ToolAnswer;

/// RBT-FR-EQLD: the name of the tool.
pub const BRANCH_UPDATE_TOOL: &str = "request_branch_update";

/// RBT contract surface: the description of `request_branch_update`.
pub const BRANCH_UPDATE_DESCRIPTION: &str = "Ask Synthesis to bring the new code of the target branch into your working copy. Synthesis fetches the target branch of this run from origin and merges it into your working copy, with your uncommitted work. Call it only when the author asks for it in a message, or when your work needs code of the target branch that your working copy does not hold. You cannot choose the branch. The merge happens after your turn ends: when the call answers, end your turn at once. Synthesis then continues your session and reports the result in input.branch_updates.";

/// RBT-FR-VYPT: what the agent does after the call.
pub const BRANCH_UPDATE_NEXT: &str = "Synthesis updates your branch after your turn. End your turn now: run no more checks, change no more files, and answer with a short summary. Your session continues with the result in input.branch_updates.";

pub(super) fn definition() -> Value {
    json!({
        "name": BRANCH_UPDATE_TOOL,
        "description": BRANCH_UPDATE_DESCRIPTION,
        "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} },
    })
}

pub(super) fn call(desk: &Arc<dyn AuthorDesk>, arguments: Value) -> ToolAnswer {
    let empty =
        arguments.as_object().is_some_and(|object| object.is_empty()) || arguments.is_null();
    if !empty {
        desk.refused(BRANCH_UPDATE_TOOL);
        let field = arguments
            .as_object()
            .and_then(|object| object.keys().next().cloned())
            .unwrap_or_else(|| "arguments".to_string());
        return ToolAnswer::Refused(format!(
            "request_branch_update takes no argument, and the call gave `{field}`. Call it with an empty object."
        ));
    }
    match desk.request_branch_update() {
        Ok(source_branch) => ToolAnswer::Data(json!({
            "requested": true,
            "source_branch": source_branch,
            "next": BRANCH_UPDATE_NEXT,
        })),
        Err(refusal) => ToolAnswer::Refused(refusal),
    }
}
