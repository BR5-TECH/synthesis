//! The fixed names, descriptions, and schemas (PRT-FR-KPBF).

use serde_json::{json, Value};

use super::args::{BODY_LIMIT, TITLE_LIMIT};
use super::{Access, COMMENT_TOOL, CREATE_TOOL, GET_TOOL, UPDATE_TOOL};

const CREATE: &str = "Push your branch and open a pull request for it. Only committed work is part of it. When an open pull request for the branch and the base exists already, you get that one. Synthesis opens a pull request by itself when a run is complete, so call this only when your task or the author asks for a pull request now.";
const GET: &str = "Read the state of a pull request: open, merged or closed, if it is a draft pull request, merge conflicts, CI checks, and reviews. Without a number you get the open pull request of your branch.";
const UPDATE: &str = "Change the title or the description of a pull request, or mark a draft pull request as ready for review with ready true. A new description replaces the whole old one.";
const COMMENT: &str = "Write a comment on the pull request of your branch.";

fn tool(name: &str, description: &str, required: &[&str], properties: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "required": required,
            "properties": properties,
        },
    })
}

/// PRT-FR-JWFL: the names of the set of `access`.
pub(super) fn names(access: Access) -> &'static [&'static str] {
    match access {
        Access::Read => &[GET_TOOL],
        Access::Full => &[GET_TOOL, CREATE_TOOL, UPDATE_TOOL, COMMENT_TOOL],
    }
}

/// PRT-FR-JWFL: the set of `access`.
pub(super) fn of(access: Access) -> Vec<Value> {
    let number = json!({ "type": "integer", "minimum": 1 });
    let title = json!({ "type": "string", "maxLength": TITLE_LIMIT });
    let body = json!({ "type": "string", "maxLength": BODY_LIMIT });
    let mut tools = vec![tool(GET_TOOL, GET, &[], json!({ "number": number }))];
    if access == Access::Full {
        tools.push(tool(
            CREATE_TOOL,
            CREATE,
            &["title", "body"],
            json!({
                "title": title,
                "body": body,
                "base": { "type": "string" },
                "draft": { "type": "boolean" },
            }),
        ));
        tools.push(tool(
            UPDATE_TOOL,
            UPDATE,
            &[],
            json!({
                "number": number,
                "title": title,
                "body": body,
                "ready": { "type": "boolean", "enum": [true] },
            }),
        ));
        tools.push(tool(
            COMMENT_TOOL,
            COMMENT,
            &["body"],
            json!({ "number": number, "body": body }),
        ));
    }
    tools
}
