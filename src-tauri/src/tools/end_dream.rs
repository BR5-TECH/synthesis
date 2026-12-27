//! `end_dream` (`DRM-dreaming.md` DRM-FR-WKEQ): the agent ends a dream, and says when
//! it looks again and at what. The tool changes nothing by itself.

use std::sync::{Arc, Mutex, PoisonError};

use rig::tool::{DynamicTool, IntoToolOutput, ToolErrorKind, ToolExecutionError};
use serde::Deserialize;
use serde_json::{json, Value};

pub const NAME: &str = "end_dream";

const DESCRIPTION: &str = "End this work. Call it when you went over the material and your memory is in order. `next_in_hours` is the time of the next look, from 1 to 168 hours: use a short time only where something needs a look soon, for example the result of a restart. `agenda` is a note to yourself for that look, at most 1000 characters: what to check, and a question for the author that is still open.";

/// DRM-FR-WKEQ.
const MAX_AGENDA_CHARS: usize = 1000;

/// What the agent said at the end.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct End {
    #[serde(default)]
    pub next_in_hours: Option<u32>,
    #[serde(default)]
    pub agenda: String,
}

/// The end of one dream, which its loop reads.
pub type EndCell = Arc<Mutex<Option<End>>>;

fn refusal(text: &str) -> ToolExecutionError {
    ToolExecutionError::new(ToolErrorKind::InvalidArgs, text.to_string())
        .with_retryable(true)
        .with_code("bad_arguments")
}

fn ended(arguments: Value) -> Result<End, ToolExecutionError> {
    let end: End = serde_json::from_value(arguments)
        .map_err(|error| refusal(&format!("The arguments do not fit the tool: {error}")))?;
    if end.agenda.chars().count() > MAX_AGENDA_CHARS {
        return Err(refusal("The agenda has at most 1000 characters. Say it more briefly."));
    }
    // MEM-FR-ZSLS: the agenda goes to the next dream, as an entry goes to later turns.
    if crate::agent_memory::text::looks_like_credential(&end.agenda) {
        return Err(refusal("The agenda looks like it holds a password, a key, or a token."));
    }
    Ok(end)
}

pub fn tool(cell: EndCell) -> DynamicTool {
    let known = rig::completion::message::ToolName::new(NAME).expect("a tool name");
    let parameters = json!({
        "type": "object",
        "properties": {
            "next_in_hours": { "type": "integer", "minimum": 1, "maximum": 168, "description": "The hours until the next look. Leave it out for the usual time." },
            "agenda": { "type": "string", "description": "What to look at then. Leave it out where nothing is open." },
        },
        "required": [],
    });
    DynamicTool::new(known, DESCRIPTION, parameters, move |arguments: Value| {
        let cell = Arc::clone(&cell);
        Box::pin(async move {
            let end = ended(arguments)?;
            *cell.lock().unwrap_or_else(PoisonError::into_inner) = Some(end);
            json!({ "ended": true }).into_tool_output()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // DRM-FR-WKEQ.
    #[test]
    fn an_end_can_be_empty_and_its_agenda_has_a_limit() {
        assert_eq!(ended(json!({})).unwrap(), End::default());
        let end = ended(json!({ "next_in_hours": 2, "agenda": "Look at R-1." })).unwrap();
        assert_eq!((end.next_in_hours, end.agenda.as_str()), (Some(2), "Look at R-1."));
        for bad in [
            json!({ "agenda": "x".repeat(1001) }),
            json!({ "agenda": "The key is ghp_abcdefghijklmnop0123" }),
            json!({ "next_in_hours": -1 }),
        ] {
            assert!(ended(bad.clone()).is_err(), "{bad}");
        }
    }
}
